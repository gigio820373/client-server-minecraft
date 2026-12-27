package dev.cairn.admin;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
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
    public boolean wasUsed(int x, int y, int z) {
        return false;
    }

    @Override
    public String identity(String world) {
        return "finto";
    }

    @Override
    public void set(int x, int y, int z, String state) {
        land.put(List.of(x, y, z), state);
    }

    private static List<Edits.Change> fill(Operations.Call call) {
        JsonArray from = call.args().getAsJsonArray("from");
        JsonArray to = call.args().getAsJsonArray("to");
        List<Edits.Change> all = new ArrayList<>();
        for (int x = from.get(0).getAsInt(); x <= to.get(0).getAsInt(); x++) {
            for (int y = from.get(1).getAsInt(); y <= to.get(1).getAsInt(); y++) {
                for (int z = from.get(2).getAsInt(); z <= to.get(2).getAsInt(); z++) {
                    all.add(new Edits.Change(x, y, z, call.text("state"), null, false));
                }
            }
        }
        return all;
    }

    public static void main(String[] args) throws InterruptedException {
        Path folder = Path.of(args[0]);
        Stub stub = new Stub();
        Edits edits = new Edits(folder.resolve("edits"), stub);
        List<Edits.Change> uploaded = new ArrayList<>();
        Operations all = new Operations();
        all.add("server.status", Permission.SERVER_READ, call -> JsonParser.parseString("""
                {"minecraft":"1.21.11","server":"Paper","plugin":"1.0.0","uptimeSeconds":3725,"tps":[19.98,20,20],"mspt":4.21,
                 "memoryUsedMb":812,"memoryMaxMb":2048,"players":2,"maxPlayers":20,"onlineMode":true}"""));
        all.add("worlds.list", Permission.WORLDS_READ, call -> JsonParser.parseString("""
                [{"name":"world","environment":"normal","time":6000,"weather":"clear","difficulty":"easy","spawn":[0,64,0],
                  "border":{"size":59999968,"x":0,"z":0},"minY":-64,"maxY":319,"loadedChunks":441,"players":2,"main":true}]"""));
        all.add("world.set", Permission.WORLDS_WRITE, call -> new JsonObject());
        all.add("world.rules", Permission.WORLDS_READ, call -> JsonParser.parseString("""
                {"doDaylightCycle":true,"keepInventory":false,"randomTickSpeed":3}"""));
        all.add("players.list", Permission.PLAYERS_READ, call -> JsonParser.parseString("""
                [{"id":"00000000-0000-0000-0000-000000000001","name":"Gigi","world":"world","position":[12.5,64,-8.2],
                  "gamemode":"survival","health":18,"food":20,"ping":32,"operator":true},
                 {"id":"00000000-0000-0000-0000-000000000002","name":"Marta","world":"world","position":[100,70,40],
                  "gamemode":"creative","health":20,"food":20,"ping":48,"operator":false}]"""));
        all.add("player.teleport", Permission.PLAYERS_WRITE, call -> new JsonObject());
        all.add("access.list", Permission.PLAYERS_READ, call -> JsonParser.parseString("""
                {"whitelistOn":true,"whitelist":["Gigi","Marta"],"operators":["Gigi"]}"""));
        all.add("access.set", Permission.PLAYERS_WRITE, call -> new JsonObject());
        all.add("edits.list", Permission.BLOCKS_READ, call -> edits.list());
        all.addSlow("blocks.preview", Permission.BLOCKS_READ, call -> edits.preview("world", fill(call), false, call).json());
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
            List<Edits.Change> changes = call.args().has("uploadId") ? new ArrayList<>(uploaded) : fill(call);
            uploaded.clear();
            Edits.sort(changes);
            return edits.apply(call.text("world"), changes, false, call).json();
        });
        all.addSlow("blocks.undo", Permission.BLOCKS_WRITE, call -> edits.undo(call.text("editId"), call).json());
        try (Gate gate = new Gate(folder, all, () -> {
            JsonObject about = new JsonObject();
            about.addProperty("minecraft", "1.21.11");
            about.addProperty("server", "Paper");
            about.addProperty("plugin", "finto");
            return about;
        })) {
            gate.start();
            System.out.println("ready");
            Thread.sleep(600_000);
        }
    }
}
