package dev.cairn.admin;

import java.util.Arrays;
import java.util.Optional;

/** What a linked client may do. Checked here, on the server, for every request. */
enum Permission {
    SERVER_READ("server.read"),
    WORLDS_READ("worlds.read"),
    PLAYERS_READ("players.read"),
    INVENTORIES_READ("inventories.read"),
    BLOCKS_READ("blocks.read"),
    ENTITIES_READ("entities.read"),
    SETTINGS_WRITE("settings.write"),
    WORLDS_WRITE("worlds.write"),
    BLOCKS_WRITE("blocks.write"),
    PLAYERS_WRITE("players.write"),
    INVENTORIES_WRITE("inventories.write"),
    ENTITIES_WRITE("entities.write");

    final String id;

    Permission(String id) {
        this.id = id;
    }

    static Optional<Permission> of(String id) {
        return Arrays.stream(values()).filter(p -> p.id.equals(id)).findFirst();
    }

    boolean changes() {
        return id.endsWith(".write");
    }
}
