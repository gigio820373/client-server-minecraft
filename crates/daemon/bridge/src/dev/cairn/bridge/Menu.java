package dev.cairn.bridge;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.entity.Player;
import org.bukkit.inventory.Inventory;
import org.bukkit.inventory.InventoryHolder;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.ItemMeta;

/** Buttons to tap, a page per kind of work: handy from a phone too. */
final class Menu implements InventoryHolder {
    private Inventory inventory;
    private final List<String> commands = new ArrayList<>();

    static void open(Player player, String page, Helper helper) {
        Menu menu = new Menu();
        menu.inventory = Bukkit.createInventory(menu, 27, "Aiutante: " + (page.isEmpty() ? "menu" : page));
        switch (page) {
            case "movimento" -> menu.orders(Order.SEGUI, Order.FERMO, Order.GUARDIA, Order.TORNA)
                    .add(Material.ENDER_PEARL, "vieni", "Vieni subito da me", "vieni")
                    .add(Material.OAK_DOOR, "casa", "Questo punto diventa casa", "casa");
            case "raccolta" -> menu.orders(Order.LEGNA, Order.RACCOGLI, Order.PESCA, Order.TORCE, Order.PIETRA,
                    Order.SABBIA, Order.GHIAIA, Order.ARGILLA, Order.CANNE, Order.FOGLIE, Order.RECUPERA);
            case "agricoltura" -> menu.orders(Order.ORTO)
                    .add(Material.STICK, "punto1", "Primo angolo: il blocco che guardi", "punto1")
                    .add(Material.BLAZE_ROD, "punto2", "Secondo angolo", "punto2")
                    .add(Material.IRON_HOE, "campo", "La zona fra i due punti diventa il campo", "campo");
            case "allevamento" -> menu.orders(Order.ANIMALI);
            case "crafting" -> menu.orders(Order.CUCINA)
                    .add(Material.TORCH, "torce 16", "Coi materiali nello zaino", "crea torcia 16")
                    .add(Material.OAK_PLANKS, "assi 16", "Coi materiali nello zaino", "crea assi 16")
                    .add(Material.STICK, "bastoni 8", "Coi materiali nello zaino", "crea bastoni 8")
                    .add(Material.CRAFTING_TABLE, "banco", "Coi materiali nello zaino", "crea banco 1")
                    .add(Material.CHEST, "cassa", "Coi materiali nello zaino", "crea cassa 1")
                    .add(Material.FURNACE, "fornace", "Coi materiali nello zaino", "crea fornace 1")
                    .add(Material.WOODEN_PICKAXE, "piccone di legno", "Serve un banco", "crea piccone_legno 1")
                    .add(Material.STONE_PICKAXE, "piccone di pietra", "Serve un banco", "crea piccone_pietra 1")
                    .add(Material.IRON_PICKAXE, "piccone di ferro", "Serve un banco", "crea piccone_ferro 1")
                    .add(Material.STONE_SWORD, "spada di pietra", "Serve un banco", "crea spada_pietra 1")
                    .add(Material.BREAD, "pane 4", "Serve un banco", "crea pane 4")
                    .add(Material.SHIELD, "scudo", "Serve un banco", "crea scudo 1");
            case "magazzino" -> menu.orders(Order.CASSA, Order.PRENDI)
                    .add(Material.BUNDLE, "zaino", "Apri quello che porto", "zaino")
                    .add(Material.DROPPER, "dammi", "Te li do (gli attrezzi restano)", "dammi")
                    .add(Material.COMPARATOR, "ordina", "Riordina lo zaino", "ordina")
                    .add(Material.NAME_TAG, "assegna", "La cassa o fornace che guardi", "assegna")
                    .add(Material.BARRIER, "dimentica", "Toglie le casse assegnate", "dimentica");
            case "costruzione" -> menu
                    .add(Material.STICK, "punto1", "Primo angolo: il blocco che guardi", "punto1")
                    .add(Material.BLAZE_ROD, "punto2", "Secondo angolo", "punto2")
                    .add(Material.BRICKS, "costruisci", "Riempie la zona col blocco che hai in mano", "costruisci")
                    .add(Material.TNT, "disfa", "Toglie l'ultima costruzione", "disfa")
                    .add(Material.LIME_DYE, "conferma", "Parte quello in anteprima", "conferma")
                    .add(Material.RED_DYE, "annulla", "Non fare niente", "annulla");
            case "miniera" -> menu.orders(Order.MINIERA, Order.PIETRA)
                    .add(Material.STICK, "punto1", "Primo angolo: il blocco che guardi", "punto1")
                    .add(Material.BLAZE_ROD, "punto2", "Secondo angolo", "punto2")
                    .add(Material.IRON_SHOVEL, "scava", "Svuota la zona fra i due punti", "scava")
                    .add(Material.RAIL, "galleria 10", "Davanti a te, 1x2", "galleria 10")
                    .add(Material.LIME_DYE, "conferma", "Parte quello in anteprima", "conferma")
                    .add(Material.RED_DYE, "annulla", "Non fare niente", "annulla");
            case "difesa" -> menu.orders(Order.GUARDIA)
                    .add(Material.SHIELD, "difesa: " + (helper.defending ? "accesa" : "spenta"),
                            "Tocca per cambiare", "difesa " + (helper.defending ? "off" : "on"));
            case "attività" -> {
                for (String activity : Helper.ACTIVITIES) {
                    boolean on = helper.activities.contains(activity);
                    menu.add(on ? Material.LIME_DYE : Material.RED_DYE, activity + ": " + (on ? "accesa" : "spenta"),
                            "Vale per \"tutto\"", (on ? "disattiva " : "attiva ") + activity);
                }
                menu.orders(Order.TUTTO);
            }
            case "impostazioni" -> menu
                    .add(Material.NAME_TAG, "nome", "Scrivi /bot nome seguito dal nome", "aiuto")
                    .add(Material.BOOK, "consiglio", "Il prossimo passo per te", "consiglio")
                    .add(Material.PAPER, "aiuto", "Tutti i comandi", "aiuto")
                    .add(Material.REDSTONE, "off", "Mandalo via (zaino salvato)", "off");
            default -> {
                menu.page(Material.LEAD, "movimento").page(Material.HOPPER, "raccolta")
                        .page(Material.WHEAT, "agricoltura").page(Material.SHEARS, "allevamento")
                        .page(Material.CRAFTING_TABLE, "crafting").page(Material.CHEST, "magazzino")
                        .page(Material.BRICKS, "costruzione").page(Material.IRON_PICKAXE, "miniera")
                        .page(Material.IRON_SWORD, "difesa").page(Material.NETHER_STAR, "attività")
                        .page(Material.COMPARATOR, "impostazioni")
                        .add(Material.PAPER, "stato", "Cosa sto facendo e cosa ho", "stato")
                        .add(Material.BUNDLE, "zaino", "Apri quello che porto", "zaino")
                        .add(Material.CLOCK, "pausa", "Ferma il lavoro senza perderlo", "pausa")
                        .add(Material.LIME_DYE, "riprendi", "Continua il lavoro", "riprendi")
                        .add(Material.RED_DYE, "annulla", "Cancella lavoro e coda", "annulla");
            }
        }
        if (!page.isEmpty()) {
            menu.add(Material.ARROW, "indietro", "Torna al menu", "menu");
        }
        player.openInventory(menu.inventory);
    }

    private Menu orders(Order... orders) {
        for (Order order : orders) {
            add(order.icon, order.title, order.answer, order.word());
        }
        return this;
    }

    private Menu page(Material icon, String page) {
        return add(icon, page, "Apri", "pagina " + page);
    }

    private Menu add(Material icon, String title, String note, String command) {
        ItemStack item = new ItemStack(icon);
        ItemMeta meta = item.getItemMeta();
        meta.setDisplayName(title.substring(0, 1).toUpperCase(Locale.ROOT) + title.substring(1));
        meta.setLore(List.of(note));
        item.setItemMeta(meta);
        inventory.setItem(commands.size(), item);
        commands.add(command);
        return this;
    }

    /** The command behind a slot, or null. */
    String command(int slot) {
        return slot >= 0 && slot < commands.size() ? commands.get(slot) : null;
    }

    static List<String> words() {
        List<String> words = new ArrayList<>(List.of("on", "off", "menu", "nome", "aiuto", "coda", "stato", "zaino",
                "dammi", "consiglio", "casa", "vieni", "pausa", "riprendi", "annulla", "ordina", "assegna",
                "dimentica", "punto1", "punto2", "campo", "scava", "costruisci", "galleria", "scala", "ponte",
                "conferma", "attiva", "disattiva", "difesa", "ferma"));
        for (Order order : Order.values()) {
            words.add(order.word());
        }
        return words.stream().distinct().toList();
    }

    @Override
    public Inventory getInventory() {
        return inventory;
    }
}
