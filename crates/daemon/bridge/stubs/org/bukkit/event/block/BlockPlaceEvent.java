package org.bukkit.event.block; public class BlockPlaceEvent extends org.bukkit.event.Event {
  public BlockPlaceEvent(org.bukkit.block.Block placed, org.bukkit.block.BlockState replaced, org.bukkit.block.Block against,
      org.bukkit.inventory.ItemStack item, org.bukkit.entity.Player player, boolean canBuild, org.bukkit.inventory.EquipmentSlot hand) {}
  public boolean isCancelled() { return false; } public boolean canBuild() { return false; } }
