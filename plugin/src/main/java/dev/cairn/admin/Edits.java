package dev.cairn.admin;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.Callable;
import java.util.stream.Stream;
import java.util.zip.GZIPInputStream;
import java.util.zip.GZIPOutputStream;

/**
 * Changes of many blocks, a little at a time, that can be undone. What was
 * there is on the disk before the first block of each step changes.
 */
final class Edits {
    static final int MAX_BLOCKS = 500_000;
    static final int PER_TICK = 2_000;
    static final long TICK_BUDGET_NS = 5_000_000;
    private static final int KEPT = 20;
    /** First number of every file: others are not read. */
    private static final int FORMAT = 0xCA1E0002;

    /** The blocks of one world. Only used inside {@link Ticks#run}. */
    interface Blocks {
        /** The block's full state, or null where the land does not exist yet. */
        String get(int x, int y, int z);

        /** Whether replacing it would lose something, such as what a chest holds. */
        boolean holdsContent(int x, int y, int z);

        /** Like {@link #holdsContent}, for a block an edit put there: false while nobody has used it. */
        boolean wasUsed(int x, int y, int z);

        void set(int x, int y, int z, String state);
    }

    /** The server's own thread, one tick at a time. */
    interface Ticks {
        <T> T run(Callable<T> work, long deadline) throws Exception;

        /** Has the chunk ready, without making new land. */
        void load(String world, int chunkX, int chunkZ) throws Exception;

        /** The chunk loaded last is no longer needed. */
        void release();

        Blocks blocks(String world);

        /** Tells this world from another that has, or had, the same name. */
        String identity(String world) throws Exception;
    }

    /**
     * One block to change, with a full state as the server writes it. `only`
     * limits it to blocks of that kind, or of exactly that state if `exact`.
     */
    record Change(int x, int y, int z, String state, String only, boolean exact) {
        boolean wants(String now) {
            return only == null || (exact ? only.equals(now) : matches(only, now));
        }
    }

    /** `other`, part of `same`, counts the blocks that are neither as wanted nor as expected. */
    record Outcome(String id, long changed, long same, long kept, long missing, long other) {
        JsonObject json() {
            JsonObject json = new JsonObject();
            json.addProperty("editId", id);
            json.addProperty("changed", changed);
            json.addProperty("same", same);
            json.addProperty("keptContainers", kept);
            json.addProperty("missing", missing);
            return json;
        }
    }

    private record Was(int x, int y, int z, String before, String after) {}

    private record Header(String world, String identity) {}

    /** What to do with blocks that hold something. */
    private enum Containers {
        KEEP,
        REPLACE,
        /** Undoing: only the ones players have used are kept. */
        KEEP_USED
    }

    private final Path folder;
    private final Ticks ticks;

    Edits(Path folder, Ticks ticks) {
        this.folder = folder;
        this.ticks = ticks;
    }

    /** Same order for every edit, chunk by chunk, so that each loads only once. */
    static void sort(List<Change> changes) {
        changes.sort(java.util.Comparator.<Change>comparingInt(c -> c.x() >> 4)
                .thenComparingInt(c -> c.z() >> 4)
                .thenComparingInt(Change::y)
                .thenComparingInt(Change::x)
                .thenComparingInt(Change::z));
    }

    /** Counts what would change, without changing it. */
    Outcome preview(String world, List<Change> changes, boolean replaceContainers, Operations.Call call) throws Exception {
        long[] counts = new long[5];
        walk(world, changes, replaceContainers ? Containers.REPLACE : Containers.KEEP, null, call, counts);
        return outcome("", counts);
    }

    private static Outcome outcome(String id, long[] counts) {
        return new Outcome(id, counts[0], counts[1], counts[2], counts[3], counts[4]);
    }

    Outcome apply(String world, List<Change> changes, boolean replaceContainers, Operations.Call call) throws Exception {
        return change(world, changes, replaceContainers ? Containers.REPLACE : Containers.KEEP, false, call);
    }

    private Outcome change(String world, List<Change> changes, Containers containers, boolean undo, Operations.Call call)
            throws Exception {
        String id = UUID.randomUUID().toString();
        String identity = ticks.identity(world);
        Files.createDirectories(folder);
        Path file = folder.resolve(id + ".edit");
        long[] counts = new long[5];
        try (DataOutputStream log = new DataOutputStream(
                new BufferedOutputStream(new GZIPOutputStream(Files.newOutputStream(file), 8192, true)))) {
            log.writeInt(FORMAT);
            log.writeUTF(world);
            log.writeUTF(identity);
            walk(world, changes, containers, log, call, counts);
        } catch (Exception e) {
            if (counts[0] == 0) {
                Files.deleteIfExists(file);
                throw e;
            }
            // Whatever stopped it, what was done stays undoable, and is said.
            summarise(id, world, identity, counts[0], undo);
            Fail.Code code = e instanceof Fail fail ? fail.code : Fail.Code.INTERNAL;
            String why = code == Fail.Code.CANCELLED ? "annullato" : "interrotto (" + e.getMessage() + ")";
            throw new Fail(
                    code == Fail.Code.CANCELLED ? code : Fail.Code.PARTIAL,
                    why + " dopo " + counts[0] + " blocchi: la parte già fatta si può disfare (" + id + ")");
        }
        if (counts[0] == 0) {
            Files.deleteIfExists(file);
        } else {
            summarise(id, world, identity, counts[0], undo);
        }
        forgetOld();
        return outcome(id, counts);
    }

    /** Beside the edit, so that listing does not read every block of it. */
    private void summarise(String id, String world, String identity, long blocks, boolean undo) throws IOException {
        JsonObject json = new JsonObject();
        json.addProperty("world", world);
        json.addProperty("identity", identity);
        json.addProperty("blocks", blocks);
        json.addProperty("undo", undo);
        Files.writeString(folder.resolve(id + ".json"), json.toString());
    }

    private void walk(
            String world, List<Change> changes, Containers containers, DataOutputStream log, Operations.Call call, long[] counts)
            throws Exception {
        if (changes.size() > MAX_BLOCKS) {
            throw new Fail(Fail.Code.TOO_LARGE, "al massimo " + MAX_BLOCKS + " blocchi per volta");
        }
        try {
            walkSteps(world, changes, containers, log, call, counts);
        } finally {
            ticks.release();
        }
    }

    private void walkSteps(
            String world, List<Change> changes, Containers containers, DataOutputStream log, Operations.Call call, long[] counts)
            throws Exception {
        int at = 0;
        while (at < changes.size()) {
            call.check();
            Change first = changes.get(at);
            ticks.load(world, first.x() >> 4, first.z() >> 4);
            int start = at;
            // One chunk at most per step: its neighbours may not be loaded.
            int end = start;
            while (end < changes.size()
                    && end - start < PER_TICK
                    && changes.get(end).x() >> 4 == first.x() >> 4
                    && changes.get(end).z() >> 4 == first.z() >> 4) {
                end++;
            }
            List<Change> step = changes.subList(start, end);
            at = start + ticks.run(() -> step(world, step, containers, log, counts), call.deadline());
            call.progress().accept((long) at, (long) changes.size());
        }
    }

    /** Runs inside one tick; returns how many entries it got through. */
    private int step(String world, List<Change> step, Containers containers, DataOutputStream log, long[] counts)
            throws IOException {
        Blocks blocks = ticks.blocks(world);
        long until = System.nanoTime() + TICK_BUDGET_NS;
        List<Was> ready = new ArrayList<>();
        int read = 0;
        for (Change change : step) {
            // Half of the time to look, the other half to change.
            if (read > 0 && System.nanoTime() > until - TICK_BUDGET_NS / 2) {
                break;
            }
            read++;
            String before = blocks.get(change.x(), change.y(), change.z());
            if (before == null) {
                counts[3]++;
            } else if (before.equals(change.state())) {
                counts[1]++;
            } else if (!change.wants(before)) {
                counts[1]++;
                counts[4]++;
            } else if (isKept(blocks, change, containers)) {
                counts[2]++;
            } else {
                ready.add(new Was(change.x(), change.y(), change.z(), before, change.state()));
            }
        }
        if (log == null) {
            counts[0] += ready.size();
            return read;
        }
        for (Was was : ready) {
            write(log, was);
        }
        log.flush();
        for (Was was : ready) {
            blocks.set(was.x(), was.y(), was.z(), was.after());
            counts[0]++;
        }
        return read;
    }

    private static boolean isKept(Blocks blocks, Change change, Containers containers) {
        return switch (containers) {
            case REPLACE -> false;
            case KEEP -> blocks.holdsContent(change.x(), change.y(), change.z());
            case KEEP_USED -> blocks.wasUsed(change.x(), change.y(), change.z());
        };
    }

    /** `minecraft:oak_log` matches every orientation; with brackets, only that one. */
    static boolean matches(String wanted, String state) {
        return wanted.indexOf('[') >= 0 ? wanted.equals(state) : wanted.equals(state.split("\\[", 2)[0]);
    }

    /** Puts back what was there, except where somebody has built since. */
    Outcome undo(String id, Operations.Call call) throws Exception {
        Path file = file(id);
        List<Was> all = new ArrayList<>();
        Header header = read(file, all);
        String world = header.world();
        if (!ticks.identity(world).equals(header.identity())) {
            throw new Fail(Fail.Code.CONFLICT, "questa modifica è di un altro mondo, che ora non è in uso");
        }
        Map<Long, Was> places = new HashMap<>();
        for (Was was : all) {
            // The same place twice in one edit: from the oldest state to the newest.
            places.merge(key(was), was, (a, b) -> new Was(a.x(), a.y(), a.z(), a.before(), b.after()));
        }
        List<Change> back = new ArrayList<>();
        for (Was was : places.values()) {
            back.add(new Change(was.x(), was.y(), was.z(), was.before(), was.after(), true));
        }
        sort(back);
        Outcome outcome = change(world, back, Containers.KEEP_USED, true, call);
        if (outcome.other() + outcome.kept() + outcome.missing() == 0) {
            forget(file);
        }
        // Otherwise it stays: a later edit over it may still be undone first.
        return outcome;
    }

    private static long key(Was was) {
        return (was.x() & 0x3FFFFFFL) << 38 | (was.z() & 0x3FFFFFFL) << 12 | was.y() & 0xFFFL;
    }

    private Path file(String id) {
        // Only names this class made: the id comes from outside.
        if (!id.matches("[0-9a-f-]{36}") || !Files.isRegularFile(folder.resolve(id + ".edit"))) {
            throw new Fail(Fail.Code.NOT_FOUND, "questa modifica non si può più disfare");
        }
        return folder.resolve(id + ".edit");
    }

    private static void write(DataOutputStream log, Was was) throws IOException {
        log.writeInt(was.x());
        log.writeInt(was.y());
        log.writeInt(was.z());
        log.writeUTF(was.before());
        log.writeUTF(was.after());
    }

    /** Reads as much as reached the disk: a crash may have cut the end. */
    private static Header read(Path file, List<Was> into) throws IOException {
        try (DataInputStream log =
                new DataInputStream(new BufferedInputStream(new GZIPInputStream(Files.newInputStream(file))))) {
            if (log.readInt() != FORMAT) {
                throw new Fail(Fail.Code.NOT_FOUND, "questa modifica non si può più disfare");
            }
            Header header = new Header(log.readUTF(), log.readUTF());
            try {
                while (true) {
                    into.add(new Was(log.readInt(), log.readInt(), log.readInt(), log.readUTF(), log.readUTF()));
                }
            } catch (EOFException end) {
                return header;
            }
        }
    }

    /** Those of the worlds in use now: the others would not go back where they were. */
    JsonArray list() throws Exception {
        JsonArray all = new JsonArray();
        for (Path file : newestFirst()) {
            String name = file.getFileName().toString();
            String id = name.substring(0, name.length() - 5);
            Path summary = folder.resolve(id + ".json");
            if (!Files.isRegularFile(summary)) {
                // Cut short by a crash: the blocks are there, the count is not.
                Header header = read(file, new ArrayList<>());
                summarise(id, header.world(), header.identity(), 0, false);
            }
            JsonObject json = JsonParser.parseString(Files.readString(summary)).getAsJsonObject();
            boolean here;
            try {
                here = ticks.identity(json.get("world").getAsString()).equals(json.get("identity").getAsString());
            } catch (Fail notLoaded) {
                here = false;
            }
            if (!here) {
                continue;
            }
            json.remove("identity");
            json.addProperty("editId", id);
            json.addProperty("at", Files.getLastModifiedTime(file).toMillis() / 1000);
            all.add(json);
        }
        return all;
    }

    private void forget(Path file) throws IOException {
        Files.deleteIfExists(file);
        Files.deleteIfExists(Path.of(file.toString().replaceFirst("\\.edit$", ".json")));
    }

    private List<Path> newestFirst() throws IOException {
        if (!Files.isDirectory(folder)) {
            return List.of();
        }
        Map<Path, Long> times = new HashMap<>();
        try (Stream<Path> files = Files.list(folder)) {
            for (Path file : files.filter(f -> f.toString().endsWith(".edit")).toList()) {
                times.put(file, Files.getLastModifiedTime(file).toMillis());
            }
        }
        return times.keySet().stream().sorted((a, b) -> Long.compare(times.get(b), times.get(a))).toList();
    }

    private void forgetOld() throws IOException {
        for (Path file : newestFirst().stream().skip(KEPT).toList()) {
            forget(file);
        }
    }
}
