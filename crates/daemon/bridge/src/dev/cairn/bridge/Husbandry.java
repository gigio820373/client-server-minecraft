package dev.cairn.bridge;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.ThreadLocalRandom;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.entity.Animals;
import org.bukkit.entity.Entity;
import org.bukkit.entity.Item;
import org.bukkit.entity.Player;
import org.bukkit.entity.Sheep;
import org.bukkit.inventory.ItemStack;

/** Animals, and things lying on the ground. Nothing is ever killed. */
final class Husbandry {
    private final Work work;

    Husbandry(Work work) {
        this.work = work;
    }

    private static List<Animals> near(Helper helper) {
        List<Animals> near = new ArrayList<>();
        for (Entity entity : helper.body.getNearbyEntities(14, 4, 14)) {
            if (entity instanceof Animals animal) {
                near.add(animal);
            }
        }
        return near;
    }

    private static boolean shearable(Helper helper, Animals animal) {
        return animal instanceof Sheep sheep && sheep.isAdult() && !sheep.isSheared()
                && Bag.has(helper.bag, m -> m == Material.SHEARS);
    }

    private static boolean milkable(Helper helper, Animals animal) {
        // By name: the mooshroom is called differently on older servers.
        String kind = animal.getType().name();
        return (kind.equals("COW") || kind.equals("MOOSHROOM") || kind.equals("MUSHROOM_COW") || kind.equals("GOAT"))
                && animal.isAdult()
                && Bag.has(helper.bag, m -> m == Material.BUCKET);
    }

    private boolean breedable(Helper helper, List<Animals> near, Animals animal) {
        // Enough is enough: a crowded pen slows the whole server.
        return animal.isAdult() && animal.canBreed() && !animal.isLoveMode()
                && near.stream().filter(a -> a.getType() == animal.getType()).count() < work.settings.herd
                && Bag.find(helper.bag, animal::isBreedItem) >= 0;
    }

    boolean hasWork(Helper helper) {
        List<Animals> near = near(helper);
        return near.stream().anyMatch(a -> shearable(helper, a) || milkable(helper, a) || breedable(helper, near, a));
    }

    /** One thing with one animal: walk up to it first, ask permission, then act. */
    void animals(Helper helper, Player owner) {
        List<Animals> near = near(helper);
        if (near.isEmpty()) {
            work.say(helper, owner, "Non vedo animali: portami vicino al recinto.");
            work.idle(helper, owner, 20);
            return;
        }
        for (Animals animal : near) {
            boolean shear = shearable(helper, animal);
            boolean milk = !shear && milkable(helper, animal);
            if (!shear && !milk && !breedable(helper, near, animal)) {
                continue;
            }
            if (!work.reach(helper, animal.getLocation(), null)) {
                return;
            }
            if (!Guard.touching(owner, animal)) {
                work.say(helper, owner, "Lì non hai il permesso, quindi non tocco.");
                work.idle(helper, owner, 20);
                return;
            }
            if (shear) {
                Sheep sheep = (Sheep) animal;
                Material wool = Material.matchMaterial(sheep.getColor().name() + "_WOOL");
                sheep.setSheared(true);
                work.keep(helper, new ItemStack(wool, 1 + ThreadLocalRandom.current().nextInt(3)));
                Bag.wear(helper.bag, Bag.find(helper.bag, m -> m == Material.SHEARS));
            } else if (milk) {
                Bag.take(helper.bag, Material.BUCKET, 1);
                work.keep(helper, new ItemStack(Material.MILK_BUCKET));
            } else {
                animal.setLoveModeTicks(600);
                Bag.use(helper.bag, Bag.find(helper.bag, animal::isBreedItem));
            }
            Work.act(helper);
            helper.rest = 2;
            work.counted(helper, owner, 1);
            return;
        }
        // Eggs laid in the meantime.
        Item egg = loose(helper, 12, Material.EGG);
        if (egg != null && !Bag.full(helper.bag)) {
            pick(helper, owner, egg);
            return;
        }
        work.idle(helper, owner, 20);
    }

    private static Item loose(Helper helper, double radius, Material only) {
        Item best = null;
        double closest = Double.MAX_VALUE;
        for (Entity entity : helper.body.getNearbyEntities(radius, 4, radius)) {
            // Leave alone what has only just been thrown.
            if (entity instanceof Item item && item.getTicksLived() > 100
                    && (only == null || item.getItemStack().getType() == only)) {
                double distance = item.getLocation().distanceSquared(helper.body.getLocation());
                if (distance < closest) {
                    best = item;
                    closest = distance;
                }
            }
        }
        return best;
    }

    private void pick(Helper helper, Player owner, Item item) {
        if (!work.reach(helper, item.getLocation(), null)) {
            return;
        }
        int amount = item.getItemStack().getAmount();
        work.keep(helper, item.getItemStack());
        item.remove();
        helper.idle = 0;
        work.counted(helper, owner, amount);
    }

    boolean somethingLoose(Helper helper) {
        return !Bag.full(helper.bag) && loose(helper, 16, null) != null;
    }

    void collect(Helper helper, Player owner) {
        Item item = loose(helper, 16, null);
        if (item == null) {
            work.idle(helper, owner, 6);
        } else if (Bag.full(helper.bag)) {
            work.end(helper, owner, "Lo zaino è pieno.");
        } else {
            pick(helper, owner, item);
        }
    }

    /** Goes where the owner died and picks up what is still there. */
    void recover(Helper helper, Player owner) {
        Location spot = helper.death;
        if (spot == null || !spot.getWorld().equals(helper.body.getWorld())) {
            work.fail(helper, owner, "Non so dove recuperare: vale per l'ultima morte, nello stesso mondo.");
            return;
        }
        if (helper.body.getLocation().distanceSquared(spot) > 9) {
            if (Nav.go(helper, spot, 3, 1.0) == Nav.Result.LOST) {
                work.fail(helper, owner, "Non riesco ad arrivare dove sei morto.");
            }
            return;
        }
        for (Entity entity : helper.body.getNearbyEntities(8, 4, 8)) {
            if (entity instanceof Item item && !Bag.full(helper.bag)) {
                work.keep(helper, item.getItemStack());
                item.remove();
                helper.done++;
            }
        }
        boolean full = Bag.full(helper.bag);
        work.end(helper, owner, helper.done > 0
                ? "Ho preso " + helper.done + " mucchi" + (full ? ", zaino pieno" : "") + ": /bot dammi"
                : "Non c'è più niente.");
    }
}
