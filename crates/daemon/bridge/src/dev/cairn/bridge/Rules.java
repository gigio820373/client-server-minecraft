package dev.cairn.bridge;

import java.util.List;

/** Small decisions that need no server, so that they can be tested. */
final class Rules {
    private static final List<String> BUILT = List.of("PLANKS", "BRICK", "GLASS", "DOOR", "STAIRS", "SLAB", "WOOL",
            "TORCH", "LANTERN", "FENCE", "WALL", "CHEST", "BARREL", "SIGN", "BED", "CARPET", "LADDER", "RAIL",
            "CONCRETE", "TERRACOTTA", "POLISHED", "CHISELED", "SMOOTH", "CUT_", "CRAFTING", "FURNACE", "SMOKER",
            "ANVIL", "BOOKSHELF", "REDSTONE_WIRE", "REPEATER", "COMPARATOR", "PISTON", "HOPPER", "LEVER", "BUTTON",
            "PRESSURE_PLATE", "SHULKER", "BEACON", "SPAWNER", "PORTAL", "FARMLAND", "COBBLE");

    private static final java.util.Map<String, Boolean> KNOWN = new java.util.concurrent.ConcurrentHashMap<>();

    private Rules() {}

    /** Whether a block looks put there by someone. Badlands terracotta counts too: better safe. */
    static boolean built(String material) {
        return KNOWN.computeIfAbsent(material,
                name -> BUILT.stream().anyMatch(name::contains) && !name.equals("BEDROCK"));
    }

    /** Notices that walking is getting nowhere. */
    static final class Progress {
        private final int patience;
        private double best = Double.MAX_VALUE;
        private int waited;

        Progress(int patience) {
            this.patience = patience;
        }

        /** Call each step with the distance left; true once it has stopped shrinking for too long. */
        boolean stuck(double distance) {
            if (distance < best - 0.5) {
                best = distance;
                waited = 0;
                return false;
            }
            return ++waited >= patience;
        }

        void reset() {
            best = Double.MAX_VALUE;
            waited = 0;
        }
    }

    static double swordDamage(String sword) {
        if (sword.startsWith("NETHERITE")) return 8;
        if (sword.startsWith("DIAMOND")) return 7;
        if (sword.startsWith("IRON")) return 6;
        if (sword.startsWith("STONE") || sword.startsWith("COPPER")) return 5;
        return sword.isEmpty() ? 2 : 4;
    }
}
