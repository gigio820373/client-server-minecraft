package dev.cairn.admin;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.Callable;

/**
 * The plugin's own protocol and edits over land that exists only in memory, for
 * the engine's tests: no Minecraft. The argument is the plugin's folder.
 */
final class Stub implements Edits.Ticks, Edits.Blocks {
    private final Map<List<Integer>, String> land = new HashMap<>();

    @Override
    public synchronized <T> T run(Callable<T> work, long deadline) throws Exception {
        Thread.sleep(20);
        return work.call();
    }

    @Override
    public void load(String world, int x, int z) {}

    @Override
    public void release() {}

    @Override
    public Edits.Blocks blocks(String world) {
        return this;
    }

    @Override
    public String get(int x, int y, int z) {
        return land.getOrDefault(List.of(x, y, z), "minecraft:air");
    }

    @Override
    public boolean holdsContent(int x, int y, int z) {
        return get(x, y, z).startsWith("minecraft:chest");
    }

    @Override
    public void set(int x, int y, int z, String state) {
        land.put(List.of(x, y, z), state);
    }

    public static void main(String[] args) throws InterruptedException {
        Path folder = Path.of(args[0]);
        Stub stub = new Stub();
        Edits edits = new Edits(folder.resolve("edits"), stub);
        List<Edits.Change> uploaded = new ArrayList<>();
        Operations all = new Operations();
        all.add("server.status", Permission.SERVER_READ, call -> new JsonPrimitive("acceso"));
        all.add("settings.set", Permission.SETTINGS_WRITE, call -> new JsonPrimitive(call.text("value")));
        all.add("inventory.set", Permission.INVENTORIES_WRITE, call -> new JsonPrimitive("mai"));
        all.add("block.get", Permission.BLOCKS_READ, call -> new JsonPrimitive(stub.get(call.whole("x", 0, 99), 64, 0)));
        all.add("blocks.upload", Permission.BLOCKS_WRITE, call -> {
            JsonArray palette = call.args().getAsJsonArray("palette");
            JsonArray n = call.args().getAsJsonArray("blocks");
            for (int i = 0; i < n.size(); i += 4) {
                String state = palette.get(n.get(i + 3).getAsInt()).getAsString();
                uploaded.add(new Edits.Change(n.get(i).getAsInt(), n.get(i + 1).getAsInt(), n.get(i + 2).getAsInt(), state, null, false));
            }
            JsonObject json = new JsonObject();
            json.addProperty("uploadId", "uno");
            return json;
        });
        all.addSlow("blocks.apply", Permission.BLOCKS_WRITE, call -> {
            Edits.sort(uploaded);
            return edits.apply(call.text("world"), uploaded, false, call).json();
        });
        all.addSlow("blocks.undo", Permission.BLOCKS_WRITE, call -> edits.undo(call.text("editId"), call).json());
        try (Gate gate = new Gate(folder, all, JsonObject::new)) {
            gate.start();
            System.out.println("ready");
            Thread.sleep(120_000);
        }
    }
}
