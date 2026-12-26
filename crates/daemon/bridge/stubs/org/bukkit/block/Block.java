package org.bukkit.block; public interface Block { org.bukkit.Material getType(); org.bukkit.block.data.BlockData getBlockData(); void setType(org.bukkit.Material m);
  void setBlockData(org.bukkit.block.data.BlockData d); Block getRelative(int x, int y, int z); org.bukkit.Location getLocation(); int getX(); int getY(); int getZ();
  java.util.Collection<org.bukkit.inventory.ItemStack> getDrops(); java.util.Collection<org.bukkit.inventory.ItemStack> getDrops(org.bukkit.inventory.ItemStack tool); byte getLightLevel(); byte getLightFromBlocks(); BlockState getState(); }
