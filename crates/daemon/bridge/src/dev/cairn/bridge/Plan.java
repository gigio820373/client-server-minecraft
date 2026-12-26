package dev.cairn.bridge;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;
import java.util.Set;

/** The jobs waiting their turn. No server classes here, so that it can be tested on its own. */
final class Plan {
    /** One job: {@code amount} 0 means "until there is nothing left", {@code item} is only for "crea". */
    record Step(String job, int amount, String item) {
        String text() {
            return job + (item.isEmpty() ? "" : " " + item) + (amount > 0 ? " " + amount : "");
        }
    }

    static final int ROOM = 10;
    /** Jobs that come to an end, so that something can follow them. */
    static final Set<String> JOBS = Set.of("orto", "legna", "miniera", "animali", "raccogli", "pesca", "cucina",
            "torce", "cassa", "prendi", "torna", "crea", "pietra", "sabbia", "ghiaia", "argilla", "canne",
            "foglie", "recupera");

    private final Deque<Step> steps = new ArrayDeque<>();

    private static final java.util.Map<String, String> SAME = java.util.Map.of(
            "coltiva", "orto", "deposito", "cassa", "deposita", "cassa", "craft", "crea", "consegna", "dammi");

    /** The other names of a command, and "raccogli legna" for "legna". */
    static String[] normalize(String[] words) {
        String[] out = words.clone();
        if (out.length > 1 && out[0].equalsIgnoreCase("raccogli") && JOBS.contains(out[1].toLowerCase(java.util.Locale.ROOT))) {
            out = java.util.Arrays.copyOfRange(out, 1, out.length);
        }
        if (out.length > 0) {
            out[0] = SAME.getOrDefault(out[0].toLowerCase(java.util.Locale.ROOT), out[0]);
        }
        return out;
    }

    /** Reads "legna 64" or "crea torcia 32"; null if it is not a job with an end. */
    static Step read(String text) {
        String[] words = normalize(text.trim().toLowerCase(java.util.Locale.ROOT).split("\\s+"));
        if (!JOBS.contains(words[0])) {
            return null;
        }
        boolean crafting = words[0].equals("crea");
        int expected = crafting ? 2 : 1;
        if (words.length < expected || words.length > expected + 1) {
            return null;
        }
        String item = crafting ? words[1] : "";
        if (!item.matches("[a-z0-9_:]{0,40}")) {
            return null;
        }
        int amount = 0;
        if (words.length == expected + 1) {
            if (!words[expected].matches("[0-9]{1,4}")) {
                return null;
            }
            amount = Math.min(Integer.parseInt(words[expected]), 2304);
            if (amount == 0) {
                return null;
            }
        }
        return new Step(words[0], amount, item);
    }

    boolean add(Step step) {
        return steps.size() < ROOM && steps.add(step);
    }

    /** Puts a job back in front: it was interrupted. */
    void first(Step step) {
        steps.addFirst(step);
    }

    Step next() {
        return steps.poll();
    }

    void clear() {
        steps.clear();
    }

    boolean isEmpty() {
        return steps.isEmpty();
    }

    List<String> texts() {
        List<String> texts = new ArrayList<>();
        steps.forEach(step -> texts.add(step.text()));
        return texts;
    }

    /** Whatever is not a valid job is dropped. */
    void load(List<String> texts) {
        steps.clear();
        for (String text : texts) {
            Step step = read(text);
            if (step != null) {
                add(step);
            }
        }
    }
}
