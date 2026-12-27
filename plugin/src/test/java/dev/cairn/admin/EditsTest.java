package dev.cairn.admin;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.google.gson.JsonObject;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.Callable;
import java.util.function.BooleanSupplier;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class EditsTest {
    private static final String STONE = "minecraft:stone";
    private static final String STAIRS = "minecraft:oak_stairs[facing=north]";

    @TempDir
    Path folder;

    /** Land from chunk 0 to 3; stone wherever nothing else was put. */
    private static class Land implements Edits.Ticks, Edits.Blocks {
        final Map<List<Integer>, String> put = new HashMap<>();
        final List<Integer> steps = new ArrayList<>();
        int loaded = Integer.MIN_VALUE;
        int inTick;
        int releases;
        String identity = "uno";
        final java.util.Set<List<Integer>> used = new java.util.HashSet<>();

        @Override
        public <T> T run(Callable<T> work, long deadline) throws Exception {
            inTick = 0;
            T result = work.call();
            steps.add(inTick);
            return result;
        }

        @Override
        public void load(String world, int x, int z) {
            loaded = x;
        }

        @Override
        public void release() {
            releases++;
        }

        @Override
        public Edits.Blocks blocks(String world) {
            return this;
        }

        @Override
        public String get(int x, int y, int z) {
            assertEquals(loaded, x >> 4, "a chunk that was not loaded");
            return x < 0 || x > 63 ? null : put.getOrDefault(List.of(x, y, z), STONE);
        }

        @Override
        public boolean holdsContent(int x, int y, int z) {
            return get(x, y, z).startsWith("minecraft:chest");
        }

        @Override
        public boolean wasUsed(int x, int y, int z) {
            return used.contains(List.of(x, y, z));
        }

        @Override
        public String identity(String world) {
            return identity;
        }

        @Override
        public void set(int x, int y, int z, String state) {
            inTick++;
            put.put(List.of(x, y, z), state);
        }
    }

    private static Operations.Call call(BooleanSupplier cancelled) {
        return new Operations.Call(new JsonObject(), cancelled, (done, total) -> {}, Long.MAX_VALUE);
    }

    private static final Operations.Call CALL = call(() -> false);

    private static List<Edits.Change> row(int from, int to, String state, String only) {
        List<Edits.Change> all = new ArrayList<>();
        for (int x = from; x <= to; x++) {
            all.add(new Edits.Change(x, 0, 0, state, only, false));
        }
        Edits.sort(all);
        return all;
    }

    @Test
    void anEditCanBeUndoneAndSparesWhatPlayersDid() throws Exception {
        Land land = new Land();
        land.put.put(List.of(5, 0, 0), "minecraft:chest[facing=north]");
        Edits edits = new Edits(folder, land);
        // The preview counts as the edit does: the chest stays.
        assertEquals(63, edits.preview("w", row(0, 63, STAIRS, null), false, CALL).changed());
        assertEquals(64, edits.preview("w", row(0, 63, STAIRS, null), true, CALL).changed());
        assertEquals(1, land.put.size(), "a preview changed something");

        Edits.Outcome done = edits.apply("w", row(-2, 63, STAIRS, null), false, CALL);
        assertEquals(List.of(63L, 1L, 2L), List.of(done.changed(), done.kept(), done.missing()));
        assertEquals("minecraft:chest[facing=north]", land.put.get(List.of(5, 0, 0)));

        // Somebody builds over it, and turns a stair the other way.
        land.put.put(List.of(1, 0, 0), "minecraft:glass");
        land.put.put(List.of(2, 0, 0), "minecraft:oak_stairs[facing=south]");
        Edits.Outcome undone = edits.undo(done.id(), CALL);
        assertEquals(61, undone.changed());
        assertEquals("minecraft:glass", land.put.get(List.of(1, 0, 0)));
        assertEquals("minecraft:oak_stairs[facing=south]", land.put.get(List.of(2, 0, 0)));
        assertEquals(STONE, land.put.get(List.of(3, 0, 0)));
        // Undoing is an edit too.
        assertEquals(61, edits.undo(undone.id(), CALL).changed());
        assertEquals(STAIRS, land.put.get(List.of(3, 0, 0)));
        // What could not go back is still remembered: once the glass is gone too, it can.
        land.put.put(List.of(1, 0, 0), STAIRS);
        land.put.put(List.of(2, 0, 0), STAIRS);
        assertEquals(63, edits.undo(done.id(), CALL).changed());
        assertThrows(Fail.class, () -> edits.undo(done.id(), CALL));
        assertEquals(6, land.releases);
    }

    @Test
    void anotherWorldWithTheSameNameIsSafe() throws Exception {
        Land land = new Land();
        Edits edits = new Edits(folder, land);
        String id = edits.apply("w", row(0, 9, "minecraft:air", null), false, CALL).id();
        JsonObject listed = edits.list().get(0).getAsJsonObject();
        assertEquals("w", listed.get("world").getAsString());
        assertEquals(10, listed.get("blocks").getAsLong());
        land.identity = "due";
        assertEquals(0, edits.list().size());
        assertEquals(Fail.Code.CONFLICT, assertThrows(Fail.class, () -> edits.undo(id, CALL)).code);
        land.identity = "uno";
        assertEquals(10, edits.undo(id, CALL).changed());
    }

    @Test
    void editsOneOverTheOtherComeBackInAnyOrder() throws Exception {
        Land land = new Land();
        Edits edits = new Edits(folder, land);
        String first = edits.apply("w", row(0, 9, "minecraft:dirt", null), false, CALL).id();
        String second = edits.apply("w", row(0, 9, "minecraft:glass", null), false, CALL).id();
        assertEquals(0, edits.undo(first, CALL).changed());
        edits.undo(second, CALL);
        assertEquals(10, edits.undo(first, CALL).changed());
        assertTrue(land.put.values().stream().allMatch(STONE::equals));
    }

    @Test
    void chestsAnEditPlacedGoUnlessSomebodyUsedThem() throws Exception {
        Land land = new Land();
        Edits edits = new Edits(folder, land);
        String id = edits.apply("w", row(0, 1, "minecraft:chest[facing=north]", null), false, CALL).id();
        land.used.add(List.of(1, 0, 0));
        Edits.Outcome undone = edits.undo(id, CALL);
        assertEquals(List.of(1L, 1L), List.of(undone.changed(), undone.kept()));
        assertEquals(STONE, land.put.get(List.of(0, 0, 0)));
        assertEquals("minecraft:chest[facing=north]", land.put.get(List.of(1, 0, 0)));
    }

    @Test
    void aServerThatStallsHalfwaySaysWhatWasDone() throws Exception {
        Land land = new Land() {
            @Override
            public void load(String world, int x, int z) {
                if (x == 2) {
                    throw new Fail(Fail.Code.TIMEOUT, "lento");
                }
                super.load(world, x, z);
            }
        };
        Edits edits = new Edits(folder, land);
        Fail partial = assertThrows(Fail.class, () -> edits.apply("w", row(0, 63, STAIRS, null), false, CALL));
        assertEquals(Fail.Code.PARTIAL, partial.code);
        assertTrue(partial.getMessage().contains("dopo 32 blocchi"), partial.getMessage());
        assertEquals(32, edits.list().get(0).getAsJsonObject().get("blocks").getAsLong());
        // Nothing done, nothing listed.
        assertThrows(Fail.class, () -> edits.apply("w", row(32, 40, STAIRS, null), false, CALL));
        assertEquals(1, edits.list().size());
    }

    @Test
    void onlyTheChosenBlocksChange() throws Exception {
        Land land = new Land();
        land.put.put(List.of(1, 0, 0), STAIRS);
        land.put.put(List.of(2, 0, 0), "minecraft:oak_stairs[facing=south]");
        Edits edits = new Edits(folder, land);
        assertEquals(1, edits.preview("w", row(0, 9, "minecraft:dirt", STAIRS), false, CALL).changed());
        assertEquals(2, edits.preview("w", row(0, 9, "minecraft:dirt", "minecraft:oak_stairs"), false, CALL).changed());
        assertEquals(0, edits.preview("w", row(0, 9, "minecraft:dirt", "minecraft:oak"), false, CALL).changed());
    }

    @Test
    void theSamePlaceTwiceGoesBackToTheBeginning() throws Exception {
        Land land = new Land();
        Edits edits = new Edits(folder, land);
        List<Edits.Change> twice = new ArrayList<>(row(0, 0, "minecraft:dirt", null));
        // Far enough apart to fall into two steps.
        twice.addAll(row(1, 1, STAIRS, null));
        twice.addAll(row(16, 16, STAIRS, null));
        twice.addAll(row(0, 0, "minecraft:glass", null));
        String id = edits.apply("w", twice, false, CALL).id();
        assertEquals("minecraft:glass", land.put.get(List.of(0, 0, 0)));
        edits.undo(id, CALL);
        assertEquals(STONE, land.put.get(List.of(0, 0, 0)));
    }

    @Test
    void noTickDoesTooMuchAndACancelIsUndoable() throws Exception {
        Land land = new Land();
        Edits edits = new Edits(folder, land);
        List<Edits.Change> cube = new ArrayList<>();
        for (int x = 0; x < 48; x++) {
            for (int y = 0; y < 16; y++) {
                for (int z = 0; z < 16; z++) {
                    cube.add(new Edits.Change(x, y, z, "minecraft:dirt", null, false));
                }
            }
        }
        Edits.sort(cube);
        int[] looks = {0};
        Fail stopped = assertThrows(Fail.class, () -> edits.apply("w", cube, false, call(() -> ++looks[0] > 3)));
        assertEquals(Fail.Code.CANCELLED, stopped.code);
        assertTrue(land.steps.stream().allMatch(n -> n <= Edits.PER_TICK), land.steps.toString());
        assertTrue(land.put.size() > 0 && land.put.size() < cube.size());
        String id = edits.list().get(0).getAsJsonObject().get("editId").getAsString();
        assertTrue(stopped.getMessage().contains(id));
        edits.undo(id, CALL);
        assertTrue(land.put.values().stream().allMatch(STONE::equals));
    }

    @Test
    void namesFromOutsideStayInTheFolder() {
        Edits edits = new Edits(folder, new Land());
        for (String bad : List.of("../../server", "", "00000000-0000-0000-0000-000000000000")) {
            assertEquals(Fail.Code.NOT_FOUND, assertThrows(Fail.class, () -> edits.undo(bad, CALL)).code);
        }
    }
}
