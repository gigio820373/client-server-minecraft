package dev.cairn.admin;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.google.gson.JsonPrimitive;
import java.io.DataInputStream;
import java.io.IOException;
import java.net.InetAddress;
import java.net.Socket;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.atomic.AtomicInteger;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class GateTest {
    private static final String KEY = "0123456789abcdef0123456789abcdef";

    @TempDir
    Path folder;

    private Gate gate;
    private final AtomicInteger changes = new AtomicInteger();
    private final CountDownLatch slowStarted = new CountDownLatch(1);

    @BeforeEach
    void open() throws IOException {
        Operations operations = new Operations();
        operations.add("read", Permission.SERVER_READ, call -> new JsonPrimitive("letto"));
        operations.add("big", Permission.SERVER_READ, call -> new JsonPrimitive("x".repeat(Wire.MAX_ANSWER)));
        operations.add("broken", Permission.SERVER_READ, call -> {
            throw new IllegalStateException("rotto");
        });
        operations.add("change", Permission.WORLDS_WRITE, call -> new JsonPrimitive(changes.incrementAndGet()));
        operations.add("forbidden", Permission.BLOCKS_WRITE, call -> new JsonPrimitive(changes.incrementAndGet()));
        operations.addSlow("slow", Permission.WORLDS_WRITE, call -> {
            slowStarted.countDown();
            for (long i = 0; ; i++) {
                call.check();
                call.progress().accept(i, 100L);
                Thread.sleep(5);
            }
        });
        gate = new Gate(folder, operations, JsonObject::new);
        allow(KEY, "\"server.read\",\"worlds.write\",\"unknown.permission\"");
    }

    @AfterEach
    void close() {
        gate.close();
    }

    private void allow(String key, String permissions) throws IOException {
        Files.writeString(folder.resolve("link.json"), "{\"key\":\"" + key + "\",\"permissions\":[" + permissions + "]}");
        gate.look();
    }

    /** What Cairn does on its side. */
    private final class Client implements AutoCloseable {
        final Socket socket;
        final DataInputStream in;
        final JsonObject welcome;

        Client(String key) throws IOException {
            int port = Integer.parseInt(Files.readString(folder.resolve("port")));
            socket = new Socket(InetAddress.getLoopbackAddress(), port);
            socket.setSoTimeout(10_000);
            in = new DataInputStream(socket.getInputStream());
            String theirs = Wire.read(in, 4096).get("nonce").getAsString();
            String mine = Wire.nonce();
            JsonObject answer = new JsonObject();
            answer.addProperty("protocol", 1);
            answer.addProperty("client", "prova\n");
            answer.addProperty("nonce", mine);
            answer.addProperty("proof", Wire.proof(key, "client", theirs, mine));
            Wire.write(socket.getOutputStream(), answer);
            welcome = read();
            if (welcome != null && welcome.get("ok").getAsBoolean()) {
                assertEquals(Wire.proof(key, "server", mine, theirs), welcome.get("proof").getAsString());
            }
        }

        JsonObject read() throws IOException {
            return Wire.read(in, Wire.MAX_ANSWER);
        }

        void send(String json) throws IOException {
            Wire.write(socket.getOutputStream(), JsonParser.parseString(json).getAsJsonObject());
        }

        JsonObject ask(String json) throws IOException {
            send(json);
            JsonObject answer = read();
            while (answer.has("event")) {
                answer = read();
            }
            return answer;
        }

        @Override
        public void close() throws IOException {
            socket.close();
        }
    }

    private static String code(JsonObject answer) {
        assertFalse(answer.get("ok").getAsBoolean(), answer.toString());
        return answer.getAsJsonObject("error").get("code").getAsString();
    }

    @Test
    void onlyTheRightKeyGetsInAndLearnsWhatItMayDo() throws IOException {
        try (Client stranger = new Client("f".repeat(32))) {
            assertEquals("FORBIDDEN", code(stranger.welcome));
            assertNull(stranger.read());
        }
        try (Client client = new Client(KEY)) {
            assertEquals("[\"read\",\"big\",\"broken\",\"change\",\"slow\"]", client.welcome.get("capabilities").toString());
            assertEquals("[\"server.read\",\"worlds.write\"]", client.welcome.get("permissions").toString());
            assertEquals("letto", client.ask("{\"id\":\"1\",\"op\":\"read\"}").get("result").getAsString());
            assertEquals("FORBIDDEN", code(client.ask("{\"id\":\"2\",\"op\":\"forbidden\"}")));
            assertEquals("UNKNOWN_OPERATION", code(client.ask("{\"id\":\"3\",\"op\":\"stop\"}")));
            assertEquals("INTERNAL", code(client.ask("{\"id\":\"4\",\"op\":\"broken\"}")));
            assertEquals("TOO_LARGE", code(client.ask("{\"id\":\"5\",\"op\":\"big\"}")));
            assertEquals(0, changes.get());
        }
    }

    @Test
    void aRepeatedChangeIsDoneOnce() throws IOException {
        try (Client client = new Client(KEY)) {
            JsonObject first = client.ask("{\"id\":\"a\",\"op\":\"change\",\"args\":{\"world\":\"mondo\"}}");
            assertEquals(first, client.ask("{\"id\":\"a\",\"op\":\"change\"}"));
            assertEquals(1, changes.get());
        }
        String audit = Files.readString(folder.resolve("audit.log"));
        assertTrue(audit.contains("\"operation\":\"change\",\"about\":\"world=mondo\",\"outcome\":\"ok\""), audit);
        assertTrue(audit.contains("\"client\":\"prova \"") && !audit.contains(KEY), audit);
    }

    @Test
    void longWorkReportsAndStops() throws Exception {
        try (Client client = new Client(KEY)) {
            client.send("{\"id\":\"s\",\"op\":\"slow\"}");
            assertEquals("progress", client.read().get("event").getAsString());
            assertEquals("DUPLICATE", code(client.ask("{\"id\":\"s\",\"op\":\"slow\"}")));
            client.send("{\"id\":\"c\",\"op\":\"cancel\",\"args\":{\"id\":\"s\"}}");
            JsonObject answer = client.read();
            while (!answer.has("ok") || answer.get("id").getAsString().equals("c")) {
                answer = client.read();
            }
            assertEquals("CANCELLED", code(answer));
        }
    }

    @Test
    void revokingSendsEverybodyOut() throws Exception {
        try (Client client = new Client(KEY)) {
            client.send("{\"id\":\"s\",\"op\":\"slow\"}");
            slowStarted.await();
            Files.delete(folder.resolve("link.json"));
            gate.look();
            try {
                while (client.read() != null) {
                    // What was already on its way.
                }
            } catch (IOException closed) {
                // Also a way to be sent out.
            }
        }
        assertFalse(Files.exists(folder.resolve("port")));
        allow("f".repeat(32), "\"server.read\"");
        try (Client old = new Client(KEY)) {
            assertEquals("FORBIDDEN", code(old.welcome));
        }
    }

    @Test
    void strangersDoNotKeepCairnOut() throws Exception {
        int port = Integer.parseInt(Files.readString(folder.resolve("port")));
        java.util.List<Socket> silent = new java.util.ArrayList<>();
        for (int i = 0; i < 10; i++) {
            silent.add(new Socket(InetAddress.getLoopbackAddress(), port));
        }
        try (Client client = new Client(KEY)) {
            assertEquals("letto", client.ask("{\"id\":\"1\",\"op\":\"read\"}").get("result").getAsString());
        }
        for (int i = 0; i < 5; i++) {
            new Client("f".repeat(32)).close();
        }
        long refusals = Files.readAllLines(folder.resolve("audit.log")).stream().filter(l -> l.contains("refused")).count();
        assertEquals(1, refusals);
        for (Socket socket : silent) {
            socket.close();
        }
    }

    @Test
    void floodsAndGiantsAreRefused() throws IOException {
        try (Client client = new Client(KEY)) {
            int refused = 0;
            for (int i = 0; i < Session.PER_SECOND * 3; i++) {
                client.send("{\"id\":\"r" + i + "\",\"op\":\"read\"}");
            }
            for (int i = 0; i < Session.PER_SECOND * 3; i++) {
                JsonObject answer = client.read();
                refused += answer.get("ok").getAsBoolean() ? 0 : 1;
            }
            assertTrue(refused >= Session.PER_SECOND, refused + " refused");
        }
        try (Client client = new Client(KEY)) {
            client.socket.getOutputStream().write(new byte[] {0x7F, 0, 0, 0});
            assertEquals("TOO_LARGE", code(client.read()));
            assertNull(client.read());
        }
        try (Client client = new Client(KEY)) {
            client.socket.getOutputStream().write(new byte[] {0, 0, 0, 2, '[', ']'});
            assertEquals("BAD_REQUEST", code(client.read()));
        }
    }
}
