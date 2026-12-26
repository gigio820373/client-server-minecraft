package dev.cairn.bridge;

import java.util.function.Predicate;
import org.bukkit.Material;
import org.bukkit.entity.Player;
import org.bukkit.inventory.Inventory;

/** What to do next to get ahead, judging by what the player carries. */
final class Advice {
    private Advice() {}

    static String next(Player player) {
        Inventory has = player.getInventory();
        Predicate<Material> iron = m -> m == Material.IRON_PICKAXE;
        boolean diamondPick = Bag.has(has, m -> m == Material.DIAMOND_PICKAXE || m == Material.NETHERITE_PICKAXE);
        if (!Bag.has(has, m -> m.name().endsWith("_PICKAXE"))) {
            return "Prima il legno: taglialo (o /bot legna), fai un banco da lavoro e un piccone di legno.";
        }
        if (!Bag.has(has, iron) && !diamondPick) {
            if (Bag.has(has, m -> m == Material.WOODEN_PICKAXE)) {
                return "Scava un po' di pietra e fai un piccone di pietra.";
            }
            return "Ora il ferro: cercalo nelle grotte, cuocilo (/bot cucina) e fai un piccone di ferro.";
        }
        if (!Bag.has(has, m -> m == Material.SHIELD)) {
            return "Fai uno scudo (6 assi e 1 ferro): ti salva la vita.";
        }
        if (!diamondPick) {
            return "Cerca i diamanti in basso, intorno all'altezza -58. Porta torce e cibo.";
        }
        if (!Bag.has(has, m -> m == Material.ENCHANTING_TABLE) && player.getLevel() < 30) {
            return "Fai un tavolo degli incantesimi e accumula livelli.";
        }
        if (!Bag.has(has, m -> m == Material.BLAZE_ROD || m == Material.ENDER_EYE)) {
            return "È il momento del Nether: portale di ossidiana, poi cerca una fortezza.";
        }
        return "Occhi di Ender alla mano: cerca la fortezza e sfida il drago.";
    }
}
