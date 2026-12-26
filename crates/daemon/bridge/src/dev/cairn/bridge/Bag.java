package dev.cairn.bridge;

import java.util.function.Predicate;
import org.bukkit.Material;
import org.bukkit.inventory.Inventory;
import org.bukkit.inventory.ItemStack;

/** Small questions about what is in an inventory. */
final class Bag {
    private Bag() {}

    static int find(Inventory bag, Predicate<Material> wanted) {
        for (int slot = 0; slot < bag.getSize(); slot++) {
            ItemStack item = bag.getItem(slot);
            if (item != null && wanted.test(item.getType())) {
                return slot;
            }
        }
        return -1;
    }

    static boolean has(Inventory bag, Predicate<Material> wanted) {
        return find(bag, wanted) >= 0;
    }

    static int count(Inventory bag, Material type) {
        int total = 0;
        for (ItemStack item : bag.getContents()) {
            if (item != null && item.getType() == type) {
                total += item.getAmount();
            }
        }
        return total;
    }

    /** Removes one item from a slot. */
    static void use(Inventory bag, int slot) {
        ItemStack item = bag.getItem(slot);
        if (item == null) {
            return;
        }
        if (item.getAmount() <= 1) {
            bag.setItem(slot, null);
        } else {
            item.setAmount(item.getAmount() - 1);
            bag.setItem(slot, item);
        }
    }

    static boolean take(Inventory bag, Material type, int amount) {
        if (count(bag, type) < amount) {
            return false;
        }
        bag.removeItem(new ItemStack(type, amount));
        return true;
    }

    static boolean full(Inventory bag) {
        return bag.firstEmpty() < 0;
    }

    static boolean isTool(Material type) {
        String name = type.name();
        return name.endsWith("_AXE") || name.endsWith("_PICKAXE") || name.endsWith("_SWORD")
                || name.endsWith("_SHOVEL") || name.endsWith("_HOE")
                || type == Material.SHEARS || type == Material.FISHING_ROD;
    }

    static boolean isSeed(Material type) {
        return type == Material.WHEAT_SEEDS || type == Material.BEETROOT_SEEDS || type == Material.CARROT
                || type == Material.POTATO;
    }

    static boolean isMeal(Material type) {
        return type.isEdible() && type != Material.POTATO && type != Material.ROTTEN_FLESH
                && type != Material.SPIDER_EYE && type != Material.POISONOUS_POTATO && type != Material.PUFFERFISH
                && type != Material.CHICKEN && type != Material.CHORUS_FRUIT;
    }
}
