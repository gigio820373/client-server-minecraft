package dev.cairn.bridge;

import java.util.ArrayDeque;
import java.util.Deque;
import java.util.List;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.Particle;
import org.bukkit.Tag;
import org.bukkit.World;
import org.bukkit.block.Block;
import org.bukkit.block.BlockFace;
import org.bukkit.block.TileState;
import org.bukkit.block.data.BlockData;
import org.bukkit.block.data.MultipleFacing;
import org.bukkit.block.data.type.Stairs;
import org.bukkit.entity.Player;
import org.bukkit.inventory.Inventory;
import org.bukkit.inventory.ItemStack;

/** Digging and building a shape, one block at a time, after the owner has seen it and agreed. */
final class Builder {
    /** A block put down by the last build. */
    record Placed(Location at, Material type) {}

    static final class Job {
        final World world;
        final List<Area.Spot> shape;
        final Deque<Area.Spot> left;
        /** Null to dig. */
        final Material material;
        final BlockFace facing;
        int skipped;

        Job(World world, List<Area.Spot> shape, Material material, BlockFace facing) {
            this.world = world;
            this.shape = shape;
            this.left = new ArrayDeque<>(shape);
            this.material = material;
            this.facing = facing;
        }
    }

    private final Work work;

    Builder(Work work) {
        this.work = work;
    }

    static Area.Spot spot(Location at) {
        return new Area.Spot(at.getBlockX(), at.getBlockY(), at.getBlockZ());
    }

    /** Full blocks, stairs, slabs, fences and walls: nothing two blocks big or with something inside. */
    static boolean usable(Material material) {
        String name = material.name();
        return material.isBlock() && material.isSolid() && !name.endsWith("_DOOR") && !name.endsWith("_BED")
                && !name.contains("SHULKER") && !name.contains("CHEST") && !name.contains("SPAWNER")
                && !name.contains("BANNER") && !name.contains("SIGN") && material != Material.BARREL
                && material != Material.FURNACE && material != Material.BEDROCK && material != Material.BARRIER
                && !name.contains("COMMAND") && !name.startsWith("END_PORTAL");
    }

    /** Outlines what is about to happen, only for the owner. */
    void preview(Helper helper, Player owner) {
        Job job = helper.job;
        if (job == null || !job.world.equals(owner.getWorld())) {
            return;
        }
        int every = Math.max(1, job.shape.size() / 64);
        for (int i = 0; i < job.shape.size(); i += every) {
            Area.Spot at = job.shape.get(i);
            owner.spawnParticle(Particle.END_ROD, new Location(job.world, at.x() + 0.5, at.y() + 0.5, at.z() + 0.5),
                    1, 0, 0, 0, 0);
        }
    }

    void step(Helper helper, Player owner) {
        if (helper.order == Order.DISFA) {
            undo(helper, owner);
            return;
        }
        Job job = helper.job;
        if (job == null || !helper.confirmed) {
            work.end(helper, owner, "Prima scegli cosa fare e scrivi /bot conferma");
            return;
        }
        if (!work.settings.building || !job.world.equals(helper.body.getWorld())) {
            drop(helper, owner, "Qui non posso continuare.");
            return;
        }
        // Spots already as wanted cost nothing: skip a few at once.
        for (int free = 0; free < 32; free++) {
            Area.Spot next = job.left.peek();
            if (next == null) {
                String skipped = job.skipped > 0 ? " Ne ho lasciati " + job.skipped + " che non potevo toccare." : "";
                drop(helper, owner, (job.material == null ? "Scavo finito." : "Finito.") + skipped);
                return;
            }
            if (!job.world.isChunkLoaded(next.x() >> 4, next.z() >> 4)) {
                drop(helper, owner, "Quella zona non è caricata: avvicinati e ripeti.");
                return;
            }
            Block block = job.world.getBlockAt(next.x(), next.y(), next.z());
            if (job.material == null ? dig(helper, owner, job, block) : put(helper, owner, job, block)) {
                return;
            }
            job.left.poll();
        }
    }

    private void drop(Helper helper, Player owner, String message) {
        helper.job = null;
        work.end(helper, owner, message);
    }

    /** True if this spot is still being worked on (or the job stopped). */
    private boolean dig(Helper helper, Player owner, Job job, Block block) {
        Material type = block.getType();
        if (type.isAir()) {
            return false;
        }
        for (BlockFace side : new BlockFace[] {BlockFace.NORTH, BlockFace.SOUTH, BlockFace.EAST, BlockFace.WEST,
                BlockFace.UP, BlockFace.DOWN}) {
            if (block.getRelative(side).getType() == Material.LAVA) {
                drop(helper, owner, "C'è lava: mi fermo qui.");
                return true;
            }
        }
        // Containers, liquids, unbreakable blocks and anything that looks built stay where they are.
        if (block.getState() instanceof TileState || block.isLiquid() || type.getHardness() < 0
                || Rules.built(type.name()) && type != Material.FARMLAND) {
            job.skipped++;
            return false;
        }
        if (Bag.full(helper.bag)) {
            unloadOrPause(helper, owner);
            return true;
        }
        int tool = -1;
        if (Tag.MINEABLE_PICKAXE.isTagged(type)) {
            tool = Bag.find(helper.bag, m -> m.name().endsWith("_PICKAXE"));
            if (tool < 0 || block.getDrops(helper.bag.getItem(tool)).isEmpty()) {
                pause(helper, owner, "Mi serve un piccone adatto nello zaino, poi /bot riprendi.");
                return true;
            }
        } else if (Tag.MINEABLE_SHOVEL.isTagged(type)) {
            tool = Bag.find(helper.bag, m -> m.name().endsWith("_SHOVEL"));
        } else if (Tag.MINEABLE_AXE.isTagged(type)) {
            tool = Bag.find(helper.bag, m -> m.name().endsWith("_AXE"));
        }
        if (!work.reach(helper, block)) {
            giveUpIfSkipped(helper, job, block);
            return true;
        }
        if (!Guard.breaking(owner, block)) {
            job.skipped++;
            work.say(helper, owner, "Lì non hai il permesso, quindi non tocco.");
            return false;
        }
        java.util.Collection<ItemStack> drops = tool >= 0 ? block.getDrops(helper.bag.getItem(tool)) : block.getDrops();
        block.setType(Material.AIR);
        if (tool >= 0) {
            Bag.wear(helper.bag, tool);
        }
        drops.forEach(item -> work.keep(helper, item));
        Work.act(helper);
        job.left.poll();
        return true;
    }

    private boolean put(Helper helper, Player owner, Job job, Block block) {
        if (block.getType() == job.material) {
            return false;
        }
        // Never over something that is there.
        if (!block.isReplaceable()) {
            job.skipped++;
            return false;
        }
        if (Bag.count(helper.bag, job.material) == 0 && !refill(helper, owner, job.material)) {
            return true;
        }
        if (!work.reach(helper, block)) {
            giveUpIfSkipped(helper, job, block);
            return true;
        }
        if (!Guard.placing(owner, block, job.material)) {
            job.skipped++;
            work.say(helper, owner, "Lì non hai il permesso, quindi non tocco.");
            return false;
        }
        Bag.take(helper.bag, job.material, 1);
        block.setType(job.material);
        orient(block, job.facing);
        helper.built.add(new Placed(block.getLocation(), job.material));
        Work.act(helper);
        job.left.poll();
        return true;
    }

    private static void orient(Block block, BlockFace facing) {
        BlockData data = block.getBlockData();
        if (data instanceof Stairs stairs) {
            stairs.setFacing(facing);
            block.setBlockData(stairs);
        } else if (data instanceof MultipleFacing sides) {
            // Fences and panes join what is around them, and the other way round.
            for (BlockFace side : new BlockFace[] {BlockFace.NORTH, BlockFace.SOUTH, BlockFace.EAST, BlockFace.WEST}) {
                Block next = block.getRelative(side);
                boolean same = next.getType() == block.getType();
                sides.setFace(side, same || next.getType().isOccluding());
                if (same && next.getBlockData() instanceof MultipleFacing other) {
                    other.setFace(side.getOppositeFace(), true);
                    next.setBlockData(other);
                }
            }
            block.setBlockData(sides);
        }
    }

    private void giveUpIfSkipped(Helper helper, Job job, Block block) {
        if (helper.skipped.remove(block)) {
            job.skipped++;
            job.left.poll();
        }
    }

    /** More of the material, but only from a chest it was given. */
    private boolean refill(Helper helper, Player owner, Material material) {
        Block block = Stations.assigned(helper, b -> Stations.isChest(b)
                && b.getState() instanceof org.bukkit.block.Container box
                && Bag.find(box.getInventory(), m -> m == material) >= 0);
        if (block == null || Bag.full(helper.bag)) {
            pause(helper, owner, "Mi serve " + material.name().toLowerCase(java.util.Locale.ROOT)
                    + " (nello zaino o in una cassa assegnata), poi /bot riprendi.");
            return false;
        }
        if (!work.reach(helper, block)) {
            return false;
        }
        if (!Guard.using(owner, block)) {
            pause(helper, owner, "Non hai il permesso di aprire quella cassa.");
            return false;
        }
        Inventory chest = ((org.bukkit.block.Container) block.getState()).getInventory();
        int slot = Bag.find(chest, m -> m == material);
        ItemStack stack = chest.getItem(slot);
        chest.setItem(slot, null);
        work.keep(helper, stack);
        return true;
    }

    private void unloadOrPause(Helper helper, Player owner) {
        Block block = Stations.assigned(helper, Stations::isChest);
        if (block != null && !work.reach(helper, block)) {
            return;
        }
        if (block != null && block.getState() instanceof org.bukkit.block.Container box && Guard.using(owner, block)) {
            Stations.unload(helper, box.getInventory());
        }
        if (Bag.full(helper.bag)) {
            pause(helper, owner, "Lo zaino è pieno: svuotalo (/bot dammi) e poi /bot riprendi.");
        }
    }

    private void pause(Helper helper, Player owner, String message) {
        helper.paused = true;
        helper.body.getPathfinder().stopPathfinding();
        work.say(helper, owner, message);
    }

    /** Takes down, last first, what the last build put up and is still there. */
    private void undo(Helper helper, Player owner) {
        if (helper.built.isEmpty()) {
            work.end(helper, owner, "Non c'è altro da disfare.");
            return;
        }
        if (Bag.full(helper.bag)) {
            unloadOrPause(helper, owner);
            return;
        }
        Placed last = helper.built.get(helper.built.size() - 1);
        Location at = last.at();
        if (!at.isWorldLoaded() || !at.getWorld().equals(helper.body.getWorld())
                || !at.getWorld().isChunkLoaded(at.getBlockX() >> 4, at.getBlockZ() >> 4)
                || at.getBlock().getType() != last.type()) {
            helper.built.remove(helper.built.size() - 1);
            return;
        }
        Block block = at.getBlock();
        if (!work.reach(helper, block)) {
            if (helper.skipped.remove(block)) {
                helper.built.remove(helper.built.size() - 1);
            }
            return;
        }
        helper.built.remove(helper.built.size() - 1);
        if (Guard.breaking(owner, block)) {
            block.setType(Material.AIR);
            work.keep(helper, new ItemStack(last.type()));
            Work.act(helper);
        }
    }
}
