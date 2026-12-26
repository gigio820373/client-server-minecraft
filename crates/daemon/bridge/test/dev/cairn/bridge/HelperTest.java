package dev.cairn.bridge;

import java.util.List;
import java.util.Random;

/** The parts of the helper that need no server. Run with test.sh. */
public final class HelperTest {
    private static int checks;

    private static void check(boolean ok, String what) {
        checks++;
        if (!ok) {
            throw new AssertionError(what);
        }
    }

    public static void main(String[] args) {
        check(Plan.read("legna 64").equals(new Plan.Step("legna", 64, "")), "quantity");
        check(Plan.read("raccogli legna 64").equals(new Plan.Step("legna", 64, "")), "raccogli legna");
        check(Plan.read("raccogli 10").job().equals("raccogli"), "raccogli alone");
        check(Plan.read("crea torcia 16").equals(new Plan.Step("crea", 16, "torcia")), "crafting");
        check(Plan.read("COLTIVA").job().equals("orto"), "alias");
        for (String bad : new String[] {"", "segui", "legna 0", "legna -1", "legna tanta", "crea", "crea a;b 2",
                "legna 1 2", "tutto"}) {
            check(Plan.read(bad) == null, "refused: " + bad);
        }
        check(Plan.read("legna 9999").amount() == 2304, "amount capped");

        Plan plan = new Plan();
        for (int i = 0; i < Plan.ROOM; i++) {
            check(plan.add(Plan.read("orto")), "room");
        }
        check(!plan.add(Plan.read("orto")), "full queue");
        plan.load(List.of("legna 3", "rubbish", "crea pane 2"));
        check(plan.texts().equals(List.of("legna 3", "crea pane 2")), "saved and read back");
        plan.first(plan.next());
        check(plan.next().text().equals("legna 3") && plan.next().text().equals("crea pane 2"), "order kept");
        check(plan.next() == null && plan.isEmpty(), "empty");

        // One plank stack suits both ingredients, the other stack only the first.
        check(Craft.pay(new boolean[][] {{true, true}, {true, false}}, new int[] {1, 1}) != null, "rearranged");
        check(Craft.pay(new boolean[][] {{true}, {true}}, new int[] {1}) == null, "not enough");
        random();
        shapes();
        rules();
        System.out.println("OK: " + checks + " checks");
    }

    private static void shapes() {
        Area.Box box = Area.Box.of(new Area.Spot(2, 5, 3), new Area.Spot(0, 4, 1));
        check(box.volume() == 18, "volume");
        for (boolean down : new boolean[] {true, false}) {
            List<Area.Spot> spots = box.spots(down);
            check(spots.size() == 18 && new java.util.HashSet<>(spots).size() == 18, "every spot once");
            check(spots.stream().allMatch(s -> box.contains(s.x(), s.y(), s.z())), "all inside");
            check(spots.get(0).y() == (down ? 5 : 4) && spots.get(17).y() == (down ? 4 : 5), "layer order");
        }
        check(!box.contains(3, 4, 1) && !box.contains(0, 6, 1), "outside");

        // Facing east: two high, three wide.
        List<Area.Spot> tunnel = Area.tunnel(new Area.Spot(10, 60, 10), 1, 0, 4, 3, 2);
        check(tunnel.size() == 24 && new java.util.HashSet<>(tunnel).size() == 24, "tunnel size");
        check(tunnel.stream().allMatch(s -> s.x() >= 10 && s.x() <= 13 && s.y() >= 60 && s.y() <= 61
                && s.z() >= 10 && s.z() <= 12), "tunnel stays in its place");
        check(Area.tunnel(new Area.Spot(0, 0, 0), 0, -1, 3, 1, 1).get(2).equals(new Area.Spot(0, 0, -2)), "north");
        check(Area.stairs(new Area.Spot(0, 0, 0), 0, 1, 3).get(2).equals(new Area.Spot(0, 2, 2)), "stairs");
        check(Area.line(new Area.Spot(0, 0, 0), -1, 0, 3).get(2).equals(new Area.Spot(-2, 0, 0)), "bridge");
    }

    private static void rules() {
        for (String built : new String[] {"OAK_PLANKS", "COBBLESTONE", "STONE_BRICKS", "GLASS_PANE", "OAK_DOOR",
                "CHEST", "TORCH", "WHITE_WOOL", "SMOOTH_STONE", "FARMLAND"}) {
            check(Rules.built(built), "built: " + built);
        }
        for (String wild : new String[] {"STONE", "DEEPSLATE", "DIRT", "GRASS_BLOCK", "SAND", "GRAVEL", "CLAY",
                "OAK_LOG", "OAK_LEAVES", "IRON_ORE", "BEDROCK", "WATER", "AIR", "ANDESITE"}) {
            check(!Rules.built(wild), "natural: " + wild);
        }
        Rules.Progress progress = new Rules.Progress(3);
        check(!progress.stuck(10) && !progress.stuck(8) && !progress.stuck(6), "getting closer");
        check(!progress.stuck(6) && !progress.stuck(5.8) && progress.stuck(6), "stuck after three");
        progress.reset();
        check(!progress.stuck(100), "starts again");
        check(Rules.swordDamage("") < Rules.swordDamage("WOODEN_SWORD")
                && Rules.swordDamage("IRON_SWORD") < Rules.swordDamage("NETHERITE_SWORD"), "swords");
        check(Plan.read("pietra 32").amount() == 32 && Plan.read("raccogli sabbia 8").job().equals("sabbia"),
                "new jobs");
        check(Plan.read("scava") == null && Plan.read("costruisci") == null, "need a confirmation, never queued");
    }

    /** Against trying every possibility: same answer, and never more taken than there is. */
    private static void random() {
        Random random = new Random(1);
        for (int round = 0; round < 20000; round++) {
            int needs = 1 + random.nextInt(5);
            int stacks = 1 + random.nextInt(4);
            boolean[][] fits = new boolean[needs][stacks];
            int[] amounts = new int[stacks];
            for (int s = 0; s < stacks; s++) {
                amounts[s] = random.nextInt(3);
                for (int i = 0; i < needs; i++) {
                    fits[i][s] = random.nextBoolean();
                }
            }
            int[] used = Craft.pay(fits, amounts);
            check((used != null) == possible(fits, amounts.clone(), 0), "same answer " + round);
            if (used != null) {
                int total = 0;
                for (int s = 0; s < stacks; s++) {
                    check(used[s] <= amounts[s], "never more than held " + round);
                    total += used[s];
                }
                check(total == needs, "exactly the recipe " + round);
            }
        }
    }

    private static boolean possible(boolean[][] fits, int[] left, int i) {
        if (i == fits.length) {
            return true;
        }
        for (int s = 0; s < left.length; s++) {
            if (fits[i][s] && left[s] > 0) {
                left[s]--;
                boolean ok = possible(fits, left, i + 1);
                left[s]++;
                if (ok) {
                    return true;
                }
            }
        }
        return false;
    }
}
