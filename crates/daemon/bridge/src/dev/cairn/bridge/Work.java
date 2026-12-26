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

    private void end(Helper helper, Player owner, String message) {
        say(helper, owner, message);
        helper.order = Order.SEGUI;
        helper.target = null;
    }

    /** Nothing to do for now: look again later. */
    private void wait(Helper helper, int halfSeconds) {
        helper.target = null;
        helper.rest = halfSeconds;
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
            helper.order = Order.FERMO;
            say(helper, owner, "Sono a casa.");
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
            end(helper, owner, "Lo zaino è pieno: /bot cassa o /bot dammi");
            return;
        }
        boolean sowing = Bag.has(helper.bag, Bag::isSeed);
        Block spot = aim(helper, 16, 3, b -> ripe(b)
                || sowing && b.getType() == Material.FARMLAND && b.getRelative(0, 1, 0).getType() == Material.AIR);
        if (spot == null) {
            wait(helper, 10);
            return;
        }
        if (!reach(helper, spot)) {
            return;
        }
        if (spot.getType() == Material.FARMLAND) {
            int slot = Bag.find(helper.bag, Bag::isSeed);
            if (slot >= 0) {
                Material seed = helper.bag.getItem(slot).getType();
                spot.getRelative(0, 1, 0).setType(cropOf(seed));
                Bag.use(helper.bag, slot);
            }
        } else {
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
        }
        helper.body.swingMainHand();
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
        if (helper.done >= 64 || Bag.full(helper.bag)) {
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
            for (ItemStack drop : part.getDrops()) {
                keep(helper, drop);
            }
            part.setType(Material.AIR);
            helper.done++;
        }
        replant(helper, kind, ground, log);
        helper.body.swingMainHand();
        helper.target = null;
        helper.rest = 3;
    }

    private void replant(Helper helper, Material log, Block ground, Block at) {
        Material soil = ground.getType();
        if (soil != Material.DIRT && soil != Material.GRASS_BLOCK && soil != Material.PODZOL) {
            return;
        }
        Material sapling = Material.matchMaterial(log.name().replace("_LOG", "_SAPLING"));
        if (sapling == null) {
            return;
        }
        // Uses one from the bag if there is one, and plants it anyway: the wood must not run out.
        Bag.take(helper.bag, sapling, 1);
        at.setType(sapling);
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
            end(helper, owner, "Mi serve un piccone: mettilo nel mio zaino (/bot zaino).");
            return;
        }
        if (Bag.full(helper.bag)) {
            end(helper, owner, "Lo zaino è pieno.");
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
        for (ItemStack drop : block.getDrops(tool)) {
            keep(helper, drop);
        }
        block.setType(Material.AIR);
        helper.done++;
        helper.body.swingMainHand();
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
            wait(helper, 20);
            return;
        }
        if (Bag.has(helper.bag, m -> m == Material.SHEARS)) {
            for (Animals animal : near) {
                if (animal instanceof Sheep sheep && sheep.isAdult() && !sheep.isSheared()) {
                    if (reach(helper, sheep.getLocation(), null)) {
                        Material wool = Material.matchMaterial(sheep.getColor().name() + "_WOOL");
                        sheep.setSheared(true);
                        keep(helper, new ItemStack(wool, 1 + ThreadLocalRandom.current().nextInt(3)));
                        helper.body.swingMainHand();
                        helper.rest = 2;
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
                animal.setLoveModeTicks(600);
                Bag.use(helper.bag, slot);
                helper.body.swingMainHand();
                helper.rest = 2;
            }
            return;
        }
        wait(helper, 20);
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
            wait(helper, 6);
            return false;
        }
        if (Bag.full(helper.bag)) {
            end(helper, owner, "Lo zaino è pieno.");
            return false;
        }
        if (reach(helper, item.getLocation(), null)) {
            keep(helper, item.getItemStack());
            item.remove();
        }
        return true;
    }

    // ---- pesca

    private void fish(Helper helper, Player owner) {
        if (!Bag.has(helper.bag, m -> m == Material.FISHING_ROD)) {
            end(helper, owner, "Mi serve una canna da pesca nello zaino.");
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
            helper.body.swingMainHand();
        } else if (--helper.fishing == 0) {
            keep(helper, new ItemStack(ThreadLocalRandom.current().nextInt(4) == 0 ? Material.SALMON : Material.COD));
            helper.body.swingMainHand();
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
        Block block = aim(helper, 10, 3, b -> furnaceNeeds(helper, b));
        if (block == null) {
            wait(helper, 20);
            return false;
        }
        if (!reach(helper, block)) {
            return true;
        }
        FurnaceInventory inside = ((Furnace) block.getState()).getInventory();
        ItemStack result = inside.getResult();
        if (result != null) {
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
        helper.body.swingMainHand();
        helper.target = null;
        helper.rest = 4;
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
                end(helper, owner, "Mi servono torce, oppure carbone e bastoni.");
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
        spot.setType(Material.TORCH);
        Bag.take(helper.bag, Material.TORCH, 1);
        helper.target = null;
        helper.rest = 2;
    }

    // ---- casse

    private static boolean isChest(Block block) {
        Material type = block.getType();
        return type == Material.CHEST || type == Material.BARREL || type == Material.TRAPPED_CHEST;
    }

    private Inventory chestFor(Helper helper, Player owner, int radius) {
        Block block = aim(helper, radius, 3, Work::isChest);
        if (block == null) {
            end(helper, owner, "Non vedo casse qui vicino.");
            return null;
        }
        if (!reach(helper, block) || !(block.getState() instanceof Container box)) {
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
        Inventory chest = chestFor(helper, owner, 16);
        if (chest != null) {
            unload(helper, chest);
            end(helper, owner, "Fatto con la cassa.");
        }
    }

    private void fetch(Helper helper, Player owner) {
        Inventory chest = chestFor(helper, owner, 16);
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
            case 3 -> busy = aim(helper, 10, 3, b -> furnaceNeeds(helper, b)) != null && cook(helper, owner);
            default -> {
                Block block = aim(helper, 16, 3, Work::isChest);
                if (block != null) {
                    busy = true;
                    if (reach(helper, block) && block.getState() instanceof Container box) {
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
