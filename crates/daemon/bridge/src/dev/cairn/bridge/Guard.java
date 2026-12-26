package dev.cairn.bridge;

import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.block.Block;
import org.bukkit.block.BlockFace;
import org.bukkit.entity.Entity;
import org.bukkit.entity.Player;
import org.bukkit.event.Event;
import org.bukkit.event.block.Action;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.player.PlayerInteractEntityEvent;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.inventory.EquipmentSlot;
import org.bukkit.inventory.ItemStack;

/**
 * The helper may only do what its owner could. Protection plugins are asked with the same events
 * the owner would cause; a plugin that protects in some other way is not covered.
 */
final class Guard {
    private Guard() {}

    private static boolean mayTouch(Player owner, Location spot) {
        GameMode mode = owner.getGameMode();
        if (mode == GameMode.ADVENTURE || mode == GameMode.SPECTATOR
                || !spot.getWorld().getWorldBorder().isInside(spot)) {
            return false;
        }
        // Spawn protection sends no event, so it is checked by hand. It covers only the main world.
        int radius = Bukkit.getSpawnRadius();
        if (radius <= 0 || owner.isOp() || Bukkit.getOperators().isEmpty()
                || !spot.getWorld().equals(Bukkit.getWorlds().get(0))) {
            return true;
        }
        Location spawn = spot.getWorld().getSpawnLocation();
        return Math.max(Math.abs(spot.getBlockX() - spawn.getBlockX()),
                Math.abs(spot.getBlockZ() - spawn.getBlockZ())) > radius;
    }

    static boolean breaking(Player owner, Block block) {
        if (!mayTouch(owner, block.getLocation())) {
            return false;
        }
        BlockBreakEvent event = new BlockBreakEvent(block, owner);
        Bukkit.getPluginManager().callEvent(event);
        // A plugin that replaces the drops is left to deal with the block itself.
        return !event.isCancelled() && event.isDropItems();
    }

    static boolean placing(Player owner, Block block, Material what) {
        if (!mayTouch(owner, block.getLocation())) {
            return false;
        }
        BlockPlaceEvent event = new BlockPlaceEvent(block, block.getState(), block.getRelative(0, -1, 0),
                new ItemStack(what), owner, true, EquipmentSlot.HAND);
        Bukkit.getPluginManager().callEvent(event);
        return !event.isCancelled() && event.canBuild();
    }

    /** Chests, furnaces and crafting tables. */
    static boolean using(Player owner, Block block) {
        if (!mayTouch(owner, block.getLocation())) {
            return false;
        }
        PlayerInteractEvent event = new PlayerInteractEvent(owner, Action.RIGHT_CLICK_BLOCK, null, block,
                BlockFace.UP);
        Bukkit.getPluginManager().callEvent(event);
        return event.useInteractedBlock() != Event.Result.DENY;
    }

    static boolean touching(Player owner, Entity entity) {
        if (!mayTouch(owner, entity.getLocation())) {
            return false;
        }
        PlayerInteractEntityEvent event = new PlayerInteractEntityEvent(owner, entity);
        Bukkit.getPluginManager().callEvent(event);
        return !event.isCancelled();
    }
}
