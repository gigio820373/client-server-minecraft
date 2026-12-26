package dev.cairn.bridge;

import org.bukkit.Material;

/** Everything a helper can be told to do for more than a moment. */
enum Order {
    SEGUI(Material.LEAD, "Segui", "Ti seguo."),
    FERMO(Material.BARRIER, "Fermo", "Resto qui."),
    GUARDIA(Material.IRON_SWORD, "Guardia", "Faccio la guardia qui."),
    ORTO(Material.WHEAT, "Orto", "Curo l'orto: raccolgo, ripianto e semino."),
    LEGNA(Material.IRON_AXE, "Legna", "Taglio alberi e ripianto il germoglio."),
    MINIERA(Material.IRON_PICKAXE, "Miniera", "Prendo i minerali in vista."),
    ANIMALI(Material.SHEARS, "Animali", "Mi occupo degli animali."),
    RACCOGLI(Material.HOPPER, "Raccogli", "Raccolgo quello che è a terra."),
    PESCA(Material.FISHING_ROD, "Pesca", "Vado a pescare."),
    CUCINA(Material.FURNACE, "Cucina", "Penso alle fornaci."),
    TORCE(Material.TORCH, "Torce", "Illumino i posti bui."),
    CASSA(Material.CHEST, "Cassa", "Porto tutto in cassa."),
    PRENDI(Material.BARREL, "Prendi", "Prendo dalla cassa quello che mi serve."),
    TUTTO(Material.NETHER_STAR, "Tutto", "Faccio il giro: orto, raccolta, animali, fornaci, cassa."),
    TORNA(Material.RED_BED, "Torna a casa", "Torno a casa."),
    /** Needs the name of what to make, so it has its own menu. */
    CREA(Material.CRAFTING_TABLE, "Crea", "Mi metto al lavoro.");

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
}
