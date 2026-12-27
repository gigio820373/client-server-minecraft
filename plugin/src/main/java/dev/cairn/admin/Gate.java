package dev.cairn.admin;

import com.google.gson.JsonObject;
import java.io.IOException;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Supplier;

/** Listens on this computer only, and only while Cairn has given a key. */
final class Gate implements AutoCloseable {
    static final int MAX_CLIENTS = 4;
    /** Connections that have not shown the key yet: counted apart, and not for long. */
    static final int MAX_STRANGERS = 16;
    private static final long LOOK_MS = 1_000;

    private final Path folder;
    private final Operations operations;
    private final Supplier<JsonObject> about;
    private final Audit audit;
    private final Set<Session> sessions = ConcurrentHashMap.newKeySet();
    private volatile Link link = Link.CLOSED;
    private volatile ServerSocket listener;
    private volatile boolean closed;

    Gate(Path folder, Operations operations, Supplier<JsonObject> about) {
        this.folder = folder;
        this.operations = operations;
        this.about = about;
        this.audit = new Audit(folder.resolve("audit.log"));
    }

    void start() {
        Thread.ofVirtual().name("cairn-admin-link").start(() -> {
            while (!closed) {
                look();
                try {
                    Thread.sleep(LOOK_MS);
                } catch (InterruptedException e) {
                    return;
                }
            }
        });
    }

    /** Follows the file: a new key or fewer permissions send everybody out. */
    synchronized void look() {
        Link now = Link.read(folder.resolve("link.json"));
        if (closed || now.equals(link)) {
            return;
        }
        link = now;
        sessions.forEach(Session::close);
        try {
            if (!now.isOpen()) {
                stopListening();
            } else if (listener == null) {
                ServerSocket socket = new ServerSocket(0, MAX_CLIENTS, InetAddress.getLoopbackAddress());
                listener = socket;
                Files.writeString(folder.resolve("port"), Integer.toString(socket.getLocalPort()));
                Thread.ofVirtual().name("cairn-admin-accept").start(() -> accept(socket));
            }
        } catch (IOException e) {
            // Tried again when the file changes; the game goes on regardless.
            System.err.println("[CairnAdmin] link: " + e.getMessage());
        }
    }

    private void accept(ServerSocket socket) {
        while (!socket.isClosed()) {
            try {
                Socket client = socket.accept();
                long known = sessions.stream().filter(Session::isGreeted).count();
                if (known >= MAX_CLIENTS
                        || sessions.size() - known >= MAX_STRANGERS
                        || !client.getInetAddress().isLoopbackAddress()) {
                    client.close();
                    continue;
                }
                Session session = new Session(client, () -> link, operations, about, audit);
                sessions.add(session);
                Thread.ofVirtual().name("cairn-admin-door").start(() -> {
                    try {
                        Thread.sleep(Session.HANDSHAKE_MS);
                    } catch (InterruptedException e) {
                        return;
                    }
                    // The whole greeting, not each byte of it.
                    if (!session.isGreeted()) {
                        session.close();
                    }
                });
                Thread.ofVirtual().name("cairn-admin-session").start(() -> {
                    try {
                        session.run();
                    } finally {
                        sessions.remove(session);
                    }
                });
            } catch (IOException e) {
                // Closed on purpose, or one client that vanished while joining.
            }
        }
    }

    private void stopListening() throws IOException {
        ServerSocket old = listener;
        listener = null;
        Files.deleteIfExists(folder.resolve("port"));
        if (old != null) {
            old.close();
        }
    }

    @Override
    public synchronized void close() {
        closed = true;
        link = Link.CLOSED;
        sessions.forEach(Session::close);
        try {
            stopListening();
        } catch (IOException e) {
            // The server is stopping anyway.
        }
    }
}
