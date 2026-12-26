package dev.cairn.bridge;

/** Which stack pays for which ingredient of a recipe. No server classes: tested on its own. */
final class Craft {
    private Craft() {}

    /**
     * {@code fits[i][s]} says that stack s can be ingredient i, {@code amounts[s]} how many it holds.
     * Returns how many to take from each stack, or null if the recipe cannot be made. When one stack
     * suits several ingredients, earlier choices are revisited, so a possible recipe is never missed.
     */
    static int[] pay(boolean[][] fits, int[] amounts) {
        int[] paidBy = new int[fits.length];
        java.util.Arrays.fill(paidBy, -1);
        int[] used = new int[amounts.length];
        for (int i = 0; i < fits.length; i++) {
            if (!place(i, fits, amounts, used, paidBy, new boolean[amounts.length])) {
                return null;
            }
        }
        return used;
    }

    private static boolean place(int i, boolean[][] fits, int[] amounts, int[] used, int[] paidBy, boolean[] tried) {
        for (int s = 0; s < amounts.length; s++) {
            if (!fits[i][s] || tried[s]) {
                continue;
            }
            tried[s] = true;
            if (used[s] < amounts[s]) {
                used[s]++;
                paidBy[i] = s;
                return true;
            }
            // Full: see whether someone using it can be paid from elsewhere.
            for (int other = 0; other < paidBy.length; other++) {
                if (other != i && paidBy[other] == s && place(other, fits, amounts, used, paidBy, tried)) {
                    // It left s and was counted elsewhere: s keeps the same count, now for i.
                    paidBy[i] = s;
                    return true;
                }
            }
        }
        return false;
    }
}
