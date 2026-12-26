package dev.cairn.bridge;

import java.util.concurrent.ThreadLocalRandom;
import java.util.function.Predicate;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.enchantments.Enchantment;
import org.bukkit.inventory.Inventory;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.Damageable;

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
            // Enchanted, named or otherwise special stacks are never used up as material.
            if (item != null && item.getType() == type && !item.hasItemMeta()) {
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
        for (int slot = 0; slot < bag.getSize() && amount > 0; slot++) {
            ItemStack item = bag.getItem(slot);
            if (item != null && item.getType() == type && !item.hasItemMeta()) {
                int here = Math.min(amount, item.getAmount());
                amount -= here;
                if (here == item.getAmount()) {
                    bag.setItem(slot, null);
                } else {
                    item.setAmount(item.getAmount() - here);
                    bag.setItem(slot, item);
                }
            }
        }
        return true;
    }

    /** One use of a tool, as for a player: Unbreaking counts, and at the end it breaks. */
    static void wear(Inventory bag, int slot) {
        ItemStack item = slot < 0 ? null : bag.getItem(slot);
        if (item == null || item.getType().getMaxDurability() <= 0
                || !(item.getItemMeta() instanceof Damageable meta) || meta.isUnbreakable()) {
            return;
        }
        Enchantment unbreaking = Enchantment.getByKey(NamespacedKey.minecraft("unbreaking"));
        int level = unbreaking == null ? 0 : meta.getEnchantLevel(unbreaking);
        if (level > 0 && ThreadLocalRandom.current().nextInt(level + 1) != 0) {
            return;
        }
        if (meta.getDamage() + 1 >= item.getType().getMaxDurability()) {
            bag.setItem(slot, null);
            return;
        }
        meta.setDamage(meta.getDamage() + 1);
        item.setItemMeta(meta);
        bag.setItem(slot, item);
    }

    /** Joins the stacks that are alike and lines them up by kind; nothing is added or lost. */
    static void sort(Inventory bag) {
        java.util.List<ItemStack> items = new java.util.ArrayList<>();
        for (ItemStack item : bag.getContents()) {
            if (item != null) {
                items.add(item);
            }
        }
        items.sort(java.util.Comparator.comparing(item -> item.getType().name()));
        bag.clear();
        items.forEach(bag::addItem);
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
