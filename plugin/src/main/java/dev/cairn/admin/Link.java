package dev.cairn.admin;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.EnumSet;
import java.util.Set;

/**
 * Who may connect: the key and the permissions Cairn writes in `link.json`.
 * Without the file, or with one that does not read, nobody may.
 */
record Link(String key, Set<Permission> permissions) {
    static final Link CLOSED = new Link("", Set.of());

    static Link read(Path file) {
        try {
            JsonObject json = JsonParser.parseString(Files.readString(file)).getAsJsonObject();
            String key = json.get("key").getAsString();
            if (key.length() < 32) {
                return CLOSED;
            }
            Set<Permission> granted = EnumSet.noneOf(Permission.class);
            for (JsonElement id : json.getAsJsonArray("permissions")) {
                Permission.of(id.getAsString()).ifPresent(granted::add);
            }
            return new Link(key, Set.copyOf(granted));
        } catch (IOException | RuntimeException absentOrBroken) {
            return CLOSED;
        }
    }

    boolean isOpen() {
        return !key.isEmpty();
    }
}
