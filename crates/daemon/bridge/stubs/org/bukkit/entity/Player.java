package org.bukkit.entity; public interface Player extends HumanEntity, org.bukkit.command.CommandSender { java.util.UUID getUniqueId(); void kickPlayer(String message); String getName();
  int getFoodLevel(); int getLevel(); void closeInventory(); org.bukkit.inventory.InventoryView openInventory(org.bukkit.inventory.Inventory i); org.bukkit.inventory.PlayerInventory getInventory(); }
