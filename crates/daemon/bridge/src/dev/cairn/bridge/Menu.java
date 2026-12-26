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
    private static final String[] EXTRA = {"zaino", "dammi", "stato", "consiglio", "casa", "vieni", "off",
        "pausa", "riprendi", "annulla", "ordina", "assegna", "crea"};
    private static final Material[] ICONS = {Material.BUNDLE, Material.DROPPER, Material.PAPER, Material.BOOK,
        Material.OAK_DOOR, Material.ENDER_PEARL, Material.REDSTONE, Material.CLOCK, Material.LIME_DYE,
        Material.RED_DYE, Material.COMPARATOR, Material.NAME_TAG, Material.CRAFTING_TABLE};
    private static final String[] NOTES = {"Apri quello che porto", "Te li do (gli attrezzi restano)",
        "Cosa sto facendo e cosa ho", "Il prossimo passo per te", "Questo punto diventa casa", "Vieni da me",
        "Mandalo via (zaino salvato)", "Ferma il lavoro senza perderlo", "Continua il lavoro",
        "Cancella lavoro e coda", "Riordina lo zaino", "Guarda una cassa o fornace, poi premi qui",
        "Costruisci oggetti coi materiali"};

    /** What the crafting page offers: the command word and its picture. */
    private static final Object[][] RECIPES = {{"torcia 16", Material.TORCH}, {"assi 16", Material.OAK_PLANKS},
        {"bastoni 8", Material.STICK}, {"banco 1", Material.CRAFTING_TABLE}, {"cassa 1", Material.CHEST},
        {"fornace 1", Material.FURNACE}, {"piccone_legno 1", Material.WOODEN_PICKAXE},
        {"piccone_pietra 1", Material.STONE_PICKAXE}, {"piccone_ferro 1", Material.IRON_PICKAXE},
        {"spada_pietra 1", Material.STONE_SWORD}, {"ascia_pietra 1", Material.STONE_AXE}, {"pane 4", Material.BREAD},
        {"scudo 1", Material.SHIELD}};

    private Inventory inventory;
    private final List<String> commands = new java.util.ArrayList<>();

    static void open(Player player) {
        Menu menu = new Menu();
        menu.inventory = Bukkit.createInventory(menu, 36, "Il tuo aiutante");
        for (Order order : Order.values()) {
            if (order != Order.CREA) {
                menu.add(order.icon, order.title, order.answer, order.word());
            }
        }
        for (int i = 0; i < EXTRA.length; i++) {
            menu.add(ICONS[i], EXTRA[i], NOTES[i], EXTRA[i]);
        }
        player.openInventory(menu.inventory);
    }

    static void recipes(Player player) {
        Menu menu = new Menu();
        menu.inventory = Bukkit.createInventory(menu, 18, "Cosa costruisco?");
        for (Object[] recipe : RECIPES) {
            String words = (String) recipe[0];
            menu.add((Material) recipe[1], words.replace('_', ' '), "Servono i materiali nello zaino", "crea " + words);
        }
        menu.add(Material.ARROW, "indietro", "Torna al menu", "menu");
        player.openInventory(menu.inventory);
    }

    private void add(Material icon, String title, String note, String command) {
        inventory.setItem(commands.size(), button(icon, title, note));
        commands.add(command);
    }

    /** The command behind a slot, or null. */
    String command(int slot) {
        return slot >= 0 && slot < commands.size() ? commands.get(slot) : null;
    }

    static List<String> words() {
        List<String> words = new java.util.ArrayList<>(List.of("on", "menu", "nome", "aiuto", "coda", "dimentica"));
        for (Order order : Order.values()) {
            words.add(order.word());
        }
        for (String extra : EXTRA) {
            if (!words.contains(extra)) {
                words.add(extra);
            }
        }
        return words;
    }

    private static ItemStack button(Material icon, String title, String note) {
        ItemStack item = new ItemStack(icon);
        ItemMeta meta = item.getItemMeta();
        meta.setDisplayName(title.substring(0, 1).toUpperCase() + title.substring(1));
        meta.setLore(List.of(note));
        item.setItemMeta(meta);
        return item;
    }

    @Override
    public Inventory getInventory() {
        return inventory;
    }
}
