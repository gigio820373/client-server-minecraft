package org.bukkit; public interface World { void setViewDistance(int d); void setSimulationDistance(int d);
  <T extends org.bukkit.entity.Entity> T spawn(Location at, Class<T> type); org.bukkit.block.Block getBlockAt(int x, int y, int z);
  WorldBorder getWorldBorder(); Location getSpawnLocation(); boolean isChunkLoaded(int x, int z); org.bukkit.entity.Item dropItemNaturally(Location at, org.bukkit.inventory.ItemStack item); }
