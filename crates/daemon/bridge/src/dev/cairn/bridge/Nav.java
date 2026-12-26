package dev.cairn.bridge;

import org.bukkit.Location;

/** Getting about: on foot whenever possible, in short stretches, with a limit to the attempts. */
final class Nav {
    enum Result { ARRIVED, MOVING, LOST }

    private Nav() {}

    private static void walk(Helper helper, Location to, double speed) {
        Location from = helper.body.getLocation();
        double distance = from.distance(to);
        if (distance > 14) {
            // Far targets are beyond what a path can cover: head there a stretch at a time.
            double part = 14 / distance;
            to = from.clone().add((to.getX() - from.getX()) * part, (to.getY() - from.getY()) * part,
                    (to.getZ() - from.getZ()) * part);
        }
        helper.body.getPathfinder().moveTo(to, speed);
    }

    /** LOST after three tries that got no closer, or if the goal is in another world. */
    static Result go(Helper helper, Location goal, double within, double speed) {
        Location from = helper.body.getLocation();
        if (!from.getWorld().equals(goal.getWorld())) {
            return Result.LOST;
        }
        double distance = from.distance(goal);
        if (distance <= within) {
            helper.body.getPathfinder().stopPathfinding();
            helper.progress.reset();
            helper.retries = 0;
            return Result.ARRIVED;
        }
        if (helper.progress.stuck(distance)) {
            helper.progress.reset();
            helper.body.getPathfinder().stopPathfinding();
            if (++helper.retries >= 3) {
                helper.retries = 0;
                return Result.LOST;
            }
        }
        walk(helper, goal, speed);
        return Result.MOVING;
    }

    /** Next to the owner; a jump only when walking cannot do it. */
    static void follow(Helper helper, Location owner) {
        Location from = helper.body.getLocation();
        if (!from.getWorld().equals(owner.getWorld()) || from.distanceSquared(owner) > 48 * 48
                || go(helper, owner, 3, 0.85) == Result.LOST) {
            helper.body.teleport(owner);
            helper.progress.reset();
        }
    }
}
