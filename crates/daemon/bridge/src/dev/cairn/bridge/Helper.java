package dev.cairn.bridge;

import java.util.HashSet;
import java.util.Set;
import org.bukkit.Location;
import org.bukkit.block.Block;
import org.bukkit.entity.WanderingTrader;
import org.bukkit.inventory.Inventory;

/** What one helper carries and what it is doing. */
final class Helper {
    static final int ROOM = 27;

    WanderingTrader body;
    final Inventory bag;
    String name;
    Order order = Order.SEGUI;
    /** Where the order was given: work happens around here. */
    Location anchor;
    /** Set by the player with "casa". */
    Location home;
    Block target;
    int patience;
    int rest;
    int done;
    /** Position in the cycle of "tutto". */
    int step;
    int fishing;
    int warned;
    String lastSaid = "";
    String saved = "";
    final Set<Block> skipped = new HashSet<>();

    Helper(Inventory bag, String name) {
        this.bag = bag;
        this.name = name;
    }

    void begin(Order next) {
        order = next;
        anchor = body.getLocation();
        target = null;
        patience = 0;
        rest = 0;
        done = 0;
        step = 0;
        fishing = 0;
        lastSaid = "";
        skipped.clear();
        body.getPathfinder().stopPathfinding();
    }
}
