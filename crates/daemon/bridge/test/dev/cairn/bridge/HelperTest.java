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
        System.out.println("OK: " + checks + " checks");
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
