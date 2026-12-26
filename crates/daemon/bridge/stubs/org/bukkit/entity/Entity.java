package org.bukkit.entity; public interface Entity { org.bukkit.Location getLocation(); org.bukkit.World getWorld(); boolean teleport(org.bukkit.Location to); void remove(); boolean isValid();
  java.util.UUID getUniqueId(); void setCustomName(String name); void setCustomNameVisible(boolean v); void setPersistent(boolean p); void setInvulnerable(boolean v);
  boolean isInWater(); org.bukkit.block.BlockFace getFacing(); int getTicksLived(); EntityType getType(); java.util.List<Entity> getNearbyEntities(double x, double y, double z); }
