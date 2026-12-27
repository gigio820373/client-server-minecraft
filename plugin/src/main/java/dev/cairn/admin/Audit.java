package dev.cairn.admin;

import com.google.gson.JsonObject;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.nio.file.StandardOpenOption;

/** Who asked for a change, when, and how it ended. Never keys or whole requests. */
final class Audit {
    private static final long LIMIT = 1024 * 1024;
    private final Path file;

    Audit(Path file) {
        this.file = file;
    }

    private long lastRefusal;
    private int unwritten;

    /** At most one line a minute: refusals must not push the history out. */
    synchronized void refused() {
        long now = System.currentTimeMillis();
        if (now - lastRefusal < 60_000) {
            unwritten++;
            return;
        }
        lastRefusal = now;
        write("", "link", unwritten == 0 ? "" : "altri " + unwritten + " prima", "refused");
        unwritten = 0;
    }

    synchronized void write(String client, String operation, String about, String outcome) {
        JsonObject line = new JsonObject();
        line.addProperty("at", System.currentTimeMillis() / 1000);
        line.addProperty("client", client);
        line.addProperty("operation", operation);
        line.addProperty("about", about);
        line.addProperty("outcome", outcome);
        try {
            if (Files.exists(file) && Files.size(file) > LIMIT) {
                Files.move(file, file.resolveSibling("audit.previous.log"), StandardCopyOption.REPLACE_EXISTING);
            }
            Files.writeString(file, line + "\n", StandardOpenOption.CREATE, StandardOpenOption.APPEND);
        } catch (IOException e) {
            // A full disk must not stop the game; the answer still tells the client.
            System.err.println("[CairnAdmin] audit: " + e.getMessage());
        }
    }
}
