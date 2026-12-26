package dev.cairn.bridge;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.inventory.Inventory;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.Recipe;
import org.bukkit.inventory.RecipeChoice;
import org.bukkit.inventory.ShapedRecipe;
import org.bukkit.inventory.ShapelessRecipe;
import org.bukkit.inventory.StonecuttingRecipe;

/** Crafting with the server's own recipes, paid with what is really in the bag. */
final class Crafter {
    private static final Map<String, String> ITALIAN = Map.ofEntries(
            Map.entry("torcia", "torch"), Map.entry("torce", "torch"), Map.entry("bastone", "stick"),
            Map.entry("bastoni", "stick"), Map.entry("assi", "oak_planks"), Map.entry("banco", "crafting_table"),
            Map.entry("pane", "bread"), Map.entry("cassa", "chest"), Map.entry("fornace", "furnace"),
            Map.entry("scudo", "shield"), Map.entry("piccone_legno", "wooden_pickaxe"),
            Map.entry("piccone_pietra", "stone_pickaxe"), Map.entry("piccone_ferro", "iron_pickaxe"),
            Map.entry("spada_pietra", "stone_sword"), Map.entry("spada_ferro", "iron_sword"),
            Map.entry("ascia_pietra", "stone_axe"), Map.entry("secchio", "bucket"));

    private Crafter() {}

    static Material named(String word) {
        String name = ITALIAN.getOrDefault(word.toLowerCase(Locale.ROOT), word.toLowerCase(Locale.ROOT));
        Material material = Material.matchMaterial(name);
        return material == null || material.isAir() ? null : material;
    }

    /** One recipe the bag can pay for: its ingredients and what comes out. */
    record Way(List<RecipeChoice> needs, ItemStack result, Material station) {}

    private static List<Way> ways(Material wanted) {
        List<Way> ways = new ArrayList<>();
        for (Recipe recipe : Bukkit.getRecipesFor(new ItemStack(wanted))) {
            List<RecipeChoice> needs = new ArrayList<>();
            Material station;
            if (recipe instanceof ShapedRecipe shaped) {
                String[] shape = shaped.getShape();
                for (String row : shape) {
                    for (char key : row.toCharArray()) {
                        RecipeChoice choice = shaped.getChoiceMap().get(key);
                        if (choice != null) {
                            needs.add(choice);
                        }
                    }
                }
                station = shape.length > 2 || shape[0].length() > 2 ? Material.CRAFTING_TABLE : null;
            } else if (recipe instanceof ShapelessRecipe shapeless) {
                needs.addAll(shapeless.getChoiceList());
                station = needs.size() > 4 ? Material.CRAFTING_TABLE : null;
            } else if (recipe instanceof StonecuttingRecipe cutting) {
                needs.add(cutting.getInputChoice());
                station = Material.STONECUTTER;
            } else {
                continue;
            }
            ways.add(new Way(needs, recipe.getResult(), station));
        }
        // The crafting table first: the stonecutter only if nothing else works.
        ways.sort(java.util.Comparator.comparing(way -> way.station() == Material.STONECUTTER));
        return ways;
    }

    private static int[] pay(Inventory bag, Way way) {
        boolean[][] fits = new boolean[way.needs().size()][bag.getSize()];
        int[] amounts = new int[bag.getSize()];
        for (int slot = 0; slot < bag.getSize(); slot++) {
            ItemStack item = bag.getItem(slot);
            // Enchanted, named or worn items are never used up as ingredients.
            if (item == null || item.hasItemMeta()) {
                continue;
            }
            amounts[slot] = item.getAmount();
            for (int i = 0; i < way.needs().size(); i++) {
                fits[i][slot] = way.needs().get(i).test(item);
            }
        }
        return Craft.pay(fits, amounts);
    }

    /** The recipe that can be made right now, or null. */
    static Way possible(Inventory bag, Material wanted) {
        return ways(wanted).stream().filter(way -> pay(bag, way) != null).findFirst().orElse(null);
    }

    /** Makes it once. False, with the bag untouched, if it cannot be paid or there is no room. */
    static boolean make(Inventory bag, Way way) {
        int[] used = pay(bag, way);
        if (used == null) {
            return false;
        }
        Inventory trial = Bukkit.createInventory(null, bag.getSize());
        List<ItemStack> back = new ArrayList<>();
        for (int slot = 0; slot < bag.getSize(); slot++) {
            ItemStack item = bag.getItem(slot);
            if (item == null) {
                continue;
            }
            ItemStack left = item.clone();
            if (used[slot] > 0) {
                // Milk for a cake: the bucket stays.
                Material empty = item.getType().getCraftingRemainingItem();
                if (empty != null) {
                    back.add(new ItemStack(empty, used[slot]));
                }
                if (used[slot] >= left.getAmount()) {
                    continue;
                }
                left.setAmount(left.getAmount() - used[slot]);
            }
            trial.setItem(slot, left);
        }
        back.add(way.result().clone());
        if (!trial.addItem(back.toArray(new ItemStack[0])).isEmpty()) {
            return false;
        }
        bag.setContents(trial.getContents());
        return true;
    }

    /** What to say when it cannot be made. */
    static String missing(Material wanted) {
        List<Way> ways = ways(wanted);
        if (ways.isEmpty()) {
            return "Non so costruire " + wanted.name().toLowerCase(Locale.ROOT) + " a un banco da lavoro.";
        }
        Map<String, Integer> needed = new java.util.LinkedHashMap<>();
        for (RecipeChoice choice : ways.get(0).needs()) {
            String name = choice instanceof RecipeChoice.MaterialChoice materials
                    ? materials.getChoices().get(0).name().toLowerCase(Locale.ROOT)
                    : "un oggetto speciale";
            needed.merge(name, 1, Integer::sum);
        }
        StringBuilder text = new StringBuilder("Per farlo mi serve, nello zaino:");
        needed.forEach((name, count) -> text.append(' ').append(count).append(' ').append(name));
        return text.toString();
    }
}
