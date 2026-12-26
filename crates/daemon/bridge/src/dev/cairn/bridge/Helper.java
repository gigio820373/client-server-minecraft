package dev.cairn.bridge;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import org.bukkit.Location;
import org.bukkit.block.Block;
import org.bukkit.entity.WanderingTrader;
import org.bukkit.inventory.Inventory;

/** What one helper carries and what it is doing. */
final class Helper {
    static final int ROOM = 27;
    static final List<String> ACTIVITIES = List.of("orto", "raccogli", "animali", "cucina", "legna", "cassa");

    WanderingTrader body;
    final Inventory bag;
    String name;
    Order order = Order.SEGUI;
    /** Where the order was given: work happens around here. */
    Location anchor;
    /** Set by the player with "casa". */
    Location home;
    /** Where "vai" leads and where the owner last died. */
    Location goal;
    Location death;
    Block target;
    int patience;
    int rest;
    int done;
    /** Position in the cycle of "tutto". */
    int step;
    int fishing;
    int warned;
    /** Half seconds lived, for things done now and then. */
    int beat;
    String lastSaid = "";
    String saved = "";
    final Set<Block> skipped = new HashSet<>();
    final Plan plan = new Plan();
    /** Chests and furnaces the owner gave to the helper. */
    final List<Location> assigned = new ArrayList<>();
    final Set<String> activities = new LinkedHashSet<>(List.of("orto", "raccogli", "animali", "cucina", "cassa"));
    boolean defending = true;
    /** The two corners being chosen, and the field once given. */
    Location corner1;
    Location corner2;
    Location field1;
    Location field2;
    /** A dig or build: shown first, carried out after "conferma". */
    Builder.Job job;
    boolean confirmed;
    /** What the last build put down, so that it can be undone. */
    final List<Builder.Placed> built = new ArrayList<>();
    final Rules.Progress progress = new Rules.Progress(16);
    int retries;
    /** The job in progress, when it has an end. */
    Plan.Step current;
    boolean paused;
    /** True when the job came from the queue: it ends when there is nothing left to do. */
    boolean queued;
    int idle;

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
        current = null;
        queued = false;
        paused = false;
        idle = 0;
        confirmed = false;
        retries = 0;
        progress.reset();
        skipped.clear();
        body.getPathfinder().stopPathfinding();
    }
}
