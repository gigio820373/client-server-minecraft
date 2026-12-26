package org.bukkit.event.player; public class PlayerInteractEvent extends PlayerEvent {
  public PlayerInteractEvent(org.bukkit.entity.Player who, org.bukkit.event.block.Action action, org.bukkit.inventory.ItemStack item,
      org.bukkit.block.Block block, org.bukkit.block.BlockFace face) {}
  public org.bukkit.event.Event.Result useInteractedBlock() { return null; } }
