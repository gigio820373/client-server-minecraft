package dev.cairn.bridge;

import java.util.function.Predicate;
import org.bukkit.Location;
import org.bukkit.World;
import org.bukkit.block.Block;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemStack;

/** Which job runs now, and what all jobs share. */
final class Work {
    final Gather gather = new Gather(this);
    final Husbandry husbandry = new Husbandry(this);
    final Stations stations = new Stations(this);
    final Builder builder = new Builder(this);
    Settings settings = Settings.defaults();

    /** One step of the current order, every half second. */
    void step(Helper helper, Player owner) {
        if (helper.paused) {
            return;
        }
        if (helper.rest > 0) {
            helper.rest--;
            return;
        }
        switch (helper.order) {
            case SEGUI -> Nav.follow(helper, owner.getLocation());
            case FERMO -> { }
            case GUARDIA -> Nav.go(helper, helper.anchor, 2, 0.8);
            case VAI -> travel(helper, owner);
            case TORNA -> back(helper, owner);
            case ORTO -> gather.farm(helper, owner);
            case LEGNA -> gather.wood(helper, owner);
            case MINIERA -> gather.mine(helper, owner);
            case PIETRA, SABBIA, GHIAIA, ARGILLA, CANNE, FOGLIE -> gather.blocks(helper, owner);
            case ANIMALI -> husbandry.animals(helper, owner);
            case RACCOGLI -> husbandry.collect(helper, owner);
            case RECUPERA -> husbandry.recover(helper, owner);
            case PESCA -> gather.fish(helper, owner);
            case CUCINA -> stations.cook(helper, owner);
            case CREA -> stations.craft(helper, owner);
            case TORCE -> gather.torches(helper, owner);
            case CASSA -> stations.store(helper, owner);
            case PRENDI -> stations.fetch(helper, owner);
            case TUTTO -> round(helper, owner);
            case SCAVA, COSTRUISCI, DISFA -> builder.step(helper, owner);
        }
    }

    void say(Helper helper, Player owner, String message) {
        // The same sentence twice in a row helps nobody.
        if (!message.equals(helper.lastSaid)) {
            helper.lastSaid = message;
            owner.sendMessage("[" + helper.name + "] " + message);
        }
    }

    /** The job is done: the next one in the queue starts, if any. */
    void end(Helper helper, Player owner, String message) {
        say(helper, owner, message);
        if (!next(helper, owner)) {
            helper.begin(Order.SEGUI);
        }
    }

    /** Something is missing: stop here and drop what was to follow. */
    void fail(Helper helper, Player owner, String message) {
        boolean more = !helper.plan.isEmpty();
        helper.plan.clear();
        say(helper, owner, message + (more ? " Ho annullato i lavori in coda." : ""));
        String said = helper.lastSaid;
        helper.begin(Order.SEGUI);
        helper.lastSaid = said;
    }

    /** Starts the next job of the queue; false if there is none. */
    boolean next(Helper helper, Player owner) {
        Plan.Step step = helper.plan.next();
        if (step == null) {
            return false;
        }
        Order order = Order.named(step.job());
        if (order == null || settings.forbidden.contains(step.job())) {
            return next(helper, owner);
        }
        helper.begin(order);
        helper.current = step;
        helper.queued = true;
        say(helper, owner, "Ora: " + step.text() + ".");
        return true;
    }

    /** How much was asked, or {@code otherwise}. */
    static int goal(Helper helper, int otherwise) {
        return helper.current != null && helper.current.amount() > 0 ? helper.current.amount() : otherwise;
    }

    /** Counts towards the amount asked, if one was asked; "tutto" keeps its own count. */
    void counted(Helper helper, Player owner, int amount) {
        if (helper.current != null) {
            helper.done += amount;
            if (helper.done >= goal(helper, Integer.MAX_VALUE)) {
                end(helper, owner, "Fatto: " + helper.done + ".");
            }
        }
    }

    static void act(Helper helper) {
        helper.body.swingMainHand();
        helper.idle = 0;
    }

    /** Nothing to do for now: look again later, unless other jobs are waiting. */
    void idle(Helper helper, Player owner, int halfSeconds) {
        helper.target = null;
        helper.rest = halfSeconds;
        // Also when something is waiting behind it.
        if ((helper.queued || helper.current != null && !helper.plan.isEmpty()) && ++helper.idle >= 3) {
            end(helper, owner, "Non c'è altro da fare qui: " + helper.done + " fatti.");
        }
    }

    void forbidden(Helper helper, Player owner, Block block) {
        helper.skipped.add(block);
        helper.target = null;
        say(helper, owner, "Lì non hai il permesso, quindi non tocco.");
    }

    void keep(Helper helper, ItemStack item) {
        for (ItemStack rest : helper.bag.addItem(item).values()) {
            helper.body.getWorld().dropItemNaturally(helper.body.getLocation(), rest);
        }
    }

    private void travel(Helper helper, Player owner) {
        if (helper.goal == null) {
            end(helper, owner, "Scrivi /bot vai seguito da x y z");
            return;
        }
        Nav.Result result = Nav.go(helper, helper.goal, 2, 0.9);
        if (result != Nav.Result.MOVING) {
            say(helper, owner, result == Nav.Result.ARRIVED ? "Arrivato." : "Non riesco ad arrivarci.");
            helper.begin(Order.FERMO);
        }
    }

    private void back(Helper helper, Player owner) {
        if (helper.home == null) {
            end(helper, owner, "Non ho una casa: portami lì e scrivi /bot casa");
            return;
        }
        Nav.Result result = Nav.go(helper, helper.home, 2, 0.9);
        if (result == Nav.Result.MOVING) {
            return;
        }
        // Home was chosen by the owner: if the way is lost, jumping there is safe.
        if (result == Nav.Result.LOST) {
            helper.body.teleport(helper.home);
        }
        say(helper, owner, "Sono a casa.");
        if (!next(helper, owner)) {
            helper.begin(Order.FERMO);
        }
    }

    /** True once close enough to a spot; gives up on one it cannot reach. */
    boolean reach(Helper helper, Location spot, Block block) {
        Location at = helper.body.getLocation();
        double dx = at.getX() - spot.getX();
        double dz = at.getZ() - spot.getZ();
        if (dx * dx + dz * dz <= 6.25 && Math.abs(at.getY() - spot.getY()) <= 9) {
            helper.patience = 0;
            return true;
        }
        if (++helper.patience > 40) {
            if (block != null) {
                helper.skipped.add(block);
            }
            helper.target = null;
            helper.patience = 0;
        } else {
            helper.body.getPathfinder().moveTo(spot, 0.75);
        }
        return false;
    }

    boolean reach(Helper helper, Block block) {
        return reach(helper, block.getLocation().add(0.5, 0, 0.5), block);
    }

    /** The closest wanted block around where the order was given. */
    private Block nearest(Helper helper, int radius, int height, Predicate<Block> wanted) {
        Location from = helper.anchor;
        World world = from.getWorld();
        if (!world.equals(helper.body.getWorld())) {
            return null;
        }
        Location at = helper.body.getLocation();
        Block best = null;
        double closest = Double.MAX_VALUE;
        for (int x = -radius; x <= radius; x++) {
            for (int z = -radius; z <= radius; z++) {
                // Never load new ground just to look.
                if (!world.isChunkLoaded((from.getBlockX() + x) >> 4, (from.getBlockZ() + z) >> 4)) {
                    continue;
                }
                for (int y = -height; y <= height; y++) {
                    // Distance first: what could not be closer is not even read.
                    double dx = from.getBlockX() + x - at.getX();
                    double dy = from.getBlockY() + y - at.getY();
                    double dz = from.getBlockZ() + z - at.getZ();
                    double distance = dx * dx + dy * dy + dz * dz;
                    if (distance >= closest) {
                        continue;
                    }
                    Block block = world.getBlockAt(from.getBlockX() + x, from.getBlockY() + y, from.getBlockZ() + z);
                    if (wanted.test(block) && !helper.skipped.contains(block)) {
                        best = block;
                        closest = distance;
                    }
                }
            }
        }
        return best;
    }

    /** Keeps the current target while it is still wanted, else looks for one. */
    Block aim(Helper helper, int radius, int height, Predicate<Block> wanted) {
        if (helper.target == null || !wanted.test(helper.target)) {
            helper.target = nearest(helper, Math.min(radius, settings.radius), height, wanted);
            helper.patience = 0;
        }
        return helper.target;
    }

    /** Each activity the owner left on runs until it has nothing to do, then the next. */
    private void round(Helper helper, Player owner) {
        java.util.List<String> on = Helper.ACTIVITIES.stream()
                .filter(a -> helper.activities.contains(a) && !settings.forbidden.contains(a)).toList();
        if (on.isEmpty()) {
            end(helper, owner, "Non c'è nessuna attività accesa: /bot attiva orto");
            return;
        }
        boolean busy = switch (on.get(helper.step % on.size())) {
            case "orto" -> gather.farmHasWork(helper) && run(() -> gather.farm(helper, owner));
            case "legna" -> helper.done < 16 && gather.treeNearby(helper) && run(() -> gather.wood(helper, owner));
            case "raccogli" -> husbandry.somethingLoose(helper) && run(() -> husbandry.collect(helper, owner));
            // A minute or so with the animals is enough.
            case "animali" -> helper.beat % 160 < 80 && husbandry.hasWork(helper)
                    && run(() -> husbandry.animals(helper, owner));
            case "cucina" -> stations.furnaceHasWork(helper) && run(() -> stations.cook(helper, owner));
            default -> stations.roundStore(helper, owner);
        };
        if (!busy) {
            helper.step = (helper.step + 1) % on.size();
            helper.done = 0;
            helper.target = null;
            helper.skipped.clear();
            // A whole turn with nothing to do: look again in a few seconds, not at once.
            if (helper.step == 0) {
                helper.rest = Math.max(helper.rest, 6);
            }
        }
    }

    private static boolean run(Runnable job) {
        job.run();
        return true;
    }
}
