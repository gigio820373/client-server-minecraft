package dev.cairn.bridge;

import com.destroystokyo.paper.entity.Pathfinder;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ThreadLocalRandom;
import java.util.function.Predicate;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.Tag;
import org.bukkit.World;
import org.bukkit.block.Block;
import org.bukkit.block.Container;
import org.bukkit.block.Furnace;
import org.bukkit.block.data.Ageable;
import org.bukkit.block.data.type.Leaves;
import org.bukkit.entity.Animals;
import org.bukkit.entity.Entity;
import org.bukkit.entity.Item;
import org.bukkit.entity.Player;
import org.bukkit.entity.Sheep;
import org.bukkit.inventory.FurnaceInventory;
import org.bukkit.inventory.Inventory;
import org.bukkit.inventory.ItemStack;

/** How a helper carries out each order, a small step every half second. */
final class Work {
    private static final int HERD = 12;
    private static final Material[] FUEL = {Material.COAL, Material.CHARCOAL};

    /** One step of the current order. */
    void step(Helper helper, Player owner) {
        if (helper.paused) {
            return;
        }
        if (helper.rest > 0) {
            helper.rest--;
            return;
        }
        switch (helper.order) {
            case SEGUI -> follow(helper, owner);
            case FERMO -> { }
            case GUARDIA -> guard(helper);
            case ORTO -> farm(helper, owner);
            case LEGNA -> wood(helper, owner);
            case MINIERA -> mine(helper, owner);
            case ANIMALI -> animals(helper, owner);
            case RACCOGLI -> collect(helper, owner);
            case PESCA -> fish(helper, owner);
            case CUCINA -> cook(helper, owner);
            case CREA -> craft(helper, owner);
            case TORCE -> torches(helper, owner);
            case CASSA -> store(helper, owner);
            case PRENDI -> fetch(helper, owner);
            case TUTTO -> round(helper, owner);
            case TORNA -> back(helper, owner);
        }
    }

    void say(Helper helper, Player owner, String message) {
        // The same sentence twice in a row helps nobody.
        if (!message.equals(helper.lastSaid)) {
            helper.lastSaid = message;
            owner.sendMessage("[" + helper.name + "] " + message);
        }
    }

    /** The job is done: the next one in the queue starts, if any. */
    private void end(Helper helper, Player owner, String message) {
        say(helper, owner, message);
        if (!next(helper, owner)) {
            helper.begin(Order.SEGUI);
        }
    }

    /** Something is missing: stop here and drop what was to follow. */
    private void fail(Helper helper, Player owner, String message) {
        boolean more = !helper.plan.isEmpty();
        helper.plan.clear();
        say(helper, owner, message + (more ? " Ho annullato i lavori in coda." : ""));
        String said = helper.lastSaid;
        helper.begin(Order.SEGUI);
        helper.lastSaid = said;
    }

    /** Starts the next job of the queue; false if there is none. */
    boolean next(Helper helper, Player owner) {
        Plan.Step step = helper.plan.next();
        if (step == null) {
            return false;
        }
        Order order = Order.valueOf(step.job().toUpperCase(java.util.Locale.ROOT));
        helper.begin(order);
        helper.current = step;
        helper.queued = true;
        say(helper, owner, "Ora: " + step.text() + ".");
        return true;
    }

    /** How much was asked, or {@code otherwise}. */
    private static int goal(Helper helper, int otherwise) {
        return helper.current != null && helper.current.amount() > 0 ? helper.current.amount() : otherwise;
    }

    /** Counts towards the amount asked, if one was asked; "tutto" keeps its own count. */
    private void counted(Helper helper, Player owner, int amount) {
        if (helper.current != null) {
            helper.done += amount;
            if (helper.done >= goal(helper, Integer.MAX_VALUE)) {
                end(helper, owner, "Fatto: " + helper.done + ".");
            }
        }
    }

    private static void act(Helper helper) {
        helper.body.swingMainHand();
        helper.idle = 0;
    }

    /** Nothing to do for now: look again later, unless other jobs are waiting. */
    private void wait(Helper helper, Player owner, int halfSeconds) {
        helper.target = null;
        helper.rest = halfSeconds;
        if (helper.queued && ++helper.idle >= 3) {
            end(helper, owner, "Non c'è altro da fare qui: " + helper.done + " fatti.");
        }
    }

    private void follow(Helper helper, Player owner) {
        Location from = helper.body.getLocation();
        Location to = owner.getLocation();
        if (!from.getWorld().equals(to.getWorld()) || from.distanceSquared(to) > 20 * 20) {
            helper.body.teleport(to);
        } else if (from.distanceSquared(to) > 9) {
            helper.body.getPathfinder().moveTo(to, 0.85);
        } else {
            helper.body.getPathfinder().stopPathfinding();
        }
    }

    private void guard(Helper helper) {
        if (helper.anchor.getWorld().equals(helper.body.getWorld())
                && helper.body.getLocation().distanceSquared(helper.anchor) > 4) {
            helper.body.getPathfinder().moveTo(helper.anchor, 0.8);
        }
    }

    private void back(Helper helper, Player owner) {
        if (helper.home == null) {
            end(helper, owner, "Non ho una casa: portami lì e scrivi /bot casa");
            return;
        }
        if (!helper.home.getWorld().equals(helper.body.getWorld())
                || helper.body.getLocation().distanceSquared(helper.home) > 32 * 32) {
            helper.body.teleport(helper.home);
        }
        if (helper.body.getLocation().distanceSquared(helper.home) > 4) {
            helper.body.getPathfinder().moveTo(helper.home, 0.9);
        } else {
            say(helper, owner, "Sono a casa.");
            if (!next(helper, owner)) {
                helper.order = Order.FERMO;
                helper.current = null;
                helper.queued = false;
            }
        }
    }

    /** True once close enough to a spot; gives up on one it cannot reach. */
    private boolean reach(Helper helper, Location spot, Block block) {
        Location at = helper.body.getLocation();
        double dx = at.getX() - spot.getX();
        double dz = at.getZ() - spot.getZ();
        if (dx * dx + dz * dz <= 6.25 && Math.abs(at.getY() - spot.getY()) <= 9) {
            helper.patience = 0;
            return true;
        }
        if (++helper.patience > 30) {
            if (block != null) {
                helper.skipped.add(block);
            }
            helper.target = null;
            helper.patience = 0;
        } else {
            Pathfinder path = helper.body.getPathfinder();
            path.moveTo(spot, 0.75);
        }
        return false;
    }

    private boolean reach(Helper helper, Block block) {
        return reach(helper, block.getLocation().add(0.5, 0, 0.5), block);
    }

    /** The closest wanted block around where the order was given. */
    private Block nearest(Helper helper, int radius, int height, Predicate<Block> wanted) {
        Location from = helper.anchor;
        World world = from.getWorld();
        if (!world.equals(helper.body.getWorld())) {
            return null;
        }
        Location at = helper.body.getLocation();
        Block best = null;
        double closest = Double.MAX_VALUE;
        for (int x = -radius; x <= radius; x++) {
            for (int z = -radius; z <= radius; z++) {
                // Never load new ground just to look.
                if (!world.isChunkLoaded((from.getBlockX() + x) >> 4, (from.getBlockZ() + z) >> 4)) {
                    continue;
                }
                for (int y = -height; y <= height; y++) {
                    Block block = world.getBlockAt(from.getBlockX() + x, from.getBlockY() + y, from.getBlockZ() + z);
                    if (!wanted.test(block) || helper.skipped.contains(block)) {
                        continue;
                    }
                    double distance = block.getLocation().distanceSquared(at);
                    if (distance < closest) {
                        best = block;
                        closest = distance;
                    }
                }
            }
        }
        return best;
    }

    /** Keeps the current target while it is still wanted, else looks for one. */
    private Block aim(Helper helper, int radius, int height, Predicate<Block> wanted) {
        if (helper.target == null || !wanted.test(helper.target)) {
            helper.target = nearest(helper, radius, height, wanted);
            helper.patience = 0;
        }
        return helper.target;
    }

    private void forbidden(Helper helper, Player owner, Block block) {
        helper.skipped.add(block);
        helper.target = null;
        say(helper, owner, "Lì non hai il permesso, quindi non tocco.");
    }

    void keep(Helper helper, ItemStack item) {
        for (ItemStack rest : helper.bag.addItem(item).values()) {
            helper.body.getWorld().dropItemNaturally(helper.body.getLocation(), rest);
        }
    }

    // ---- orto

    private static boolean ripe(Block block) {
        Material type = block.getType();
        if (type != Material.WHEAT && type != Material.CARROTS && type != Material.POTATOES
                && type != Material.BEETROOTS) {
            return false;
        }
        Ageable data = (Ageable) block.getBlockData();
        return data.getAge() == data.getMaximumAge();
    }

    private static Material seedOf(Material crop) {
        if (crop == Material.WHEAT) return Material.WHEAT_SEEDS;
        if (crop == Material.CARROTS) return Material.CARROT;
        if (crop == Material.POTATOES) return Material.POTATO;
        return Material.BEETROOT_SEEDS;
    }

    private static Material cropOf(Material seed) {
        if (seed == Material.WHEAT_SEEDS) return Material.WHEAT;
        if (seed == Material.CARROT) return Material.CARROTS;
        if (seed == Material.POTATO) return Material.POTATOES;
        return Material.BEETROOTS;
    }

    private void farm(Helper helper, Player owner) {
        if (Bag.full(helper.bag)) {
            // With a queue the next job may well be the one that empties the bag.
            end(helper, owner, "Lo zaino è pieno: /bot cassa o /bot dammi");
            return;
        }
        boolean sowing = Bag.has(helper.bag, Bag::isSeed);
        Block spot = aim(helper, 16, 3, b -> ripe(b)
                || sowing && b.getType() == Material.FARMLAND && b.getRelative(0, 1, 0).getType() == Material.AIR);
        if (spot == null) {
            wait(helper, owner, 10);
            return;
        }
        if (!reach(helper, spot)) {
            return;
        }
        if (spot.getType() == Material.FARMLAND) {
            int slot = Bag.find(helper.bag, Bag::isSeed);
            if (slot >= 0) {
                Material seed = helper.bag.getItem(slot).getType();
                Block above = spot.getRelative(0, 1, 0);
                if (!Guard.placing(owner, above, cropOf(seed))) {
                    forbidden(helper, owner, spot);
                    return;
                }
                above.setType(cropOf(seed));
                Bag.use(helper.bag, slot);
            }
        } else {
            if (!Guard.breaking(owner, spot)) {
                forbidden(helper, owner, spot);
                return;
            }
            Material seed = seedOf(spot.getType());
            for (ItemStack drop : spot.getDrops()) {
                keep(helper, drop);
            }
            // One seed goes straight back into the ground.
            if (Bag.take(helper.bag, seed, 1)) {
                Ageable data = (Ageable) spot.getBlockData();
                data.setAge(0);
                spot.setBlockData(data);
            } else {
                spot.setType(Material.AIR);
            }
            helper.done++;
            if (helper.done >= goal(helper, Integer.MAX_VALUE)) {
                end(helper, owner, "Raccolti " + helper.done + ".");
                return;
            }
        }
        act(helper);
        helper.target = null;
    }

    // ---- legna

    /** A trunk with natural leaves on top; logs in buildings have none. */
    private static boolean tree(Block block) {
        if (!Tag.LOGS.isTagged(block.getType())) {
            return false;
        }
        for (int up = 1; up < 24; up++) {
            Block above = block.getRelative(0, up, 0);
            if (Tag.LOGS.isTagged(above.getType())) {
                continue;
            }
            return Tag.LEAVES.isTagged(above.getType()) && !((Leaves) above.getBlockData()).isPersistent();
        }
        return false;
    }

    /** All the logs of the same kind that touch, from one of them. */
    private static List<Block> trunk(Block start) {
        List<Block> logs = new ArrayList<>();
        Set<Block> seen = new HashSet<>();
        ArrayDeque<Block> next = new ArrayDeque<>();
        next.add(start);
        seen.add(start);
        while (!next.isEmpty() && logs.size() < 48) {
            Block block = next.poll();
            logs.add(block);
            for (int x = -1; x <= 1; x++) {
                for (int y = 0; y <= 1; y++) {
                    for (int z = -1; z <= 1; z++) {
                        Block side = block.getRelative(x, y, z);
                        if (side.getType() == start.getType() && seen.add(side)) {
                            next.add(side);
                        }
                    }
                }
            }
        }
        return logs;
    }

    private void wood(Helper helper, Player owner) {
        if (helper.done >= goal(helper, 64) || Bag.full(helper.bag)) {
            end(helper, owner, "Basta legna per ora: " + helper.done + " tronchi.");
            return;
        }
        Block log = aim(helper, 24, 4, Work::tree);
        if (log == null) {
            end(helper, owner, helper.done > 0 ? "Ho tagliato " + helper.done + " tronchi." : "Non trovo alberi.");
            return;
        }
        if (!reach(helper, log)) {
            return;
        }
        Material kind = log.getType();
        // Start from the foot of the trunk, whichever log was nearest.
        while (log.getRelative(0, -1, 0).getType() == kind) {
            log = log.getRelative(0, -1, 0);
        }
        Block ground = log.getRelative(0, -1, 0);
        for (Block part : trunk(log)) {
            if (!Guard.breaking(owner, part)) {
                forbidden(helper, owner, part);
                return;
            }
            // Bare hands work too; an axe, if carried, gives its drops and wears out.
            int axe = Bag.find(helper.bag, m -> m.name().endsWith("_AXE"));
            for (ItemStack drop : axe >= 0 ? part.getDrops(helper.bag.getItem(axe)) : part.getDrops()) {
                keep(helper, drop);
            }
            part.setType(Material.AIR);
            if (axe >= 0) {
                Bag.wear(helper.bag, axe);
            }
            helper.done++;
        }
        replant(helper, owner, kind, ground, log);
        act(helper);
        helper.target = null;
        helper.rest = 3;
    }

    private void replant(Helper helper, Player owner, Material log, Block ground, Block at) {
        Material soil = ground.getType();
        if (soil != Material.DIRT && soil != Material.GRASS_BLOCK && soil != Material.PODZOL) {
            return;
        }
        Material sapling = Material.matchMaterial(log.name().replace("_LOG", "_SAPLING"));
        // Only a sapling it really has: nothing comes out of thin air.
        if (sapling != null && at.getType() == Material.AIR && Bag.count(helper.bag, sapling) > 0
                && Guard.placing(owner, at, sapling)) {
            Bag.take(helper.bag, sapling, 1);
            at.setType(sapling);
        }
    }

    // ---- miniera

    private static boolean ore(Block block) {
        String name = block.getType().name();
        if (!name.endsWith("_ORE") && block.getType() != Material.ANCIENT_DEBRIS) {
            return false;
        }
        boolean seen = false;
        int[][] sides = {{1, 0, 0}, {-1, 0, 0}, {0, 1, 0}, {0, -1, 0}, {0, 0, 1}, {0, 0, -1}};
        for (int[] side : sides) {
            Material next = block.getRelative(side[0], side[1], side[2]).getType();
            // Never open a way for lava.
            if (next == Material.LAVA) {
                return false;
            }
            seen |= next == Material.AIR || next == Material.CAVE_AIR;
        }
        // Only what a player could see: no looking through stone.
        return seen;
    }

    private void mine(Helper helper, Player owner) {
        int pick = Bag.find(helper.bag, m -> m.name().endsWith("_PICKAXE"));
        if (pick < 0) {
            fail(helper, owner, "Mi serve un piccone: mettilo nel mio zaino (/bot zaino).");
            return;
        }
        if (Bag.full(helper.bag)) {
            end(helper, owner, "Lo zaino è pieno.");
            return;
        }
        if (helper.done >= goal(helper, Integer.MAX_VALUE)) {
            end(helper, owner, "Presi " + helper.done + " minerali.");
            return;
        }
        ItemStack tool = helper.bag.getItem(pick);
        Block block = aim(helper, 16, 6, Work::ore);
        if (block == null) {
            end(helper, owner, helper.done > 0 ? "Presi " + helper.done + " minerali." : "Non vedo minerali qui.");
            return;
        }
        if (!reach(helper, block)) {
            return;
        }
        if (block.getDrops(tool).isEmpty()) {
            helper.skipped.add(block);
            helper.target = null;
            say(helper, owner, "Per certi minerali mi serve un piccone migliore.");
            return;
        }
        if (!Guard.breaking(owner, block)) {
            forbidden(helper, owner, block);
            return;
        }
        java.util.Collection<ItemStack> drops = block.getDrops(tool);
        block.setType(Material.AIR);
        Bag.wear(helper.bag, pick);
        drops.forEach(drop -> keep(helper, drop));
        helper.done++;
        act(helper);
        helper.target = null;
        helper.rest = 2;
    }

    // ---- animali

    private void animals(Helper helper, Player owner) {
        List<Animals> near = new ArrayList<>();
        for (Entity entity : helper.body.getNearbyEntities(14, 4, 14)) {
            if (entity instanceof Animals animal) {
                near.add(animal);
            }
        }
        if (near.isEmpty()) {
            say(helper, owner, "Non vedo animali: portami vicino al recinto.");
            wait(helper, owner, 20);
            return;
        }
        if (Bag.has(helper.bag, m -> m == Material.SHEARS)) {
            for (Animals animal : near) {
                if (animal instanceof Sheep sheep && sheep.isAdult() && !sheep.isSheared()) {
                    if (reach(helper, sheep.getLocation(), null)) {
                        if (!Guard.touching(owner, sheep)) {
                            say(helper, owner, "Lì non hai il permesso, quindi non tocco.");
                            wait(helper, owner, 20);
                            return;
                        }
                        Material wool = Material.matchMaterial(sheep.getColor().name() + "_WOOL");
                        sheep.setSheared(true);
                        keep(helper, new ItemStack(wool, 1 + ThreadLocalRandom.current().nextInt(3)));
                        Bag.wear(helper.bag, Bag.find(helper.bag, m -> m == Material.SHEARS));
                        act(helper);
                        helper.rest = 2;
                        counted(helper, owner, 1);
                    }
                    return;
                }
            }
        }
        for (Animals animal : near) {
            if (!animal.isAdult() || !animal.canBreed() || animal.isLoveMode()) {
                continue;
            }
            // Enough is enough: a crowded pen slows the whole server.
            if (near.stream().filter(a -> a.getType() == animal.getType()).count() >= HERD) {
                continue;
            }
            int slot = Bag.find(helper.bag, m -> animal.isBreedItem(m));
            if (slot < 0) {
                continue;
            }
            if (reach(helper, animal.getLocation(), null)) {
                if (!Guard.touching(owner, animal)) {
                    wait(helper, owner, 20);
                    return;
                }
                animal.setLoveModeTicks(600);
                Bag.use(helper.bag, slot);
                act(helper);
                helper.rest = 2;
                counted(helper, owner, 1);
            }
            return;
        }
        wait(helper, owner, 20);
    }

    // ---- raccogli

    private Item loose(Helper helper, double radius) {
        Item best = null;
        double closest = Double.MAX_VALUE;
        for (Entity entity : helper.body.getNearbyEntities(radius, 4, radius)) {
            // Leave alone what has only just been thrown.
            if (entity instanceof Item item && item.getTicksLived() > 100) {
                double distance = item.getLocation().distanceSquared(helper.body.getLocation());
                if (distance < closest) {
                    best = item;
                    closest = distance;
                }
            }
        }
        return best;
    }

    private boolean collect(Helper helper, Player owner) {
        Item item = loose(helper, 16);
        if (item == null) {
            wait(helper, owner, 6);
            return false;
        }
        if (Bag.full(helper.bag)) {
            end(helper, owner, "Lo zaino è pieno.");
            return false;
        }
        if (reach(helper, item.getLocation(), null)) {
            int amount = item.getItemStack().getAmount();
            keep(helper, item.getItemStack());
            item.remove();
            helper.idle = 0;
            counted(helper, owner, amount);
        }
        return true;
    }

    // ---- pesca

    private void fish(Helper helper, Player owner) {
        if (!Bag.has(helper.bag, m -> m == Material.FISHING_ROD)) {
            fail(helper, owner, "Mi serve una canna da pesca nello zaino.");
            return;
        }
        if (Bag.full(helper.bag)) {
            end(helper, owner, "Zaino pieno di pesce!");
            return;
        }
        Block water = aim(helper, 10, 3,
                b -> b.getType() == Material.WATER && b.getRelative(0, 1, 0).getType() == Material.AIR);
        if (water == null) {
            end(helper, owner, "Non c'è acqua qui vicino.");
            return;
        }
        Location spot = water.getLocation().add(0.5, 0, 0.5);
        if (helper.body.getLocation().distanceSquared(spot) > 16) {
            reach(helper, spot, water);
            return;
        }
        helper.body.getPathfinder().stopPathfinding();
        if (helper.fishing <= 0) {
            helper.fishing = 30 + ThreadLocalRandom.current().nextInt(30);
            act(helper);
        } else if (--helper.fishing == 0) {
            keep(helper, new ItemStack(ThreadLocalRandom.current().nextInt(4) == 0 ? Material.SALMON : Material.COD));
            Bag.wear(helper.bag, Bag.find(helper.bag, m -> m == Material.FISHING_ROD));
            act(helper);
            if (++helper.done >= goal(helper, helper.queued ? 16 : Integer.MAX_VALUE)) {
                end(helper, owner, "Pescati " + helper.done + ".");
            }
        }
    }

    // ---- cucina

    private static Material cooked(Material raw) {
        return switch (raw) {
            case BEEF -> Material.COOKED_BEEF;
            case PORKCHOP -> Material.COOKED_PORKCHOP;
            case CHICKEN -> Material.COOKED_CHICKEN;
            case MUTTON -> Material.COOKED_MUTTON;
            case RABBIT -> Material.COOKED_RABBIT;
            case COD -> Material.COOKED_COD;
            case SALMON -> Material.COOKED_SALMON;
            case POTATO -> Material.BAKED_POTATO;
            case RAW_IRON -> Material.IRON_INGOT;
            case RAW_GOLD -> Material.GOLD_INGOT;
            case RAW_COPPER -> Material.COPPER_INGOT;
            default -> null;
        };
    }

    private static boolean smelting(Block block) {
        return block.getState() instanceof Furnace furnace && furnace.getInventory().getSmelting() != null
                && block.getType() == Material.FURNACE;
    }

    private static boolean furnaceNeeds(Helper helper, Block block) {
        if (block.getType() != Material.FURNACE || !(block.getState() instanceof Furnace furnace)) {
            return false;
        }
        FurnaceInventory inside = furnace.getInventory();
        boolean output = inside.getResult() != null;
        boolean input = inside.getSmelting() == null && Bag.has(helper.bag, m -> cooked(m) != null)
                && (inside.getFuel() != null || Bag.has(helper.bag, m -> m == FUEL[0] || m == FUEL[1]));
        return output || input;
    }

    private boolean cook(Helper helper, Player owner) {
        // What is inside a furnace belongs to someone: it uses only those it was given.
        if (!hasAssigned(helper, b -> b.getType() == Material.FURNACE)) {
            fail(helper, owner, "Guarda la tua fornace e scrivi /bot assegna: uso solo quelle.");
            return false;
        }
        Block block = assignedFurnace(helper);
        if (block == null) {
            // Still smelting is not the same as nothing to do.
            if (assignedBlock(helper, Work::smelting) != null) {
                helper.rest = 20;
            } else {
                wait(helper, owner, 20);
            }
            return false;
        }
        if (!reach(helper, block)) {
            return true;
        }
        if (!Guard.using(owner, block)) {
            forbidden(helper, owner, block);
            return false;
        }
        FurnaceInventory inside = ((Furnace) block.getState()).getInventory();
        ItemStack result = inside.getResult();
        int out = 0;
        if (result != null) {
            out = result.getAmount();
            keep(helper, result);
            inside.setResult(null);
        }
        int raw = Bag.find(helper.bag, m -> cooked(m) != null);
        if (inside.getSmelting() == null && raw >= 0) {
            if (inside.getFuel() == null) {
                int fuel = Bag.find(helper.bag, m -> m == FUEL[0] || m == FUEL[1]);
                if (fuel >= 0) {
                    inside.setFuel(helper.bag.getItem(fuel));
                    helper.bag.setItem(fuel, null);
                }
            }
            if (inside.getFuel() != null) {
                inside.setSmelting(helper.bag.getItem(raw));
                helper.bag.setItem(raw, null);
            }
        }
        act(helper);
        helper.target = null;
        helper.rest = 4;
        if (out > 0) {
            counted(helper, owner, out);
        }
        return true;
    }

    // ---- torce

    private static boolean dark(Block block) {
        return block.getType() == Material.AIR && block.getLightFromBlocks() < 2 && block.getLightLevel() < 8
                && block.getRelative(0, -1, 0).getType().isOccluding()
                && block.getRelative(0, -1, 0).getType() != Material.FARMLAND;
    }

    private void torches(Helper helper, Player owner) {
        if (!Bag.has(helper.bag, m -> m == Material.TORCH)) {
            // Four torches from a coal and a stick, as at a crafting table.
            Material coal = Bag.count(helper.bag, Material.COAL) > 0 ? Material.COAL : Material.CHARCOAL;
            if (Bag.count(helper.bag, coal) > 0 && Bag.take(helper.bag, Material.STICK, 1)) {
                Bag.take(helper.bag, coal, 1);
                keep(helper, new ItemStack(Material.TORCH, 4));
            } else {
                fail(helper, owner, "Mi servono torce, oppure carbone e bastoni.");
                return;
            }
        }
        Block spot = aim(helper, 12, 3, Work::dark);
        if (spot == null) {
            end(helper, owner, "Ora è tutto illuminato.");
            return;
        }
        if (!reach(helper, spot)) {
            return;
        }
        if (!Guard.placing(owner, spot, Material.TORCH)) {
            forbidden(helper, owner, spot);
            return;
        }
        spot.setType(Material.TORCH);
        Bag.take(helper.bag, Material.TORCH, 1);
        if (++helper.done >= goal(helper, Integer.MAX_VALUE)) {
            end(helper, owner, "Messe " + helper.done + " torce.");
            return;
        }
        helper.target = null;
        helper.rest = 2;
    }

    // ---- casse

    private static boolean isChest(Block block) {
        Material type = block.getType();
        return type == Material.CHEST || type == Material.BARREL || type == Material.TRAPPED_CHEST;
    }

    private static boolean hasAssigned(Helper helper, Predicate<Block> kind) {
        return helper.assigned.stream().anyMatch(at -> at.isWorldLoaded()
                && at.getWorld().isChunkLoaded(at.getBlockX() >> 4, at.getBlockZ() >> 4) && kind.test(at.getBlock()));
    }

    /** The closest assigned block of a kind, in the helper's world and not too far. */
    private static Block assignedBlock(Helper helper, Predicate<Block> kind) {
        Location here = helper.body.getLocation();
        Block best = null;
        double closest = 48 * 48;
        for (Location at : helper.assigned) {
            if (!at.isWorldLoaded() || !at.getWorld().equals(here.getWorld())
                    || !at.getWorld().isChunkLoaded(at.getBlockX() >> 4, at.getBlockZ() >> 4)
                    || !kind.test(at.getBlock()) || helper.skipped.contains(at.getBlock())) {
                continue;
            }
            double distance = at.distanceSquared(here);
            if (distance <= closest) {
                best = at.getBlock();
                closest = distance;
            }
        }
        return best;
    }

    private static Block assignedFurnace(Helper helper) {
        return assignedBlock(helper, b -> furnaceNeeds(helper, b));
    }

    /** An assigned chest if the owner chose any, else the closest one. */
    private Block chest(Helper helper) {
        return hasAssigned(helper, Work::isChest) ? assignedBlock(helper, Work::isChest)
                : aim(helper, 16, 3, Work::isChest);
    }

    private Inventory chestFor(Helper helper, Player owner) {
        Block block = chest(helper);
        if (block == null) {
            fail(helper, owner, "Non trovo una cassa che posso usare qui vicino.");
            return null;
        }
        if (!reach(helper, block) || !(block.getState() instanceof Container box)) {
            return null;
        }
        if (!Guard.using(owner, block)) {
            forbidden(helper, owner, block);
            return null;
        }
        return box.getInventory();
    }

    /** Leaves tools, a little food and something to sow in the bag. */
    private void unload(Helper helper, Inventory chest) {
        int meals = 0;
        Set<Material> seeds = new HashSet<>();
        for (int slot = 0; slot < helper.bag.getSize(); slot++) {
            ItemStack item = helper.bag.getItem(slot);
            if (item == null || Bag.isTool(item.getType())) {
                continue;
            }
            if (Bag.isMeal(item.getType()) && meals++ < 1) {
                continue;
            }
            if (Bag.isSeed(item.getType()) && seeds.add(item.getType())) {
                continue;
            }
            Map<Integer, ItemStack> rest = chest.addItem(item);
            helper.bag.setItem(slot, rest.isEmpty() ? null : rest.get(0));
        }
    }

    private void store(Helper helper, Player owner) {
        Inventory chest = chestFor(helper, owner);
        if (chest != null) {
            unload(helper, chest);
            end(helper, owner, "Fatto con la cassa.");
        }
    }

    private void fetch(Helper helper, Player owner) {
        if (!hasAssigned(helper, Work::isChest)) {
            fail(helper, owner, "Per prendere roba guarda una cassa e scrivi /bot assegna: prendo solo da quelle.");
            return;
        }
        Inventory chest = chestFor(helper, owner);
        if (chest == null) {
            return;
        }
        // One stack of each thing the helper is missing.
        List<Predicate<Material>> needs = List.of(
                m -> m.name().endsWith("_PICKAXE"), m -> m.name().endsWith("_SWORD"),
                m -> m.name().endsWith("_AXE"), m -> m == Material.SHEARS, m -> m == Material.FISHING_ROD,
                m -> m == Material.WHEAT_SEEDS, m -> m == Material.CARROT, m -> m == Material.POTATO,
                m -> m == Material.WHEAT, Bag::isMeal, m -> m == Material.TORCH,
                m -> m == Material.COAL, m -> m == Material.STICK);
        int taken = 0;
        for (Predicate<Material> need : needs) {
            int slot = Bag.find(chest, need);
            if (slot >= 0 && !Bag.has(helper.bag, need) && !Bag.full(helper.bag)) {
                helper.bag.addItem(chest.getItem(slot));
                chest.setItem(slot, null);
                taken++;
            }
        }
        end(helper, owner, taken > 0 ? "Ho preso quello che mi serve." : "Non c'è niente che mi serva.");
    }

    // ---- crea

    private void craft(Helper helper, Player owner) {
        if (helper.current == null) {
            end(helper, owner, "Scrivi /bot crea seguito dal nome, per esempio /bot crea torcia 8");
            return;
        }
        Material wanted = Crafter.named(helper.current.item());
        if (wanted == null) {
            fail(helper, owner, "Non conosco l'oggetto " + helper.current.item() + ".");
            return;
        }
        Crafter.Way way = Crafter.possible(helper.bag, wanted);
        if (way == null) {
            String made = helper.done > 0 ? "Ne ho fatti " + helper.done + ", poi basta. " : "";
            fail(helper, owner, made + Crafter.missing(wanted));
            return;
        }
        if (way.table()) {
            Block table = aim(helper, 16, 3, b -> b.getType() == Material.CRAFTING_TABLE);
            if (table == null) {
                fail(helper, owner, "Mi serve un banco da lavoro qui vicino.");
                return;
            }
            if (!reach(helper, table)) {
                return;
            }
            if (!Guard.using(owner, table)) {
                fail(helper, owner, "Non hai il permesso di usare quel banco.");
                return;
            }
        }
        if (!Crafter.make(helper.bag, way)) {
            fail(helper, owner, "Non ho posto nello zaino.");
            return;
        }
        act(helper);
        helper.done += way.result().getAmount();
        helper.target = null;
        helper.rest = 1;
        if (helper.done >= goal(helper, 1)) {
            end(helper, owner, "Fatti " + helper.done + " " + wanted.name().toLowerCase(java.util.Locale.ROOT) + ".");
        }
    }

    // ---- tutto

    /** Each part of the round runs until it has nothing left, then the next. */
    private void round(Helper helper, Player owner) {
        boolean busy = false;
        switch (helper.step) {
            case 0 -> {
                boolean sowing = Bag.has(helper.bag, Bag::isSeed);
                Predicate<Block> field = b -> ripe(b) || sowing && b.getType() == Material.FARMLAND
                        && b.getRelative(0, 1, 0).getType() == Material.AIR;
                if (!Bag.full(helper.bag) && aim(helper, 16, 3, field) != null) {
                    farm(helper, owner);
                    busy = true;
                }
            }
            case 1 -> busy = !Bag.full(helper.bag) && loose(helper, 16) != null && collect(helper, owner);
            case 2 -> {
                // A minute or so with the animals is enough.
                if (helper.done++ < 40) {
                    animals(helper, owner);
                    busy = helper.rest <= 2;
                }
            }
            case 3 -> busy = assignedFurnace(helper) != null && cook(helper, owner);
            default -> {
                Block block = chest(helper);
                if (block != null) {
                    busy = true;
                    if (reach(helper, block) && block.getState() instanceof Container box && Guard.using(owner, block)) {
                        unload(helper, box.getInventory());
                        busy = false;
                        helper.rest = 60;
                    }
                }
            }
        }
        if (!busy) {
            helper.step = (helper.step + 1) % 5;
            helper.done = 0;
            helper.target = null;
            helper.skipped.clear();
        }
    }
}
