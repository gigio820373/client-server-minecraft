package dev.cairn.bridge;

import java.util.List;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.entity.Player;
import org.bukkit.inventory.Inventory;
import org.bukkit.inventory.InventoryHolder;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.ItemMeta;

/** The orders as buttons, for those who would rather not type (phones too). */
final class Menu implements InventoryHolder {
    private static final String[] EXTRA = {"zaino", "dammi", "stato", "consiglio", "casa", "vieni", "off"};
    private static final Material[] ICONS = {Material.BUNDLE, Material.DROPPER, Material.PAPER, Material.BOOK,
        Material.OAK_DOOR, Material.ENDER_PEARL, Material.REDSTONE};

    private Inventory inventory;

    static void open(Player player) {
        Menu menu = new Menu();
        menu.inventory = Bukkit.createInventory(menu, 27, "Il tuo aiutante");
        Order[] orders = Order.values();
        for (int i = 0; i < orders.length; i++) {
            menu.inventory.setItem(i, button(orders[i].icon, orders[i].title));
        }
        for (int i = 0; i < EXTRA.length; i++) {
            menu.inventory.setItem(orders.length + i, button(ICONS[i], EXTRA[i]));
        }
        player.openInventory(menu.inventory);
    }

    /** The command behind a slot, or null. */
    static String order(int slot) {
        Order[] orders = Order.values();
        if (slot >= 0 && slot < orders.length) {
            return orders[slot].word();
        }
        int extra = slot - orders.length;
        return extra >= 0 && extra < EXTRA.length ? EXTRA[extra] : null;
    }

    static List<String> words() {
        List<String> words = new java.util.ArrayList<>(List.of("on", "menu", "nome", "aiuto"));
        for (int slot = 0; slot < 27; slot++) {
            String word = order(slot);
            if (word != null) {
                words.add(word);
            }
        }
        return words;
    }

    private static ItemStack button(Material icon, String title) {
        ItemStack item = new ItemStack(icon);
        ItemMeta meta = item.getItemMeta();
        meta.setDisplayName(title.substring(0, 1).toUpperCase() + title.substring(1));
        item.setItemMeta(meta);
        return item;
    }

    @Override
    public Inventory getInventory() {
        return inventory;
    }
}
