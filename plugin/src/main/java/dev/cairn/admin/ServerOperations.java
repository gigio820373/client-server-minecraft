package dev.cairn.admin;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.Callable;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.locks.ReentrantLock;
import net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer;
import org.bukkit.Bukkit;
import org.bukkit.Difficulty;
import org.bukkit.GameMode;
import org.bukkit.GameRule;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.OfflinePlayer;
import org.bukkit.World;
import org.bukkit.WorldBorder;
import org.bukkit.WorldCreator;
import org.bukkit.entity.Entity;
import org.bukkit.entity.Player;
import org.bukkit.entity.Tameable;
import org.bukkit.inventory.ItemStack;
import org.bukkit.util.BoundingBox;

/** The operations, on Paper's API. Everything that touches the game runs in a tick. */
final class ServerOperations {
    static final int MAX_READ = 32_768;
    static final int MAX_ENTITIES = 1_000;
    private static final int LIMIT = 29_999_984;
    private static final long UPLOAD_LIFE_MS = 10 * 60_000;

    private record Upload(List<Edits.Change> blocks, long at) {}

    private final ServerTicks ticks;
    private final Edits edits;
    private final long started = System.currentTimeMillis();
    private final ReentrantLock editing = new ReentrantLock();
    private final Map<String, Upload> uploads = new HashMap<>();

    ServerOperations(ServerTicks ticks, Edits edits) {
        this.ticks = ticks;
        this.edits = edits;
    }

    private <T> T tick(Operations.Call call, Callable<T> work) throws Exception {
        return ticks.run(work, call.deadline());
    }

    JsonObject about() {
        JsonObject json = new JsonObject();
        json.addProperty("minecraft", Bukkit.getMinecraftVersion());
        json.addProperty("server", Bukkit.getName());
        json.addProperty("plugin", CairnAdmin.version());
        return json;
    }

    void register(Operations all) {
        all.add("server.status", Permission.SERVER_READ, call -> tick(call, this::status));
        all.add("worlds.list", Permission.WORLDS_READ, call -> tick(call, () -> {
            JsonArray worlds = new JsonArray();
            Bukkit.getWorlds().forEach(w -> worlds.add(world(w)));
            return worlds;
        }));
        all.add("world.rules", Permission.WORLDS_READ, call -> tick(call, () -> rules(ServerTicks.world(call.text("world")))));
        all.add("players.list", Permission.PLAYERS_READ, call -> tick(call, () -> {
            JsonArray players = new JsonArray();
            Bukkit.getOnlinePlayers().forEach(p -> players.add(player(p)));
            return players;
        }));
        all.add("player.inventory", Permission.INVENTORIES_READ, call -> tick(call, () -> inventory(online(call))));
        all.add("blocks.read", Permission.BLOCKS_READ, this::readBlocks);
        all.add("entities.list", Permission.ENTITIES_READ, call -> tick(call, () -> entities(call)));
        all.add("edits.list", Permission.BLOCKS_READ, call -> edits.list());

        all.add("settings.set", Permission.SETTINGS_WRITE, call -> tick(call, () -> setting(call.text("key"), call.text("value"))));
        all.add("world.set", Permission.WORLDS_WRITE, call -> tick(call, () -> setWorld(call)));
        all.add("world.rule", Permission.WORLDS_WRITE, call -> tick(call, () -> {
            World world = ServerTicks.world(call.text("world"));
            setRule(world, call.text("rule"), call.text("value"));
            return rules(world);
        }));
        all.add("world.save", Permission.WORLDS_WRITE, call -> tick(call, () -> {
            ServerTicks.world(call.text("world")).save();
            return JsonNull.INSTANCE;
        }));
        all.add("world.load", Permission.WORLDS_WRITE, call -> tick(call, () -> loadWorld(call.text("world"))));
        all.add("world.unload", Permission.WORLDS_WRITE, call -> tick(call, () -> unloadWorld(call.text("world"))));

        all.add("player.teleport", Permission.PLAYERS_WRITE, this::teleport);
        all.add("player.gamemode", Permission.PLAYERS_WRITE, call -> tick(call, () -> {
            Player player = online(call);
            player.setGameMode(choice(GameMode.class, call.text("mode")));
            return confirmed(player.getGameMode() == choice(GameMode.class, call.text("mode")), player(player));
        }));
        all.add("player.kick", Permission.PLAYERS_WRITE, call -> tick(call, () -> {
            Player player = online(call);
            String reason = call.args().has("reason") ? Session.clean(call.text("reason"), 200) : "";
            player.kick(LegacyComponentSerializer.legacySection().deserialize(reason));
            return confirmed(!player.isOnline(), JsonNull.INSTANCE);
        }));
        all.add("access.list", Permission.PLAYERS_READ, call -> tick(call, ServerOperations::access));
        all.add("access.set", Permission.PLAYERS_WRITE, call -> tick(call, () -> setAccess(call)));
        all.add("inventory.set", Permission.INVENTORIES_WRITE, call -> tick(call, () -> setSlot(call)));

        all.add("entities.remove", Permission.ENTITIES_WRITE, call -> tick(call, () -> removeEntities(call)));

        all.add("blocks.upload", Permission.BLOCKS_WRITE, call -> tick(call, () -> upload(call)));
        all.addSlow("blocks.preview", Permission.BLOCKS_READ, call -> {
            Work work = work(call);
            return alone(() -> edits.preview(work.world(), work.changes(), call.flag("replaceContainers"), call).json());
        });
        all.addSlow("blocks.apply", Permission.BLOCKS_WRITE, call -> {
            Work work = work(call);
            return alone(() -> edits.apply(work.world(), work.changes(), call.flag("replaceContainers"), call).json());
        });
        all.addSlow("blocks.undo", Permission.BLOCKS_WRITE, call -> alone(() -> edits.undo(call.text("editId"), call).json()));
    }

    // Reading

    private JsonElement status() {
        JsonObject json = about();
        json.addProperty("bukkit", Bukkit.getVersion());
        json.addProperty("uptimeSeconds", (System.currentTimeMillis() - started) / 1000);
        JsonArray tps = new JsonArray();
        for (double value : Bukkit.getTPS()) {
            tps.add(Math.round(Math.min(value, 20) * 100) / 100.0);
        }
        json.add("tps", tps);
        json.addProperty("mspt", Math.round(Bukkit.getAverageTickTime() * 100) / 100.0);
        Runtime runtime = Runtime.getRuntime();
        json.addProperty("memoryUsedMb", (runtime.totalMemory() - runtime.freeMemory()) >> 20);
        json.addProperty("memoryMaxMb", runtime.maxMemory() >> 20);
        json.addProperty("players", Bukkit.getOnlinePlayers().size());
        json.addProperty("maxPlayers", Bukkit.getMaxPlayers());
        json.addProperty("onlineMode", Bukkit.getOnlineMode());
        json.addProperty("whitelist", Bukkit.hasWhitelist());
        JsonArray worlds = new JsonArray();
        Bukkit.getWorlds().forEach(w -> worlds.add(w.getName()));
        json.add("worlds", worlds);
        return json;
    }

    private static JsonArray point(Location at) {
        JsonArray json = new JsonArray();
        json.add(Math.round(at.getX() * 100) / 100.0);
        json.add(Math.round(at.getY() * 100) / 100.0);
        json.add(Math.round(at.getZ() * 100) / 100.0);
        return json;
    }

    private static JsonObject world(World world) {
        JsonObject json = new JsonObject();
        json.addProperty("name", world.getName());
        json.addProperty("environment", world.getEnvironment().name().toLowerCase(Locale.ROOT));
        json.addProperty("time", world.getTime());
        json.addProperty("weather", world.isThundering() && world.hasStorm() ? "thunder" : world.hasStorm() ? "rain" : "clear");
        json.addProperty("difficulty", world.getDifficulty().name().toLowerCase(Locale.ROOT));
        json.addProperty("seed", Long.toString(world.getSeed()));
        json.add("spawn", point(world.getSpawnLocation()));
        WorldBorder border = world.getWorldBorder();
        JsonObject limits = new JsonObject();
        limits.addProperty("size", border.getSize());
        limits.addProperty("x", border.getCenter().getX());
        limits.addProperty("z", border.getCenter().getZ());
        json.add("border", limits);
        json.addProperty("minY", world.getMinHeight());
        json.addProperty("maxY", world.getMaxHeight() - 1);
        json.addProperty("viewDistance", world.getViewDistance());
        json.addProperty("simulationDistance", world.getSimulationDistance());
        json.addProperty("loadedChunks", world.getChunkCount());
        json.addProperty("entities", world.getEntityCount());
        json.addProperty("players", world.getPlayers().size());
        json.addProperty("main", world.equals(Bukkit.getWorlds().getFirst()));
        return json;
    }

    private static JsonObject rules(World world) {
        JsonObject json = new JsonObject();
        for (String name : world.getGameRules()) {
            GameRule<?> rule = GameRule.getByName(name);
            Object value = rule == null ? null : world.getGameRuleValue(rule);
            if (value instanceof Boolean on) {
                json.addProperty(name, on);
            } else if (value instanceof Number number) {
                json.addProperty(name, number);
            }
        }
        return json;
    }

    private static JsonObject player(Player player) {
        JsonObject json = new JsonObject();
        json.addProperty("id", player.getUniqueId().toString());
        json.addProperty("name", player.getName());
        json.addProperty("world", player.getWorld().getName());
        json.add("position", point(player.getLocation()));
        json.addProperty("gamemode", player.getGameMode().name().toLowerCase(Locale.ROOT));
        json.addProperty("health", player.getHealth());
        json.addProperty("food", player.getFoodLevel());
        json.addProperty("ping", player.getPing());
        json.addProperty("operator", player.isOp());
        return json;
    }

    private static Player online(Operations.Call call) {
        UUID id;
        try {
            // By identity, not by name: names can change hands.
            id = UUID.fromString(call.text("player"));
        } catch (IllegalArgumentException e) {
            throw new Fail(Fail.Code.BAD_REQUEST, "player deve essere un UUID");
        }
        Player player = Bukkit.getPlayer(id);
        if (player == null) {
            throw new Fail(Fail.Code.NOT_FOUND, "il giocatore non è collegato");
        }
        return player;
    }

    private static JsonObject inventory(Player player) {
        JsonArray items = new JsonArray();
        ItemStack[] contents = player.getInventory().getContents();
        for (int slot = 0; slot < contents.length; slot++) {
            ItemStack item = contents[slot];
            if (item == null || item.isEmpty()) {
                continue;
            }
            JsonObject json = new JsonObject();
            json.addProperty("slot", slot);
            json.addProperty("item", item.getType().getKey().toString());
            json.addProperty("amount", item.getAmount());
            // Enchantments and names exist: replacing the slot would lose them.
            json.addProperty("special", item.hasItemMeta());
            items.add(json);
        }
        JsonObject json = new JsonObject();
        json.addProperty("name", player.getName());
        json.addProperty("slots", contents.length);
        json.add("items", items);
        return json;
    }

    /** Two opposite corners, in order, after checking how much they hold. */
    private record Region(int[] low, int[] high) {
        static Region of(Operations.Call call, long limit) {
            int[] from = corner(call, "from");
            int[] to = corner(call, "to");
            long volume = 1;
            for (int i = 0; i < 3; i++) {
                int low = Math.min(from[i], to[i]);
                to[i] = Math.max(from[i], to[i]);
                from[i] = low;
                volume *= (long) to[i] - low + 1;
                if (volume > limit) {
                    throw new Fail(Fail.Code.TOO_LARGE, "la zona supera " + limit + " blocchi");
                }
            }
            return new Region(from, to);
        }

        BoundingBox box() {
            return new BoundingBox(low[0], low[1], low[2], high[0] + 1, high[1] + 1, high[2] + 1);
        }
    }

    private static int[] corner(Operations.Call call, String name) {
        try {
            JsonArray json = call.args().getAsJsonArray(name);
            int[] point = new int[3];
            for (int i = 0; i < 3; i++) {
                point[i] = json.get(i).getAsBigDecimal().intValueExact();
                if (Math.abs((long) point[i]) > LIMIT) {
                    throw new IllegalArgumentException();
                }
            }
            return point;
        } catch (RuntimeException e) {
            throw new Fail(Fail.Code.BAD_REQUEST, name + " deve essere [x, y, z]");
        }
    }

    /** States in order y, z, x, as pairs of palette index and count. Index 0 is land that does not exist. */
    private JsonElement readBlocks(Operations.Call call) throws Exception {
        String world = call.text("world");
        Region region = Region.of(call, MAX_READ);
        int[] low = region.low();
        int[] high = region.high();
        int width = high[0] - low[0] + 1;
        int depth = high[2] - low[2] + 1;
        int height = high[1] - low[1] + 1;
        int[] cells = new int[width * depth * height];
        Map<String, Integer> palette = new LinkedHashMap<>();
        palette.put("", 0);
        return alone(() -> {
            try {
                for (int cx = low[0] >> 4; cx <= high[0] >> 4; cx++) {
                    for (int cz = low[2] >> 4; cz <= high[2] >> 4; cz++) {
                        call.check();
                        ticks.load(world, cx, cz);
                        int chunkX = cx;
                        int chunkZ = cz;
                        tick(call, () -> {
                            Edits.Blocks blocks = ticks.blocks(world);
                            for (int x = Math.max(low[0], chunkX << 4); x <= Math.min(high[0], (chunkX << 4) + 15); x++) {
                                for (int z = Math.max(low[2], chunkZ << 4); z <= Math.min(high[2], (chunkZ << 4) + 15); z++) {
                                    for (int y = low[1]; y <= high[1]; y++) {
                                        String state = blocks.get(x, y, z);
                                        int index = palette.computeIfAbsent(state == null ? "" : state, s -> palette.size());
                                        cells[((y - low[1]) * depth + z - low[2]) * width + x - low[0]] = index;
                                    }
                                }
                            }
                            return null;
                        });
                    }
                }
            } finally {
                ticks.release();
            }
            JsonArray names = new JsonArray();
            palette.keySet().forEach(names::add);
            JsonArray runs = new JsonArray();
            for (int i = 0; i < cells.length; ) {
                int start = i;
                while (i < cells.length && cells[i] == cells[start]) {
                    i++;
                }
                runs.add(cells[start]);
                runs.add(i - start);
            }
            JsonObject json = new JsonObject();
            json.add("palette", names);
            json.add("runs", runs);
            return json;
        });
    }

    private static List<Entity> found(Operations.Call call) {
        World world = ServerTicks.world(call.text("world"));
        Region region = Region.of(call, 512L * 512 * 4096);
        // Loaded land only: looking must not make the server load more.
        return world.getNearbyEntities(region.box()).stream().filter(e -> !(e instanceof Player)).toList();
    }

    private static JsonElement entities(Operations.Call call) {
        List<Entity> all = found(call);
        JsonArray items = new JsonArray();
        for (Entity entity : all.subList(0, Math.min(all.size(), MAX_ENTITIES))) {
            JsonObject json = new JsonObject();
            json.addProperty("id", entity.getUniqueId().toString());
            json.addProperty("type", entity.getType().getKey().toString());
            json.add("position", point(entity.getLocation()));
            json.addProperty("cared", isCared(entity));
            items.add(json);
        }
        JsonObject json = new JsonObject();
        json.addProperty("total", all.size());
        json.add("entities", items);
        return json;
    }

    /** Named or tamed: somebody would miss it. */
    private static boolean isCared(Entity entity) {
        return entity.customName() != null || entity instanceof Tameable pet && pet.isTamed();
    }

    // Changing

    /** The answer of a change, only once the server shows it. */
    private static JsonElement confirmed(boolean done, JsonElement result) {
        if (!done) {
            throw new Fail(Fail.Code.CONFLICT, "il server o un altro plugin non ha accettato la modifica");
        }
        return result;
    }

    private static <E extends Enum<E>> E choice(Class<E> type, String text) {
        try {
            return Enum.valueOf(type, text.toUpperCase(Locale.ROOT));
        } catch (IllegalArgumentException e) {
            throw new Fail(Fail.Code.BAD_REQUEST, "valore sconosciuto: " + Session.clean(text, 40));
        }
    }

    private static int whole(String text, int min, int max) {
        try {
            int number = Integer.parseInt(text);
            if (number >= min && number <= max) {
                return number;
            }
        } catch (NumberFormatException e) {
            // Reported below, like a number out of range.
        }
        throw new Fail(Fail.Code.BAD_REQUEST, "serve un numero fra " + min + " e " + max);
    }

    /** Settings with the names of `server.properties`. They last until the restart: Cairn saves them. */
    private static JsonElement setting(String key, String value) {
        boolean on = value.equals("true");
        boolean done = switch (key) {
            case "max-players" -> {
                Bukkit.setMaxPlayers(whole(value, 0, 100_000));
                yield Bukkit.getMaxPlayers() == whole(value, 0, 100_000);
            }
            case "motd" -> {
                LegacyComponentSerializer legacy = LegacyComponentSerializer.legacySection();
                Bukkit.motd(legacy.deserialize(value));
                // Both sides written the same way: colour codes have more than one spelling.
                yield legacy.serialize(Bukkit.motd()).equals(legacy.serialize(legacy.deserialize(value)));
            }
            case "white-list" -> {
                Bukkit.setWhitelist(on);
                yield Bukkit.hasWhitelist() == on;
            }
            case "enforce-whitelist" -> {
                Bukkit.setWhitelistEnforced(on);
                yield Bukkit.isWhitelistEnforced() == on;
            }
            case "gamemode" -> {
                Bukkit.setDefaultGameMode(choice(GameMode.class, value));
                yield Bukkit.getDefaultGameMode() == choice(GameMode.class, value);
            }
            case "difficulty" -> {
                Bukkit.getWorlds().forEach(w -> w.setDifficulty(choice(Difficulty.class, value)));
                yield Bukkit.getWorlds().stream().allMatch(w -> w.getDifficulty() == choice(Difficulty.class, value));
            }
            case "view-distance" -> {
                Bukkit.getWorlds().forEach(w -> w.setViewDistance(whole(value, 3, 32)));
                yield Bukkit.getWorlds().stream().allMatch(w -> w.getViewDistance() == whole(value, 3, 32));
            }
            case "simulation-distance" -> {
                Bukkit.getWorlds().forEach(w -> w.setSimulationDistance(whole(value, 3, 32)));
                yield Bukkit.getWorlds().stream().allMatch(w -> w.getSimulationDistance() == whole(value, 3, 32));
            }
            default -> throw new Fail(Fail.Code.NOT_SUPPORTED, key + " cambia solo con un riavvio");
        };
        return confirmed(done, new JsonPrimitive(value));
    }

    private static JsonElement setWorld(Operations.Call call) {
        World world = ServerTicks.world(call.text("world"));
        JsonObject args = call.args();
        if (args.has("time")) {
            world.setTime(call.whole("time", 0, 23_999));
        }
        if (args.has("weather")) {
            String weather = call.text("weather");
            if (!List.of("clear", "rain", "thunder").contains(weather)) {
                throw new Fail(Fail.Code.BAD_REQUEST, "weather: clear, rain o thunder");
            }
            world.setStorm(!weather.equals("clear"));
            world.setThundering(weather.equals("thunder"));
        }
        if (args.has("difficulty")) {
            world.setDifficulty(choice(Difficulty.class, call.text("difficulty")));
        }
        if (args.has("spawn")) {
            int[] at = corner(call, "spawn");
            if (at[1] < world.getMinHeight() || at[1] >= world.getMaxHeight()) {
                throw new Fail(Fail.Code.BAD_REQUEST, "lo spawn è fuori dall'altezza del mondo");
            }
            confirmed(world.setSpawnLocation(at[0], at[1], at[2]), JsonNull.INSTANCE);
        }
        if (args.has("borderSize")) {
            double size = call.number("borderSize", 1, 59_999_968);
            WorldBorder border = world.getWorldBorder();
            if (args.has("borderX") || args.has("borderZ")) {
                border.setCenter(call.number("borderX", -LIMIT, LIMIT), call.number("borderZ", -LIMIT, LIMIT));
            }
            border.setSize(size);
        }
        return world(world);
    }

    private static void setRule(World world, String name, String value) {
        GameRule<?> rule = GameRule.getByName(name);
        if (rule == null || world.getGameRuleValue(rule) == null) {
            throw new Fail(Fail.Code.NOT_FOUND, "regola sconosciuta in questa versione: " + Session.clean(name, 60));
        }
        if (rule.getType() == Boolean.class) {
            if (!value.equals("true") && !value.equals("false")) {
                throw new Fail(Fail.Code.BAD_REQUEST, "serve true o false");
            }
            put(world, rule, Boolean.valueOf(value));
        } else {
            put(world, rule, whole(value, Integer.MIN_VALUE, Integer.MAX_VALUE));
        }
    }

    @SuppressWarnings("unchecked")
    private static <T> void put(World world, GameRule<?> rule, T value) {
        world.setGameRule((GameRule<T>) rule, value);
        confirmed(value.equals(world.getGameRuleValue(rule)), JsonNull.INSTANCE);
    }

    private static JsonElement loadWorld(String name) {
        Path folder = Bukkit.getWorldContainer().toPath().resolve(name);
        // One plain folder beside the main world, never a path.
        if (!name.matches("[\\p{L}\\p{N}_ -]{1,64}") || !Files.isRegularFile(folder.resolve("level.dat"))) {
            throw new Fail(Fail.Code.NOT_FOUND, "non c'è un mondo con questo nome nella cartella del server");
        }
        if (Bukkit.getWorld(name) != null) {
            throw new Fail(Fail.Code.CONFLICT, "questo mondo è già caricato");
        }
        // Paper's own companions would come back as a second overworld.
        if (name.endsWith("_nether") || name.endsWith("_the_end")) {
            throw new Fail(Fail.Code.NOT_SUPPORTED, "Nether ed End si caricano solo con il riavvio");
        }
        if (!Bukkit.getMinecraftVersion().startsWith("1.")) {
            // From 26.1 worlds are found by key, not by folder.
            throw new Fail(Fail.Code.NOT_SUPPORTED, "in questa versione i mondi aggiuntivi si caricano solo con il riavvio");
        }
        World world = new WorldCreator(name).createWorld();
        return confirmed(world != null, world == null ? JsonNull.INSTANCE : world(world));
    }

    private static JsonElement unloadWorld(String name) {
        World world = ServerTicks.world(name);
        String main = Bukkit.getWorlds().getFirst().getName();
        if (List.of(main, main + "_nether", main + "_the_end").contains(name) || !Bukkit.getMinecraftVersion().startsWith("1.")) {
            throw new Fail(Fail.Code.CONFLICT, "questo mondo non si può scaricare mentre il server è acceso");
        }
        if (!world.getPlayers().isEmpty()) {
            throw new Fail(Fail.Code.CONFLICT, "ci sono giocatori in questo mondo");
        }
        return confirmed(Bukkit.unloadWorld(world, true), JsonNull.INSTANCE);
    }

    private JsonElement teleport(Operations.Call call) throws Exception {
        var moving = tick(call, () -> {
            Player player = online(call);
            if (call.args().has("to")) {
                Player target = Bukkit.getPlayer(UUID.fromString(call.text("to")));
                if (target == null) {
                    throw new Fail(Fail.Code.NOT_FOUND, "l'altro giocatore non è collegato");
                }
                return player.teleportAsync(target.getLocation());
            }
            World world = ServerTicks.world(call.text("world"));
            double y = call.number("y", world.getMinHeight(), world.getMaxHeight() + 256.0);
            Location at = new Location(world, call.number("x", -LIMIT, LIMIT), y, call.number("z", -LIMIT, LIMIT));
            return player.teleportAsync(at);
        });
        JsonElement moved = confirmed(moving.get(30, TimeUnit.SECONDS), JsonNull.INSTANCE);
        // The player is there already: being late to say where is not a failure.
        return moved;
    }

    private static JsonObject access() {
        JsonArray whitelisted = new JsonArray();
        Bukkit.getWhitelistedPlayers().stream().map(OfflinePlayer::getName).filter(n -> n != null).sorted().forEach(whitelisted::add);
        JsonArray operators = new JsonArray();
        Bukkit.getOperators().stream().map(OfflinePlayer::getName).filter(n -> n != null).sorted().forEach(operators::add);
        JsonObject json = new JsonObject();
        json.addProperty("whitelistOn", Bukkit.hasWhitelist());
        json.add("whitelist", whitelisted);
        json.add("operators", operators);
        return json;
    }

    private static JsonElement setAccess(Operations.Call call) {
        String name = call.text("name");
        // Letters, digits and underscores; a leading dot is how Floodgate marks Bedrock players.
        if (!name.matches("\\.?[A-Za-z0-9_]{1,16}")) {
            throw new Fail(Fail.Code.BAD_REQUEST, "non è un nome di giocatore");
        }
        boolean on = call.flag("on");
        String list = call.text("list");
        // The game's own commands look the account up as they always do.
        String order = switch (list) {
            case "whitelist" -> on ? "whitelist add " : "whitelist remove ";
            case "operators" -> on ? "op " : "deop ";
            default -> throw new Fail(Fail.Code.BAD_REQUEST, "list: whitelist o operators");
        };
        Bukkit.dispatchCommand(Bukkit.getConsoleSender(), order + name);
        JsonObject now = access();
        boolean there = now.getAsJsonArray(list).asList().stream().anyMatch(n -> n.getAsString().equalsIgnoreCase(name));
        return confirmed(there == on, now);
    }

    private static JsonElement setSlot(Operations.Call call) {
        Player player = online(call);
        int slot = call.whole("slot", 0, player.getInventory().getSize() - 1);
        String name = call.text("item");
        if (name.equals("minecraft:air")) {
            player.getInventory().setItem(slot, null);
        } else {
            Material material = Material.matchMaterial(name);
            if (material == null || !material.isItem()) {
                throw new Fail(Fail.Code.BAD_REQUEST, "oggetto sconosciuto");
            }
            player.getInventory().setItem(slot, ItemStack.of(material, call.whole("amount", 1, material.getMaxStackSize())));
        }
        return inventory(player);
    }

    private static JsonElement removeEntities(Operations.Call call) {
        JsonElement types = call.args().get("types");
        if (types == null || !types.isJsonArray() || types.getAsJsonArray().isEmpty()) {
            throw new Fail(Fail.Code.BAD_REQUEST, "scegli quali creature togliere");
        }
        List<String> wanted = types.getAsJsonArray().asList().stream().map(JsonElement::getAsString).toList();
        int removed = 0;
        int kept = 0;
        for (Entity entity : found(call)) {
            if (!wanted.contains(entity.getType().getKey().toString()) || removed >= MAX_ENTITIES) {
                continue;
            }
            if (isCared(entity) && !call.flag("cared")) {
                kept++;
                continue;
            }
            entity.remove();
            removed++;
        }
        JsonObject json = new JsonObject();
        json.addProperty("removed", removed);
        json.addProperty("kept", kept);
        return json;
    }

    // Blocks

    private record Work(String world, List<Edits.Change> changes) {}

    /** One at a time: two edits over the same land could not both be undone. */
    private <T> T alone(Callable<T> work) throws Exception {
        if (!editing.tryLock(5, TimeUnit.SECONDS)) {
            throw new Fail(Fail.Code.CONFLICT, "un'altra modifica ai blocchi è in corso");
        }
        try {
            return work.call();
        } finally {
            editing.unlock();
        }
    }

    /** As the server writes it, with every property; fails for a block it does not know. */
    private static String full(String state) {
        try {
            return Bukkit.createBlockData(state).getAsString();
        } catch (IllegalArgumentException e) {
            throw new Fail(Fail.Code.BAD_REQUEST, "blocco sconosciuto in questa versione: " + Session.clean(state, 80));
        }
    }

    private Work work(Operations.Call call) throws Exception {
        String world = call.text("world");
        List<Edits.Change> changes;
        if (call.args().has("uploadId")) {
            synchronized (uploads) {
                // Used once: the client sends it again for the next request.
                Upload upload = uploads.remove(call.text("uploadId"));
                if (upload == null) {
                    throw new Fail(Fail.Code.NOT_FOUND, "la struttura è scaduta: mandala di nuovo");
                }
                changes = upload.blocks();
            }
        } else {
            Region region = Region.of(call, Edits.MAX_BLOCKS);
            String state = tick(call, () -> full(call.text("state")));
            String only = call.args().has("only") ? tick(call, () -> {
                String text = call.text("only");
                return text.indexOf('[') >= 0 ? full(text) : full(text).split("\\[", 2)[0];
            }) : null;
            changes = new ArrayList<>();
            for (int x = region.low()[0]; x <= region.high()[0]; x++) {
                for (int z = region.low()[2]; z <= region.high()[2]; z++) {
                    for (int y = region.low()[1]; y <= region.high()[1]; y++) {
                        changes.add(new Edits.Change(x, y, z, state, only, false));
                    }
                }
            }
        }
        Edits.sort(changes);
        return new Work(world, changes);
    }

    /** Part of a structure: `palette`, and `blocks` as x, y, z and index one after the other. */
    private JsonElement upload(Operations.Call call) {
        JsonObject args = call.args();
        List<Edits.Change> added = new ArrayList<>();
        try {
            List<String> palette = args.getAsJsonArray("palette").asList().stream().map(s -> full(s.getAsString())).toList();
            List<JsonElement> numbers = args.getAsJsonArray("blocks").asList();
            for (int i = 0; i + 3 < numbers.size(); i += 4) {
                int[] n = new int[4];
                for (int j = 0; j < 4; j++) {
                    n[j] = numbers.get(i + j).getAsInt();
                }
                if (Math.abs((long) n[0]) > LIMIT || Math.abs((long) n[2]) > LIMIT) {
                    throw new Fail(Fail.Code.BAD_REQUEST, "coordinate fuori dal mondo");
                }
                added.add(new Edits.Change(n[0], n[1], n[2], palette.get(n[3]), null, false));
            }
        } catch (Fail e) {
            throw e;
        } catch (RuntimeException e) {
            throw new Fail(Fail.Code.BAD_REQUEST, "la struttura non è scritta come previsto");
        }
        synchronized (uploads) {
            long now = System.currentTimeMillis();
            uploads.values().removeIf(u -> now - u.at() > UPLOAD_LIFE_MS);
            String id = args.has("uploadId") ? call.text("uploadId") : UUID.randomUUID().toString();
            Upload known = uploads.get(id);
            if (known == null && (args.has("uploadId") || uploads.size() >= 4)) {
                throw new Fail(Fail.Code.NOT_FOUND, "la struttura è scaduta, o ce ne sono già troppe");
            }
            List<Edits.Change> all = known == null ? new ArrayList<>() : known.blocks();
            if (all.size() + added.size() > Edits.MAX_BLOCKS) {
                uploads.remove(id);
                throw new Fail(Fail.Code.TOO_LARGE, "al massimo " + Edits.MAX_BLOCKS + " blocchi per volta");
            }
            all.addAll(added);
            uploads.put(id, new Upload(all, now));
            JsonObject json = new JsonObject();
            json.addProperty("uploadId", id);
            json.addProperty("blocks", all.size());
            return json;
        }
    }
}
