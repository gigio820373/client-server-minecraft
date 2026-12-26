package dev.cairn.bridge;

import org.bukkit.Material;

/** Everything a helper can be told to do for more than a moment. */
enum Order {
    SEGUI(Material.LEAD, "Segui", "Ti seguo."),
    FERMO(Material.BARRIER, "Fermo", "Resto qui."),
    GUARDIA(Material.IRON_SWORD, "Guardia", "Faccio la guardia qui."),
    VAI(Material.COMPASS, "Vai", "Vado."),
    TORNA(Material.RED_BED, "Torna a casa", "Torno a casa."),
    ORTO(Material.WHEAT, "Orto", "Curo l'orto: raccolgo, ripianto e semino."),
    LEGNA(Material.IRON_AXE, "Legna", "Taglio alberi e ripianto il germoglio."),
    MINIERA(Material.IRON_PICKAXE, "Miniera", "Prendo i minerali in vista."),
    PIETRA(Material.STONE, "Pietra", "Prendo pietra lontano dalle costruzioni."),
    SABBIA(Material.SAND, "Sabbia", "Prendo sabbia."),
    GHIAIA(Material.GRAVEL, "Ghiaia", "Prendo ghiaia."),
    ARGILLA(Material.CLAY, "Argilla", "Prendo argilla."),
    CANNE(Material.SUGAR_CANE, "Canne", "Taglio canne, bambù e cactus lasciando la base."),
    FOGLIE(Material.OAK_LEAVES, "Foglie", "Sfoltisco le foglie naturali."),
    ANIMALI(Material.SHEARS, "Animali", "Mi occupo degli animali."),
    RACCOGLI(Material.HOPPER, "Raccogli", "Raccolgo quello che è a terra."),
    PESCA(Material.FISHING_ROD, "Pesca", "Vado a pescare."),
    CUCINA(Material.FURNACE, "Cucina", "Penso alle fornaci."),
    TORCE(Material.TORCH, "Torce", "Illumino i posti bui."),
    CASSA(Material.CHEST, "Cassa", "Porto tutto in cassa."),
    PRENDI(Material.BARREL, "Prendi", "Prendo dalla cassa quello che mi serve."),
    RECUPERA(Material.TOTEM_OF_UNDYING, "Recupera", "Vado a riprendere la tua roba."),
    TUTTO(Material.NETHER_STAR, "Tutto", "Faccio il giro delle attività attive."),
    /** Needs the name of what to make, so it has its own menu. */
    CREA(Material.CRAFTING_TABLE, "Crea", "Mi metto al lavoro."),
    /** These two start only after a preview and "conferma". */
    SCAVA(Material.IRON_SHOVEL, "Scava", "Scavo."),
    COSTRUISCI(Material.BRICKS, "Costruisci", "Costruisco."),
    DISFA(Material.TNT, "Disfa", "Tolgo quello che ho costruito.");

    final Material icon;
    final String title;
    final String answer;

    Order(Material icon, String title, String answer) {
        this.icon = icon;
        this.title = title;
        this.answer = answer;
    }

    String word() {
        return name().toLowerCase(java.util.Locale.ROOT);
    }

    static Order named(String word) {
        for (Order order : values()) {
            if (order.word().equals(word)) {
                return order;
            }
        }
        return null;
    }
}
