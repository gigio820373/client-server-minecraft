package dev.cairn.bridge;

import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Predicate;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.block.Block;
import org.bukkit.block.Container;
import org.bukkit.block.Furnace;
import org.bukkit.entity.Player;
import org.bukkit.inventory.FurnaceInventory;
import org.bukkit.inventory.Inventory;
import org.bukkit.inventory.ItemStack;

/** Chests, furnaces and crafting. */
final class Stations {
    private final Work work;

    Stations(Work work) {
        this.work = work;
    }

    static boolean isChest(Block block) {
        Material type = block.getType();
        return type == Material.CHEST || type == Material.BARREL || type == Material.TRAPPED_CHEST;
    }

    static boolean isFurnace(Block block) {
        Material type = block.getType();
        return type == Material.FURNACE || type == Material.BLAST_FURNACE || type == Material.SMOKER;
    }

    static boolean hasAssigned(Helper helper, Predicate<Block> kind) {
        return helper.assigned.stream().anyMatch(at -> at.isWorldLoaded()
                && at.getWorld().isChunkLoaded(at.getBlockX() >> 4, at.getBlockZ() >> 4) && kind.test(at.getBlock()));
    }

    /** The closest assigned block of a kind, in the helper's world and not too far. */
    static Block assigned(Helper helper, Predicate<Block> kind) {
        Location here = helper.body.getLocation();
        Block best = null;
        double closest = 48 * 48;
        for (Location at : helper.assigned) {
            if (!at.isWorldLoaded() || !at.getWorld().equals(here.getWorld())
                    || !at.getWorld().isChunkLoaded(at.getBlockX() >> 4, at.getBlockZ() >> 4)
                    || !kind.test(at.getBlock()) || helper.skipped.contains(at.getBlock())) {
                continue;
            }
            double distance = at.distanceSquared(here);
            if (distance <= closest) {
                best = at.getBlock();
                closest = distance;
            }
        }
        return best;
    }

    // ---- fornaci

    private static Material cooked(Material raw) {
        return switch (raw) {
            case BEEF -> Material.COOKED_BEEF;
            case PORKCHOP -> Material.COOKED_PORKCHOP;
            case CHICKEN -> Material.COOKED_CHICKEN;
            case MUTTON -> Material.COOKED_MUTTON;
            case RABBIT -> Material.COOKED_RABBIT;
            case COD -> Material.COOKED_COD;
            case SALMON -> Material.COOKED_SALMON;
            case POTATO -> Material.BAKED_POTATO;
            case RAW_IRON -> Material.IRON_INGOT;
            case RAW_GOLD -> Material.GOLD_INGOT;
            case RAW_COPPER -> Material.COPPER_INGOT;
            default -> null;
        };
    }

    /** A blast furnace takes only ores, a smoker only food. */
    private static boolean goes(Material furnace, Material raw) {
        if (cooked(raw) == null) {
            return false;
        }
        boolean ore = raw.name().startsWith("RAW_");
        return furnace == Material.FURNACE || (furnace == Material.BLAST_FURNACE ? ore : !ore);
    }

    private static boolean fuel(Material material) {
        return material == Material.COAL || material == Material.CHARCOAL;
    }

    private static boolean smelting(Block block) {
        return isFurnace(block) && block.getState() instanceof Furnace furnace
                && furnace.getInventory().getSmelting() != null;
    }

    private static boolean needs(Helper helper, Block block) {
        if (!isFurnace(block) || !(block.getState() instanceof Furnace furnace)) {
            return false;
        }
        FurnaceInventory inside = furnace.getInventory();
        return inside.getResult() != null
                || inside.getSmelting() == null && Bag.has(helper.bag, m -> goes(block.getType(), m))
                        && (inside.getFuel() != null || Bag.has(helper.bag, Stations::fuel));
    }

    boolean furnaceHasWork(Helper helper) {
        return assigned(helper, b -> needs(helper, b)) != null;
    }

    void cook(Helper helper, Player owner) {
        // What is inside a furnace belongs to someone: it uses only those it was given.
        if (!hasAssigned(helper, Stations::isFurnace)) {
            work.fail(helper, owner, "Guarda la tua fornace e scrivi /bot assegna: uso solo quelle.");
            return;
        }
        Block block = assigned(helper, b -> needs(helper, b));
        if (block == null) {
            // Still smelting is not the same as nothing to do.
            if (assigned(helper, Stations::smelting) != null) {
                helper.rest = 20;
            } else {
                work.idle(helper, owner, 20);
            }
            return;
        }
        if (!work.reach(helper, block)) {
            return;
        }
        if (!Guard.using(owner, block)) {
            work.forbidden(helper, owner, block);
            return;
        }
        FurnaceInventory inside = ((Furnace) block.getState()).getInventory();
        ItemStack result = inside.getResult();
        int out = 0;
        if (result != null) {
            out = result.getAmount();
            work.keep(helper, result);
            inside.setResult(null);
        }
        Material type = block.getType();
        int raw = Bag.find(helper.bag, m -> goes(type, m));
        if (inside.getSmelting() == null && raw >= 0) {
            if (inside.getFuel() == null) {
                int fuel = Bag.find(helper.bag, Stations::fuel);
                if (fuel >= 0) {
                    inside.setFuel(helper.bag.getItem(fuel));
                    helper.bag.setItem(fuel, null);
                }
            }
            if (inside.getFuel() != null) {
                inside.setSmelting(helper.bag.getItem(raw));
                helper.bag.setItem(raw, null);
            }
        }
        Work.act(helper);
        helper.rest = 4;
        if (out > 0) {
            work.counted(helper, owner, out);
        }
    }

    // ---- casse

    /** An assigned chest if the owner chose any, else the closest one. */
    private Block chest(Helper helper) {
        return hasAssigned(helper, Stations::isChest) ? assigned(helper, Stations::isChest)
                : work.aim(helper, 16, 3, Stations::isChest);
    }

    /** Null while walking there, or if it may not be opened. */
    private Inventory open(Helper helper, Player owner, Block block) {
        if (!work.reach(helper, block) || !(block.getState() instanceof Container box)) {
            return null;
        }
        if (!Guard.using(owner, block)) {
            work.forbidden(helper, owner, block);
            return null;
        }
        return box.getInventory();
    }

    /** Leaves tools, a little food and something to sow in the bag. */
    static void unload(Helper helper, Inventory chest) {
        int meals = 0;
        Set<Material> seeds = new HashSet<>();
        for (int slot = 0; slot < helper.bag.getSize(); slot++) {
            ItemStack item = helper.bag.getItem(slot);
            if (item == null || Bag.isTool(item.getType())) {
                continue;
            }
            if (Bag.isMeal(item.getType()) && meals++ < 1) {
                continue;
            }
            if (Bag.isSeed(item.getType()) && seeds.add(item.getType())) {
                continue;
            }
            Map<Integer, ItemStack> rest = chest.addItem(item);
            helper.bag.setItem(slot, rest.isEmpty() ? null : rest.get(0));
        }
    }

    void store(Helper helper, Player owner) {
        Block block = chest(helper);
        if (block == null) {
            work.fail(helper, owner, "Non trovo una cassa che posso usare qui vicino.");
            return;
        }
        Inventory chest = open(helper, owner, block);
        if (chest != null) {
            unload(helper, chest);
            work.end(helper, owner, "Fatto con la cassa.");
        }
    }

    /** The chest step of "tutto"; false once done or if there is nowhere to go. */
    boolean roundStore(Helper helper, Player owner) {
        Block block = chest(helper);
        if (block == null) {
            return false;
        }
        Inventory chest = open(helper, owner, block);
        if (chest == null) {
            return helper.target != null || !helper.skipped.contains(block);
        }
        unload(helper, chest);
        helper.rest = 60;
        return false;
    }

    void fetch(Helper helper, Player owner) {
        if (!hasAssigned(helper, Stations::isChest)) {
            work.fail(helper, owner, "Per prendere roba guarda una cassa e scrivi /bot assegna: prendo solo da quelle.");
            return;
        }
        Block block = assigned(helper, Stations::isChest);
        if (block == null) {
            work.fail(helper, owner, "La cassa assegnata è troppo lontana.");
            return;
        }
        Inventory chest = open(helper, owner, block);
        if (chest == null) {
            return;
        }
        // One stack of each thing the helper is missing.
        List<Predicate<Material>> needs = List.of(
                m -> m.name().endsWith("_PICKAXE"), m -> m.name().endsWith("_SWORD"),
                m -> m.name().endsWith("_AXE"), m -> m.name().endsWith("_SHOVEL"), m -> m.name().endsWith("_HOE"),
                m -> m == Material.SHEARS, m -> m == Material.FISHING_ROD, m -> m == Material.BUCKET,
                m -> m == Material.WHEAT_SEEDS, m -> m == Material.CARROT, m -> m == Material.POTATO,
                m -> m == Material.WHEAT, Bag::isMeal, m -> m == Material.TORCH, m -> m == Material.BONE_MEAL,
                m -> m == Material.COAL, m -> m == Material.STICK);
        int taken = 0;
        for (Predicate<Material> need : needs) {
            int slot = Bag.find(chest, need);
            if (slot >= 0 && !Bag.has(helper.bag, need) && !Bag.full(helper.bag)) {
                helper.bag.addItem(chest.getItem(slot));
                chest.setItem(slot, null);
                taken++;
            }
        }
        work.end(helper, owner, taken > 0 ? "Ho preso quello che mi serve." : "Non c'è niente che mi serva.");
    }

    // ---- crea

    void craft(Helper helper, Player owner) {
        if (helper.current == null) {
            work.end(helper, owner, "Scrivi /bot crea seguito dal nome, per esempio /bot crea torcia 8");
            return;
        }
        Material wanted = Crafter.named(helper.current.item());
        if (wanted == null) {
            work.fail(helper, owner, "Non conosco l'oggetto " + helper.current.item() + ".");
            return;
        }
        Crafter.Way way = Crafter.possible(helper.bag, wanted);
        if (way == null) {
            String made = helper.done > 0 ? "Ne ho fatti " + helper.done + ", poi basta. " : "";
            work.fail(helper, owner, made + Crafter.missing(wanted));
            return;
        }
        Material station = way.station();
        if (station != null) {
            Block table = work.aim(helper, 16, 3, b -> b.getType() == station);
            if (table == null) {
                work.fail(helper, owner, "Mi serve qui vicino: " + station.name().toLowerCase(java.util.Locale.ROOT));
                return;
            }
            if (!work.reach(helper, table)) {
                return;
            }
            if (!Guard.using(owner, table)) {
                work.fail(helper, owner, "Non hai il permesso di usare quel banco.");
                return;
            }
        }
        if (!Crafter.make(helper.bag, way)) {
            work.fail(helper, owner, "Non ho posto nello zaino.");
            return;
        }
        Work.act(helper);
        helper.done += way.result().getAmount();
        helper.target = null;
        helper.rest = 1;
        if (helper.done >= Work.goal(helper, 1)) {
            work.end(helper, owner, "Fatti " + helper.done + " " + wanted.name().toLowerCase(java.util.Locale.ROOT) + ".");
        }
    }
}
