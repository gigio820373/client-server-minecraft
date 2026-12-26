package dev.cairn.bridge;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.ThreadLocalRandom;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.Tag;
import org.bukkit.block.Block;
import org.bukkit.block.BlockFace;
import org.bukkit.block.TileState;
import org.bukkit.block.data.Ageable;
import org.bukkit.block.data.type.Leaves;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemStack;

/** Farm, trees, ores, loose materials, fishing and torches. */
final class Gather {
    private static final BlockFace[] SIDES =
            {BlockFace.NORTH, BlockFace.SOUTH, BlockFace.EAST, BlockFace.WEST, BlockFace.UP, BlockFace.DOWN};

    private final Work work;

    Gather(Work work) {
        this.work = work;
    }

    // ---- orto

    private static boolean crop(Block block) {
        Material type = block.getType();
        return type == Material.WHEAT || type == Material.CARROTS || type == Material.POTATOES
                || type == Material.BEETROOTS;
    }

    private static boolean ripe(Block block) {
        if (!crop(block)) {
            return false;
        }
        Ageable data = (Ageable) block.getBlockData();
        return data.getAge() == data.getMaximumAge();
    }

    /** A pumpkin or melon grown from a stem, never one somebody placed. */
    private static boolean fruit(Block block) {
        Material type = block.getType();
        if (type != Material.PUMPKIN && type != Material.MELON) {
            return false;
        }
        Material stem = type == Material.PUMPKIN ? Material.ATTACHED_PUMPKIN_STEM : Material.ATTACHED_MELON_STEM;
        for (int i = 0; i < 4; i++) {
            Block side = block.getRelative(SIDES[i]);
            if (side.getType() == stem && side.getBlockData() instanceof org.bukkit.block.data.Directional facing
                    && side.getRelative(facing.getFacing()).equals(block)) {
                return true;
            }
        }
        return false;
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

    private static boolean inField(Helper helper, Block block) {
        if (helper.field1 == null || helper.field2 == null) {
            return false;
        }
        return block.getWorld().equals(helper.field1.getWorld())
                && Area.Box.of(Builder.spot(helper.field1), Builder.spot(helper.field2))
                        .contains(block.getX(), block.getY(), block.getZ());
    }

    private static boolean watered(Block block) {
        for (int x = -4; x <= 4; x++) {
            for (int z = -4; z <= 4; z++) {
                if (block.getRelative(x, 0, z).getType() == Material.WATER) {
                    return true;
                }
            }
        }
        return false;
    }

    /** Grass or dirt inside the field, next to water, that a hoe can turn into farmland. */
    private static boolean tillable(Helper helper, Block block) {
        Material type = block.getType();
        return (type == Material.DIRT || type == Material.GRASS_BLOCK) && inField(helper, block)
                && block.getRelative(BlockFace.UP).getType().isAir() && watered(block);
    }

    private static boolean farmWork(Helper helper, Block block) {
        boolean field = helper.field1 != null;
        if (field && !inField(helper, block) && !inField(helper, block.getRelative(BlockFace.DOWN))) {
            return false;
        }
        if (ripe(block) || fruit(block)) {
            return true;
        }
        if (block.getType() == Material.FARMLAND) {
            return block.getRelative(BlockFace.UP).getType().isAir() && Bag.has(helper.bag, Bag::isSeed);
        }
        if (crop(block)) {
            return Bag.has(helper.bag, m -> m == Material.BONE_MEAL);
        }
        return field && Bag.has(helper.bag, m -> m.name().endsWith("_HOE")) && tillable(helper, block);
    }

    boolean farmHasWork(Helper helper) {
        return !Bag.full(helper.bag) && work.aim(helper, 16, 3, b -> farmWork(helper, b)) != null;
    }

    void farm(Helper helper, Player owner) {
        if (Bag.full(helper.bag)) {
            // With a queue the next job may well be the one that empties the bag.
            work.end(helper, owner, "Lo zaino è pieno: /bot cassa o /bot dammi");
            return;
        }
        Block spot = work.aim(helper, 16, 3, b -> farmWork(helper, b));
        if (spot == null) {
            work.idle(helper, owner, 10);
            return;
        }
        if (!work.reach(helper, spot)) {
            return;
        }
        Material type = spot.getType();
        if (type == Material.FARMLAND) {
            int slot = Bag.find(helper.bag, Bag::isSeed);
            if (slot >= 0) {
                Material seed = helper.bag.getItem(slot).getType();
                Block above = spot.getRelative(BlockFace.UP);
                if (!Guard.placing(owner, above, cropOf(seed))) {
                    work.forbidden(helper, owner, spot);
                    return;
                }
                above.setType(cropOf(seed));
                Bag.use(helper.bag, slot);
            }
        } else if (type == Material.DIRT || type == Material.GRASS_BLOCK) {
            if (!Guard.placing(owner, spot, Material.FARMLAND)) {
                work.forbidden(helper, owner, spot);
                return;
            }
            spot.setType(Material.FARMLAND);
            Bag.wear(helper.bag, Bag.find(helper.bag, m -> m.name().endsWith("_HOE")));
        } else if (crop(spot) && !ripe(spot)) {
            if (!Guard.using(owner, spot)) {
                work.forbidden(helper, owner, spot);
                return;
            }
            Ageable data = (Ageable) spot.getBlockData();
            data.setAge(Math.min(data.getMaximumAge(), data.getAge() + 2 + ThreadLocalRandom.current().nextInt(3)));
            spot.setBlockData(data);
            Bag.take(helper.bag, Material.BONE_MEAL, 1);
        } else {
            if (!Guard.breaking(owner, spot)) {
                work.forbidden(helper, owner, spot);
                return;
            }
            boolean whole = fruit(spot);
            Material seed = seedOf(type);
            for (ItemStack drop : spot.getDrops()) {
                work.keep(helper, drop);
            }
            // One seed goes straight back into the ground.
            if (!whole && Bag.take(helper.bag, seed, 1)) {
                Ageable data = (Ageable) spot.getBlockData();
                data.setAge(0);
                spot.setBlockData(data);
            } else {
                spot.setType(Material.AIR);
            }
            Work.act(helper);
            helper.target = null;
            work.counted(helper, owner, 1);
            return;
        }
        Work.act(helper);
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

    boolean treeNearby(Helper helper) {
        return !Bag.full(helper.bag) && work.aim(helper, 24, 4, Gather::tree) != null;
    }

    void wood(Helper helper, Player owner) {
        if (helper.done >= Work.goal(helper, 64) || Bag.full(helper.bag)) {
            work.end(helper, owner, "Basta legna per ora: " + helper.done + " tronchi.");
            return;
        }
        Block log = work.aim(helper, 24, 4, Gather::tree);
        if (log == null) {
            work.end(helper, owner, helper.done > 0 ? "Ho tagliato " + helper.done + " tronchi." : "Non trovo alberi.");
            return;
        }
        if (!work.reach(helper, log)) {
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
                work.forbidden(helper, owner, part);
                return;
            }
            // Bare hands work too; an axe, if carried, gives its drops and wears out.
            int axe = Bag.find(helper.bag, m -> m.name().endsWith("_AXE"));
            for (ItemStack drop : axe >= 0 ? part.getDrops(helper.bag.getItem(axe)) : part.getDrops()) {
                work.keep(helper, drop);
            }
            part.setType(Material.AIR);
            if (axe >= 0) {
                Bag.wear(helper.bag, axe);
            }
            helper.done++;
        }
        replant(helper, owner, kind, ground, log);
        Work.act(helper);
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

    private static boolean exposed(Block block) {
        boolean seen = false;
        for (BlockFace side : SIDES) {
            Material next = block.getRelative(side).getType();
            // Never open a way for lava.
            if (next == Material.LAVA) {
                return false;
            }
            seen |= next.isAir();
        }
        // Only what a player could see: no looking through stone.
        return seen;
    }

    private static boolean ore(Block block) {
        return (block.getType().name().endsWith("_ORE") || block.getType() == Material.ANCIENT_DEBRIS)
                && exposed(block);
    }

    void mine(Helper helper, Player owner) {
        int pick = Bag.find(helper.bag, m -> m.name().endsWith("_PICKAXE"));
        if (pick < 0) {
            work.fail(helper, owner, "Mi serve un piccone: mettilo nel mio zaino (/bot zaino).");
            return;
        }
        if (Bag.full(helper.bag)) {
            work.end(helper, owner, "Lo zaino è pieno.");
            return;
        }
        ItemStack tool = helper.bag.getItem(pick);
        Block block = work.aim(helper, 16, 6, Gather::ore);
        if (block == null) {
            work.end(helper, owner, helper.done > 0 ? "Presi " + helper.done + " minerali." : "Non vedo minerali qui.");
            return;
        }
        if (!work.reach(helper, block)) {
            return;
        }
        if (block.getDrops(tool).isEmpty()) {
            helper.skipped.add(block);
            helper.target = null;
            work.say(helper, owner, "Per certi minerali mi serve un piccone migliore.");
            return;
        }
        if (!Guard.breaking(owner, block)) {
            work.forbidden(helper, owner, block);
            return;
        }
        take(helper, block, pick);
        helper.rest = 2;
        helper.done++;
        if (helper.done >= Work.goal(helper, Integer.MAX_VALUE)) {
            work.end(helper, owner, "Presi " + helper.done + " minerali.");
        }
    }

    private void take(Helper helper, Block block, int tool) {
        java.util.Collection<ItemStack> drops =
                tool >= 0 ? block.getDrops(helper.bag.getItem(tool)) : block.getDrops();
        block.setType(Material.AIR);
        if (tool >= 0) {
            Bag.wear(helper.bag, tool);
        }
        drops.forEach(drop -> work.keep(helper, drop));
        Work.act(helper);
        helper.target = null;
    }

    // ---- pietra, sabbia, ghiaia, argilla, canne, foglie

    /** Far from anything that looks built, and not the ground someone stands on. */
    private static boolean wild(Helper helper, Player owner, Block block) {
        if (!exposed(block) || block.equals(owner.getLocation().getBlock().getRelative(BlockFace.DOWN))
                || block.equals(helper.body.getLocation().getBlock().getRelative(BlockFace.DOWN))) {
            return false;
        }
        for (int x = -2; x <= 2; x++) {
            for (int y = -1; y <= 2; y++) {
                for (int z = -2; z <= 2; z++) {
                    if (Rules.built(block.getRelative(x, y, z).getType().name())) {
                        return false;
                    }
                }
            }
        }
        return true;
    }

    private static boolean wanted(Order order, Helper helper, Player owner, Block block) {
        Material type = block.getType();
        return switch (order) {
            case PIETRA -> (type == Material.STONE || type == Material.DEEPSLATE) && wild(helper, owner, block);
            case SABBIA -> (type == Material.SAND || type == Material.RED_SAND) && wild(helper, owner, block);
            case GHIAIA -> type == Material.GRAVEL && wild(helper, owner, block);
            case ARGILLA -> type == Material.CLAY && wild(helper, owner, block);
            // The second block of the plant and above, so that it grows back.
            case CANNE -> (type == Material.SUGAR_CANE || type == Material.BAMBOO || type == Material.CACTUS)
                    && block.getRelative(BlockFace.DOWN).getType() == type
                    && block.getRelative(0, -2, 0).getType() != type;
            case FOGLIE -> Tag.LEAVES.isTagged(type) && !((Leaves) block.getBlockData()).isPersistent();
            default -> false;
        };
    }

    void blocks(Helper helper, Player owner) {
        Order order = helper.order;
        if (helper.done >= Work.goal(helper, 64) || Bag.full(helper.bag)) {
            work.end(helper, owner, "Presi " + helper.done + ".");
            return;
        }
        int tool = -1;
        if (order == Order.PIETRA) {
            tool = Bag.find(helper.bag, m -> m.name().endsWith("_PICKAXE"));
            if (tool < 0) {
                work.fail(helper, owner, "Mi serve un piccone nello zaino.");
                return;
            }
        } else if (order == Order.SABBIA || order == Order.GHIAIA || order == Order.ARGILLA) {
            tool = Bag.find(helper.bag, m -> m.name().endsWith("_SHOVEL"));
        } else if (order == Order.FOGLIE) {
            tool = Bag.find(helper.bag, m -> m == Material.SHEARS);
        }
        // The block state is costly to read: only for blocks already wanted.
        Block block = work.aim(helper, 16, 6, b -> wanted(order, helper, owner, b)
                && !(b.getState() instanceof TileState));
        if (block == null) {
            work.end(helper, owner, helper.done > 0 ? "Presi " + helper.done + "." : "Qui non ne vedo.");
            return;
        }
        if (!work.reach(helper, block)) {
            return;
        }
        // Cane and cactus: what stands above comes down too, from the top.
        while (order == Order.CANNE && block.getRelative(BlockFace.UP).getType() == block.getType()) {
            block = block.getRelative(BlockFace.UP);
        }
        if (!Guard.breaking(owner, block)) {
            work.forbidden(helper, owner, block);
            return;
        }
        take(helper, block, tool);
        helper.done++;
        helper.rest = 1;
    }

    // ---- pesca

    void fish(Helper helper, Player owner) {
        if (!Bag.has(helper.bag, m -> m == Material.FISHING_ROD)) {
            work.fail(helper, owner, "Mi serve una canna da pesca nello zaino.");
            return;
        }
        if (Bag.full(helper.bag)) {
            work.end(helper, owner, "Zaino pieno di pesce!");
            return;
        }
        Block water = work.aim(helper, 10, 3,
                b -> b.getType() == Material.WATER && b.getRelative(0, 1, 0).getType() == Material.AIR);
        if (water == null) {
            work.end(helper, owner, "Non c'è acqua qui vicino.");
            return;
        }
        Location spot = water.getLocation().add(0.5, 0, 0.5);
        if (helper.body.getLocation().distanceSquared(spot) > 16) {
            work.reach(helper, spot, water);
            return;
        }
        helper.body.getPathfinder().stopPathfinding();
        if (helper.fishing <= 0) {
            helper.fishing = 30 + ThreadLocalRandom.current().nextInt(30);
            Work.act(helper);
        } else if (--helper.fishing == 0) {
            work.keep(helper,
                    new ItemStack(ThreadLocalRandom.current().nextInt(4) == 0 ? Material.SALMON : Material.COD));
            Bag.wear(helper.bag, Bag.find(helper.bag, m -> m == Material.FISHING_ROD));
            Work.act(helper);
            if (++helper.done >= Work.goal(helper, helper.queued ? 16 : Integer.MAX_VALUE)) {
                work.end(helper, owner, "Pescati " + helper.done + ".");
            }
        }
    }

    // ---- torce

    private static boolean dark(Block block) {
        return block.getType() == Material.AIR && block.getLightFromBlocks() < 2 && block.getLightLevel() < 8
                && block.getRelative(0, -1, 0).getType().isOccluding()
                && block.getRelative(0, -1, 0).getType() != Material.FARMLAND;
    }

    void torches(Helper helper, Player owner) {
        if (!Bag.has(helper.bag, m -> m == Material.TORCH)) {
            // Four torches from a coal and a stick, as at a crafting table.
            Material coal = Bag.count(helper.bag, Material.COAL) > 0 ? Material.COAL : Material.CHARCOAL;
            if (Bag.count(helper.bag, coal) > 0 && Bag.take(helper.bag, Material.STICK, 1)) {
                Bag.take(helper.bag, coal, 1);
                work.keep(helper, new ItemStack(Material.TORCH, 4));
            } else {
                work.fail(helper, owner, "Mi servono torce, oppure carbone e bastoni.");
                return;
            }
        }
        Block spot = work.aim(helper, 12, 3, Gather::dark);
        if (spot == null) {
            work.end(helper, owner, "Ora è tutto illuminato.");
            return;
        }
        if (!work.reach(helper, spot)) {
            return;
        }
        if (!Guard.placing(owner, spot, Material.TORCH)) {
            work.forbidden(helper, owner, spot);
            return;
        }
        spot.setType(Material.TORCH);
        Bag.take(helper.bag, Material.TORCH, 1);
        if (++helper.done >= Work.goal(helper, Integer.MAX_VALUE)) {
            work.end(helper, owner, "Messe " + helper.done + " torce.");
            return;
        }
        helper.target = null;
        helper.rest = 2;
    }
}
