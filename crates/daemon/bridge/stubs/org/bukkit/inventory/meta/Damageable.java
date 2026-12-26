package org.bukkit.inventory.meta; public interface Damageable extends ItemMeta {
  int getDamage(); void setDamage(int damage); boolean isUnbreakable(); int getEnchantLevel(org.bukkit.enchantments.Enchantment e); }
