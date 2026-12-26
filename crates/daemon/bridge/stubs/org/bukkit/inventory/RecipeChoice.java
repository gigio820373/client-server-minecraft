package org.bukkit.inventory; public interface RecipeChoice extends java.util.function.Predicate<ItemStack> {
  class MaterialChoice implements RecipeChoice { public java.util.List<org.bukkit.Material> getChoices() { return null; }
    public boolean test(ItemStack item) { return false; } } boolean test(ItemStack item); }
