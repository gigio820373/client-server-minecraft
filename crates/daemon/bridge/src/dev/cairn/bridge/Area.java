package dev.cairn.bridge;

import java.util.ArrayList;
import java.util.List;

/** Shapes made of block positions. No server classes: tested on its own. */
final class Area {
    record Spot(int x, int y, int z) {
        Spot plus(int dx, int dy, int dz) {
            return new Spot(x + dx, y + dy, z + dz);
        }
    }

    record Box(Spot min, Spot max) {
        static Box of(Spot a, Spot b) {
            return new Box(new Spot(Math.min(a.x, b.x), Math.min(a.y, b.y), Math.min(a.z, b.z)),
                    new Spot(Math.max(a.x, b.x), Math.max(a.y, b.y), Math.max(a.z, b.z)));
        }

        long volume() {
            return (long) (max.x - min.x + 1) * (max.y - min.y + 1) * (max.z - min.z + 1);
        }

        boolean contains(int x, int y, int z) {
            return x >= min.x && x <= max.x && y >= min.y && y <= max.y && z >= min.z && z <= max.z;
        }

        /** Layer by layer, going back and forth; upwards to build, downwards to dig. */
        List<Spot> spots(boolean downwards) {
            List<Spot> spots = new ArrayList<>();
            for (int i = 0; i <= max.y - min.y; i++) {
                int y = downwards ? max.y - i : min.y + i;
                for (int x = min.x; x <= max.x; x++) {
                    for (int z = 0; z <= max.z - min.z; z++) {
                        spots.add(new Spot(x, y, (x - min.x) % 2 == 0 ? min.z + z : max.z - z));
                    }
                }
            }
            return spots;
        }
    }

    private Area() {}

    /** A passage from {@code start} (at foot level) towards (dx, dz), dug from the top of each slice. */
    static List<Spot> tunnel(Spot start, int dx, int dz, int length, int width, int height) {
        List<Spot> spots = new ArrayList<>();
        for (int step = 0; step < length; step++) {
            for (int up = height - 1; up >= 0; up--) {
                for (int side = 0; side < width; side++) {
                    spots.add(start.plus(dx * step - dz * side, up, dz * step + dx * side));
                }
            }
        }
        return spots;
    }

    /** One block forward and one up each time. */
    static List<Spot> stairs(Spot start, int dx, int dz, int count) {
        List<Spot> spots = new ArrayList<>();
        for (int i = 0; i < count; i++) {
            spots.add(start.plus(dx * i, i, dz * i));
        }
        return spots;
    }

    static List<Spot> line(Spot start, int dx, int dz, int count) {
        List<Spot> spots = new ArrayList<>();
        for (int i = 0; i < count; i++) {
            spots.add(start.plus(dx * i, 0, dz * i));
        }
        return spots;
    }
}
