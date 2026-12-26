package org.bukkit.event.block; public class BlockBreakEvent extends org.bukkit.event.Event {
  public BlockBreakEvent(org.bukkit.block.Block block, org.bukkit.entity.Player player) {}
  public boolean isCancelled() { return false; } public boolean isDropItems() { return false; } }
