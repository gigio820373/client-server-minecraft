package dev.cairn.admin;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import java.io.BufferedInputStream;
import java.io.DataInputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.net.Socket;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.Supplier;

/** One client, from its handshake to its last request. Never runs on the server's thread. */
final class Session implements Runnable {
    static final int PROTOCOL = 1;
    static final int HANDSHAKE_MS = 5_000;
    static final int MAX_RUNNING = 16;
    static final int PER_SECOND = 100;
    static final int REMEMBERED = 256;
    static final long DEFAULT_TIMEOUT_MS = 10_000;
    static final long MAX_TIMEOUT_MS = 60_000;

    private final Socket socket;
    private final Supplier<Link> link;
    private final Operations operations;
    private final Supplier<JsonObject> about;
    private final Audit audit;
    private final Map<String, AtomicBoolean> running = new ConcurrentHashMap<>();
    /** Answers already given, so that a repeated request is not done twice. */
    private final Map<String, JsonObject> answered = new LinkedHashMap<>();
    private Link accepted = Link.CLOSED;
    private String client = "";
    private volatile boolean greeted;
    private OutputStream out;
    private long second;
    private int inSecond;

    Session(Socket socket, Supplier<Link> link, Operations operations, Supplier<JsonObject> about, Audit audit) {
        this.socket = socket;
        this.link = link;
        this.operations = operations;
        this.about = about;
        this.audit = audit;
    }

    @Override
    public void run() {
        try (socket) {
            socket.setTcpNoDelay(true);
            socket.setSoTimeout(HANDSHAKE_MS);
            DataInputStream in = new DataInputStream(new BufferedInputStream(socket.getInputStream()));
            out = socket.getOutputStream();
            try {
                serve(in);
            } catch (Fail e) {
                // Here, while the socket is still open to say why.
                send(refusal(null, e));
            }
        } catch (IOException e) {
            // The client went away: nothing to tell it.
        } finally {
            running.values().forEach(flag -> flag.set(true));
        }
    }

    private void serve(DataInputStream in) throws IOException {
        if (!greet(in)) {
            return;
        }
        socket.setSoTimeout(0);
        for (JsonObject request = Wire.read(in, Wire.MAX_REQUEST);
                request != null;
                request = Wire.read(in, Wire.MAX_REQUEST)) {
            accept(request);
        }
    }

    /** Both sides prove they know the key before either says anything else. */
    private boolean greet(DataInputStream in) throws IOException {
        String mine = Wire.nonce();
        JsonObject hello = new JsonObject();
        hello.addProperty("hello", "cairn-admin");
        JsonArray versions = new JsonArray();
        versions.add(PROTOCOL);
        hello.add("protocols", versions);
        hello.addProperty("nonce", mine);
        send(hello);

        JsonObject answer = Wire.read(in, 4096);
        if (answer == null) {
            return false;
        }
        Link current = link.get();
        String theirs = string(answer, "nonce");
        boolean known = current.isOpen()
                && theirs.length() >= 16
                && theirs.length() <= 128
                && Wire.same(string(answer, "proof"), Wire.proof(current.key(), "client", mine, theirs));
        if (!known) {
            audit.refused();
            // Slows down guessing without holding anything else up.
            pause(500);
            throw new Fail(Fail.Code.FORBIDDEN, "chiave non valida");
        }
        JsonElement version = answer.get("protocol");
        if (version == null || !version.isJsonPrimitive() || !version.getAsString().equals("" + PROTOCOL)) {
            throw new Fail(Fail.Code.NOT_SUPPORTED, "versione del protocollo non gestita");
        }
        accepted = current;
        greeted = true;
        client = clean(string(answer, "client"), 80);
        JsonObject welcome = about.get();
        welcome.addProperty("ok", true);
        welcome.addProperty("protocol", PROTOCOL);
        welcome.addProperty("proof", Wire.proof(current.key(), "server", theirs, mine));
        JsonArray capabilities = new JsonArray();
        operations.allowed(current.permissions()).forEach(capabilities::add);
        welcome.add("capabilities", capabilities);
        JsonArray permissions = new JsonArray();
        current.permissions().stream().map(p -> p.id).sorted().forEach(permissions::add);
        welcome.add("permissions", permissions);
        send(welcome);
        audit.write(client, "link", "", "ok");
        return true;
    }

    private void accept(JsonObject request) {
        String id = string(request, "id");
        if (id.isEmpty() || id.length() > 64) {
            throw new Fail(Fail.Code.BAD_REQUEST, "ogni richiesta ha bisogno di un id");
        }
        try {
            limitRate();
            String name = string(request, "op");
            JsonObject args = request.has("args") && request.get("args").isJsonObject()
                    ? request.getAsJsonObject("args")
                    : new JsonObject();
            if (name.equals("cancel")) {
                AtomicBoolean flag = running.get(string(args, "id"));
                if (flag != null) {
                    flag.set(true);
                }
                send(success(id, JsonNull.INSTANCE));
                return;
            }
            synchronized (answered) {
                JsonObject before = answered.get(id);
                if (before != null) {
                    send(before);
                    return;
                }
            }
            Operations.Operation operation = operations.find(name);
            if (!link.get().equals(accepted) || !accepted.permissions().contains(operation.permission())) {
                audit.write(client, name, "", "forbidden");
                throw new Fail(Fail.Code.FORBIDDEN, "manca il permesso " + operation.permission().id);
            }
            if (running.size() >= MAX_RUNNING) {
                throw new Fail(Fail.Code.TOO_MANY, "troppe richieste insieme");
            }
            AtomicBoolean cancelled = new AtomicBoolean();
            if (running.putIfAbsent(id, cancelled) != null) {
                throw new Fail(Fail.Code.DUPLICATE, "richiesta già in corso");
            }
            long timeout = DEFAULT_TIMEOUT_MS;
            JsonElement asked = request.get("timeoutMs");
            if (asked != null && asked.isJsonPrimitive() && asked.getAsJsonPrimitive().isNumber()) {
                timeout = Math.clamp(asked.getAsLong(), 100, MAX_TIMEOUT_MS);
            }
            long deadline = operation.slow() ? Long.MAX_VALUE : System.currentTimeMillis() + timeout;
            Thread.ofVirtual().name("cairn-admin-" + name).start(() -> perform(id, name, operation, args, cancelled, deadline));
        } catch (Fail e) {
            send(refusal(id, e));
        }
    }

    private void perform(
            String id, String name, Operations.Operation operation, JsonObject args, AtomicBoolean cancelled, long deadline) {
        JsonObject answer;
        String outcome = "ok";
        try {
            // Revoking the link stops work that is already going on.
            Operations.Call call = new Operations.Call(
                    args,
                    () -> cancelled.get() || !link.get().equals(accepted),
                    (done, total) -> send(progress(id, done, total)),
                    deadline);
            answer = success(id, operation.action().run(call));
        } catch (Fail e) {
            outcome = e.code.name();
            answer = refusal(id, e);
        } catch (Exception | LinkageError e) {
            outcome = "INTERNAL";
            answer = refusal(id, new Fail(Fail.Code.INTERNAL, e.getClass().getSimpleName() + ": " + e.getMessage()));
        }
        if (operation.permission().changes()) {
            audit.write(client, name, summary(args), outcome);
        }
        if (operation.permission().changes()) {
            // Reading twice does no harm, and those answers can be large.
            synchronized (answered) {
                answered.put(id, answer);
                if (answered.size() > REMEMBERED) {
                    answered.remove(answered.keySet().iterator().next());
                }
            }
        }
        running.remove(id);
        if (!send(answer)) {
            send(refusal(id, new Fail(Fail.Code.TOO_LARGE, "la risposta è troppo grande: chiedi una zona più piccola")));
        }
    }

    /** Short values only: enough to recognise the change, never its content. */
    private static String summary(JsonObject args) {
        StringBuilder text = new StringBuilder();
        args.asMap().forEach((name, value) -> {
            if (value.isJsonPrimitive() && text.length() < 300) {
                text.append(text.isEmpty() ? "" : " ").append(name).append('=').append(clean(value.getAsString(), 60));
            }
        });
        return text.toString();
    }

    private void limitRate() {
        long now = System.nanoTime() / 1_000_000_000L;
        if (now != second) {
            second = now;
            inSecond = 0;
        }
        if (++inSecond > PER_SECOND) {
            throw new Fail(Fail.Code.TOO_MANY, "troppe richieste al secondo");
        }
    }

    private static JsonObject success(String id, JsonElement result) {
        JsonObject answer = new JsonObject();
        answer.addProperty("id", id);
        answer.addProperty("ok", true);
        answer.add("result", result == null ? JsonNull.INSTANCE : result);
        return answer;
    }

    private static JsonObject refusal(String id, Fail e) {
        JsonObject error = new JsonObject();
        error.addProperty("code", e.code.name());
        error.addProperty("message", e.getMessage());
        JsonObject answer = new JsonObject();
        answer.addProperty("id", id);
        answer.addProperty("ok", false);
        answer.add("error", error);
        return answer;
    }

    private static JsonObject progress(String id, long done, long total) {
        JsonObject event = new JsonObject();
        event.addProperty("id", id);
        event.addProperty("event", "progress");
        event.addProperty("done", done);
        event.addProperty("total", total);
        return event;
    }

    /** False only when the message was too large to go. */
    private synchronized boolean send(JsonObject message) {
        try {
            Wire.write(out, message);
        } catch (Fail tooLarge) {
            return false;
        } catch (IOException gone) {
            close();
        }
        return true;
    }

    boolean isGreeted() {
        return greeted;
    }

    void close() {
        try {
            socket.close();
        } catch (IOException e) {
            // Closed is all we wanted.
        }
    }

    private static String string(JsonObject from, String name) {
        JsonElement value = from.get(name);
        return value != null && value.isJsonPrimitive() ? value.getAsString() : "";
    }

    static String clean(String text, int limit) {
        String plain = text.replaceAll("\\p{Cntrl}", " ");
        return plain.length() > limit ? plain.substring(0, limit) : plain;
    }

    private static void pause(long millis) {
        try {
            Thread.sleep(millis);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }
}
