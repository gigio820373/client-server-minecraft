package dev.cairn.bridge;

import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.block.Block;
import org.bukkit.block.Container;
import org.bukkit.configuration.InvalidConfigurationException;
import org.bukkit.configuration.file.YamlConfiguration;
import org.bukkit.entity.Creeper;
import org.bukkit.entity.Entity;
import org.bukkit.entity.Monster;
import org.bukkit.entity.Player;
import org.bukkit.entity.WanderingTrader;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.entity.PlayerDeathEvent;
import org.bukkit.event.entity.EntityChangeBlockEvent;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.inventory.InventoryDragEvent;
import org.bukkit.event.player.PlayerInteractEntityEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.inventory.ItemStack;
import org.bukkit.plugin.java.JavaPlugin;

/** One helper for each player who asks: a character the server itself moves. */
final class Helpers implements Listener {
    private static final String USAGE = String.join("\n",
            "/bot apre il menu. Comandi:",
            "segui, fermo, vieni, guardia, casa, torna, vai x y z",
            "orto, legna, miniera, pietra, sabbia, ghiaia, argilla, canne, foglie, animali, raccogli, pesca",
            "cucina, torce, cassa, prendi, recupera, tutto (attiva/disattiva nome)",
            "con quantità: legna 32, crea torcia 16; coda legna 64; pausa, riprendi, annulla",
            "punto1, punto2, poi campo, scava o costruisci [blocco]; galleria N; scala blocco N; ponte blocco N",
            "conferma, disfa; zaino, dammi, ordina, assegna, dimentica, stato, difesa on/off, nome, off");

    private final JavaPlugin plugin;
    private final Work work = new Work();
    private final Map<UUID, Helper> helpers = new HashMap<>();
    private final File file;
    private final File settingsFile;
    private long settingsRead = -1;
    private boolean allowed;
    private int ticks;

    Helpers(JavaPlugin plugin, boolean allowed) {
        this.plugin = plugin;
        this.allowed = allowed;
        this.file = new File(plugin.getDataFolder(), "aiutanti.yml");
        this.settingsFile = new File(plugin.getDataFolder(), "config.yml");
        reload();
        // Every tick, but each helper only on one in ten: the work is spread out.
        Bukkit.getScheduler().runTaskTimer(plugin, this::tick, 20L, 1L);
    }

    private void reload() {
        if (settingsFile.exists() && settingsFile.lastModified() == settingsRead) {
            return;
        }
        Settings read = Settings.read(settingsFile);
        if (read == null) {
            plugin.getLogger().warning("config.yml of the helpers unreadable: keeping the previous settings");
        } else {
            work.settings = read;
        }
        settingsRead = settingsFile.lastModified();
    }

    void allow(boolean yes) {
        allowed = yes;
        if (!yes) {
            removeAll();
        }
    }

    static List<String> complete(String typed) {
        return Menu.words().stream().filter(w -> w.startsWith(typed.toLowerCase(Locale.ROOT))).toList();
    }

    void command(Player player, String[] args) {
        if (!allowed) {
            player.sendMessage("L'aiutante è spento su questo server.");
            return;
        }
        args = Plan.normalize(args);
        String word = args.length == 0 ? "" : args[0].toLowerCase(Locale.ROOT);
        Helper helper = helpers.get(player.getUniqueId());
        if (word.equals("ferma")) {
            stopOther(player, args);
            return;
        }
        if (work.settings.forbidden.contains(word)) {
            player.sendMessage("Su questo server quel comando è vietato.");
            return;
        }
        if (word.equals("off")) {
            if (helper != null) {
                work.say(helper, player, "Ciao! Zaino e casa restano salvati.");
                remember(player.getUniqueId(), false);
                remove(player.getUniqueId());
            }
            return;
        }
        if (helper == null) {
            // Any command calls the helper.
            helper = call(player);
            if (helper == null || word.equals("on") || word.isEmpty()) {
                return;
            }
        }
        switch (word) {
            case "", "menu" -> Menu.open(player, "", helper);
            case "pagina" -> Menu.open(player, args.length > 1 ? args[1] : "", helper);
            case "on" -> work.say(helper, player, "Ci sono già.");
            case "aiuto" -> player.sendMessage(USAGE);
            case "zaino" -> player.openInventory(helper.bag);
            case "dammi" -> give(helper, player);
            case "stato" -> report(helper, player);
            case "consiglio" -> player.sendMessage("[" + helper.name + "] " + Advice.next(player));
            case "vieni" -> {
                helper.body.teleport(player.getLocation());
                helper.job = null;
                helper.begin(Order.SEGUI);
            }
            case "vai" -> travel(helper, player, args);
            case "casa" -> {
                helper.home = player.getLocation();
                save(player.getUniqueId(), helper, true);
                work.say(helper, player, "Questa è casa. Con /bot torna ci vado.");
            }
            case "nome" -> rename(helper, player, args);
            case "coda" -> queue(helper, player, args);
            case "pausa" -> {
                helper.paused = true;
                helper.body.getPathfinder().stopPathfinding();
                work.say(helper, player, "In pausa. /bot riprendi per continuare.");
            }
            case "riprendi" -> resume(helper, player);
            case "annulla" -> {
                helper.plan.clear();
                helper.job = null;
                helper.begin(Order.SEGUI);
                save(player.getUniqueId(), helper, true);
                work.say(helper, player, "Annullato tutto. Ti seguo.");
            }
            case "ordina" -> {
                Bag.sort(helper.bag);
                save(player.getUniqueId(), helper, false);
                work.say(helper, player, "Zaino in ordine.");
            }
            case "assegna" -> assign(helper, player);
            case "dimentica" -> {
                helper.assigned.clear();
                save(player.getUniqueId(), helper, true);
                work.say(helper, player, "Non ho più casse o fornaci assegnate.");
            }
            case "punto1", "punto2" -> corner(helper, player, word);
            case "campo" -> field(helper, player, args);
            case "scava" -> planDig(helper, player);
            case "costruisci" -> planBuild(helper, player, args);
            case "galleria" -> planTunnel(helper, player, args);
            case "scala", "ponte" -> planRun(helper, player, word, args);
            case "conferma" -> confirm(helper, player);
            case "attiva", "disattiva" -> toggle(helper, player, word, args);
            case "difesa" -> {
                helper.defending = args.length < 2 || !args[1].equalsIgnoreCase("off");
                save(player.getUniqueId(), helper, true);
                work.say(helper, player, helper.defending ? "Difesa accesa." : "Difesa spenta.");
            }
            default -> start(helper, player, word, args);
        }
    }

    /** For operators: stops someone else's helper without seeing into its bag. */
    private void stopOther(Player admin, String[] args) {
        if (!admin.isOp()) {
            admin.sendMessage("Serve essere amministratore.");
            return;
        }
        Player other = args.length == 2 ? Bukkit.getPlayerExact(args[1]) : null;
        Helper helper = other == null ? null : helpers.get(other.getUniqueId());
        if (helper == null) {
            admin.sendMessage("Scrivi /bot ferma NOME di un giocatore con l'aiutante.");
            return;
        }
        helper.plan.clear();
        helper.job = null;
        helper.begin(Order.FERMO);
        work.say(helper, other, "Un amministratore mi ha fermato.");
        admin.sendMessage("Fermato.");
    }

    private void travel(Helper helper, Player player, String[] args) {
        if (args.length != 4 || !args[1].matches("-?[0-9]{1,8}") || !args[2].matches("-?[0-9]{1,4}")
                || !args[3].matches("-?[0-9]{1,8}")) {
            player.sendMessage("Scrivi /bot vai x y z");
            return;
        }
        Location goal = new Location(player.getWorld(), Integer.parseInt(args[1]) + 0.5, Integer.parseInt(args[2]),
                Integer.parseInt(args[3]) + 0.5);
        if (!player.getWorld().equals(helper.body.getWorld()) || goal.distance(helper.body.getLocation()) > 200
                || !goal.getWorld().isChunkLoaded(goal.getBlockX() >> 4, goal.getBlockZ() >> 4)) {
            player.sendMessage("Posso andare fino a 200 blocchi, in una zona caricata.");
            return;
        }
        helper.plan.clear();
        helper.job = null;
        helper.begin(Order.VAI);
        helper.goal = goal;
        work.say(helper, player, Order.VAI.answer);
    }

    private void corner(Helper helper, Player player, String which) {
        Block block = player.getTargetBlockExact(30);
        if (block == null) {
            player.sendMessage("Guarda un blocco e ripeti.");
            return;
        }
        if (which.equals("punto1")) {
            helper.corner1 = block.getLocation();
        } else {
            helper.corner2 = block.getLocation();
        }
        work.say(helper, player, which + ": " + block.getX() + " " + block.getY() + " " + block.getZ());
        helper.lastSaid = "";
    }

    /** The two corners as a box, or null after saying why not. */
    private Area.Box chosen(Helper helper, Player player) {
        if (helper.corner1 == null || helper.corner2 == null
                || !player.getWorld().equals(helper.corner1.getWorld())
                || !player.getWorld().equals(helper.corner2.getWorld())) {
            player.sendMessage("Prima scegli gli angoli: /bot punto1 e /bot punto2 guardando i blocchi.");
            return null;
        }
        return Area.Box.of(Builder.spot(helper.corner1), Builder.spot(helper.corner2));
    }

    private void field(Helper helper, Player player, String[] args) {
        if (args.length > 1 && args[1].equalsIgnoreCase("togli")) {
            helper.field1 = null;
            helper.field2 = null;
            save(player.getUniqueId(), helper, true);
            work.say(helper, player, "Non ho più un campo fisso.");
            return;
        }
        Area.Box box = chosen(helper, player);
        if (box == null) {
            return;
        }
        if (box.volume() > 4096) {
            player.sendMessage("Campo troppo grande.");
            return;
        }
        helper.field1 = helper.corner1;
        helper.field2 = helper.corner2;
        save(player.getUniqueId(), helper, true);
        work.say(helper, player, "Questo è il campo: lavoro solo lì. Con la zappa zappo la terra vicino all'acqua.");
    }

    private void propose(Helper helper, Player player, List<Area.Spot> spots, org.bukkit.Material material) {
        if (!work.settings.building) {
            player.sendMessage("Su questo server scavo e costruzione sono spenti.");
            return;
        }
        if (spots.size() > work.settings.maxBlocks) {
            player.sendMessage("Troppo grande: " + spots.size() + " blocchi, il massimo è " + work.settings.maxBlocks);
            return;
        }
        helper.plan.clear();
        helper.begin(Order.FERMO);
        helper.job = new Builder.Job(player.getWorld(), spots, material, player.getFacing());
        work.builder.preview(helper, player);
        String what = material == null ? "Scavo" : "Metto " + material.name().toLowerCase(Locale.ROOT) + " in";
        work.say(helper, player, what + " fino a " + spots.size()
                + " blocchi, dove vedi le luci. /bot conferma oppure /bot annulla");
    }

    private void planDig(Helper helper, Player player) {
        Area.Box box = chosen(helper, player);
        if (box != null) {
            if (box.volume() > work.settings.maxBlocks) {
                player.sendMessage("Troppo grande: il massimo è " + work.settings.maxBlocks);
                return;
            }
            propose(helper, player, box.spots(true), null);
        }
    }

    private org.bukkit.Material blockFor(Player player, String word) {
        org.bukkit.Material material = word == null ? player.getInventory().getItemInMainHand().getType()
                : Crafter.named(word);
        if (material == null || material.isAir() || !Builder.usable(material)) {
            player.sendMessage("Tieni in mano il blocco da usare, o scrivine il nome.");
            return null;
        }
        return material;
    }

    private void planBuild(Helper helper, Player player, String[] args) {
        Area.Box box = chosen(helper, player);
        org.bukkit.Material material = box == null ? null : blockFor(player, args.length > 1 ? args[1] : null);
        if (material != null) {
            if (box.volume() > work.settings.maxBlocks) {
                player.sendMessage("Troppo grande: il massimo è " + work.settings.maxBlocks);
                return;
            }
            propose(helper, player, box.spots(false), material);
        }
    }

    private static int number(String[] args, int at, int otherwise, int most) {
        if (args.length <= at) {
            return otherwise;
        }
        if (!args[at].matches("[0-9]{1,3}")) {
            return -1;
        }
        int value = Integer.parseInt(args[at]);
        return value >= 1 && value <= most ? value : -1;
    }

    private void planTunnel(Helper helper, Player player, String[] args) {
        int length = number(args, 1, 10, 64);
        int width = number(args, 2, 1, 3);
        int height = number(args, 3, 2, 4);
        if (length < 0 || width < 0 || height < 0) {
            player.sendMessage("Scrivi /bot galleria lunghezza [larghezza] [altezza], per esempio galleria 20 1 2");
            return;
        }
        int dx = player.getFacing().getModX();
        int dz = player.getFacing().getModZ();
        Area.Spot start = Builder.spot(player.getLocation()).plus(dx, 0, dz);
        propose(helper, player, Area.tunnel(start, dx, dz, length, width, height), null);
    }

    /** "scala" goes up in front of the player, "ponte" runs level under its feet. */
    private void planRun(Helper helper, Player player, String word, String[] args) {
        int count = number(args, 2, -1, 64);
        if (args.length != 3 || count < 0) {
            player.sendMessage("Scrivi /bot " + word + " blocco numero, per esempio " + word + " cobblestone 8");
            return;
        }
        org.bukkit.Material material = blockFor(player, args[1]);
        if (material == null) {
            return;
        }
        int dx = player.getFacing().getModX();
        int dz = player.getFacing().getModZ();
        Area.Spot start = Builder.spot(player.getLocation()).plus(dx, word.equals("scala") ? 0 : -1, dz);
        propose(helper, player, word.equals("scala") ? Area.stairs(start, dx, dz, count)
                : Area.line(start, dx, dz, count), material);
    }

    private void confirm(Helper helper, Player player) {
        Builder.Job job = helper.job;
        if (job == null || helper.confirmed) {
            player.sendMessage("Non c'è niente da confermare.");
            return;
        }
        if (job.material != null) {
            helper.built.clear();
        }
        Order order = job.material == null ? Order.SCAVA : Order.COSTRUISCI;
        helper.begin(order);
        helper.confirmed = true;
        work.say(helper, player, order.answer);
    }

    private void toggle(Helper helper, Player player, String word, String[] args) {
        if (args.length != 2 || !Helper.ACTIVITIES.contains(args[1].toLowerCase(Locale.ROOT))) {
            player.sendMessage("Scrivi /bot " + word + " seguito da: " + String.join(", ", Helper.ACTIVITIES));
            return;
        }
        String activity = args[1].toLowerCase(Locale.ROOT);
        if (word.equals("attiva")) {
            helper.activities.add(activity);
        } else {
            helper.activities.remove(activity);
        }
        save(player.getUniqueId(), helper, true);
        Menu.open(player, "attività", helper);
    }

    private void start(Helper helper, Player player, String word, String[] args) {
        if (word.equals("crea") && args.length < 2) {
            Menu.open(player, "crafting", helper);
            return;
        }
        Order order = Order.named(word);
        Plan.Step step = order == null ? null : Plan.read(String.join(" ", args));
        // These start only from their own commands.
        if (order == null || step == null && args.length > 1 || order == Order.VAI || order == Order.SCAVA
                || order == Order.COSTRUISCI) {
            player.sendMessage(USAGE);
            return;
        }
        // A new order replaces whatever was queued.
        helper.plan.clear();
        helper.job = null;
        helper.begin(order);
        helper.current = step;
        work.say(helper, player, order.answer);
        save(player.getUniqueId(), helper, true);
    }

    private void queue(Helper helper, Player player, String[] args) {
        if (args.length == 1) {
            String now = helper.current == null ? helper.order.title : helper.current.text();
            String later = helper.plan.isEmpty() ? "niente" : String.join(", ", helper.plan.texts());
            player.sendMessage("[" + helper.name + "] Ora: " + now + ". Poi: " + later + ".");
            return;
        }
        Plan.Step step = Plan.read(String.join(" ", java.util.Arrays.copyOfRange(args, 1, args.length)));
        if (step == null) {
            player.sendMessage("In coda vanno solo lavori che finiscono, per esempio: /bot coda legna 64");
            return;
        }
        if (!helper.plan.add(step)) {
            player.sendMessage("La coda è piena (" + Plan.ROOM + " lavori).");
            return;
        }
        work.say(helper, player, "In coda: " + step.text() + ".");
        // Nothing with an end is running: start right away.
        if (helper.current == null && !helper.paused && (helper.order == Order.SEGUI
                || helper.order == Order.FERMO || helper.order == Order.GUARDIA || helper.order == Order.TUTTO)) {
            work.next(helper, player);
        }
        save(player.getUniqueId(), helper, true);
    }

    private void resume(Helper helper, Player player) {
        helper.paused = false;
        helper.lastSaid = "";
        // A paused dig or build goes on; the queue starts only if nothing else was running.
        if (helper.current == null && (helper.order == Order.SEGUI || helper.order == Order.FERMO)
                && work.next(helper, player)) {
            return;
        }
        work.say(helper, player, "Riprendo.");
    }

    /** The chest or furnace the player is looking at becomes one the helper may use. */
    private void assign(Helper helper, Player player) {
        Block block = player.getTargetBlockExact(5);
        if (block == null || !(block.getState() instanceof Container)) {
            player.sendMessage("Guarda da vicino una cassa, un barile o una fornace e scrivi /bot assegna");
            return;
        }
        if (!Guard.using(player, block)) {
            player.sendMessage("Lì non hai il permesso.");
            return;
        }
        if (helper.assigned.size() >= 16) {
            player.sendMessage("Ne ho già 16: /bot dimentica per ricominciare.");
            return;
        }
        if (!helper.assigned.contains(block.getLocation())) {
            helper.assigned.add(block.getLocation());
            save(player.getUniqueId(), helper, true);
        }
        work.say(helper, player, "Assegnata. Di questo tipo userò solo quelle assegnate.");
    }

    /** Null if there is no room for one more. */
    private Helper call(Player player) {
        UUID id = player.getUniqueId();
        reload();
        if (helpers.size() >= work.settings.maxHelpers) {
            player.sendMessage("Ci sono già tutti gli aiutanti che questo server permette.");
            return null;
        }
        Helper helper = new Helper(Bukkit.createInventory(null, Helper.ROOM, "Zaino"),
                "Aiutante di " + player.getName());
        load(id, helper);
        spawn(helper, player);
        helpers.put(id, helper);
        remember(id, true);
        // Never resumed on its own: the world may have changed meanwhile.
        helper.paused = !helper.plan.isEmpty();
        work.say(helper, player, helper.paused
                ? "Eccomi! Avevo dei lavori in sospeso: /bot riprendi o /bot annulla."
                : "Eccomi! Scrivi /bot per il menu.");
        return helper;
    }

    private void rename(Helper helper, Player player, String[] args) {
        String name = String.join(" ", java.util.Arrays.copyOfRange(args, 1, args.length)).trim();
        if (name.isEmpty() || name.length() > 24) {
            player.sendMessage("Scrivi /bot nome seguito da un nome di massimo 24 lettere.");
            return;
        }
        helper.name = name;
        helper.body.setCustomName(name);
        save(player.getUniqueId(), helper, true);
        work.say(helper, player, "Bel nome!");
    }

    private void spawn(Helper helper, Player owner) {
        WanderingTrader body = owner.getWorld().spawn(owner.getLocation(), WanderingTrader.class);
        // Without its own ideas: it only goes where it is told.
        Bukkit.getMobGoals().removeAllGoals(body);
        body.setCustomName(helper.name);
        body.setCustomNameVisible(true);
        body.setPersistent(false);
        body.setRemoveWhenFarAway(false);
        body.setInvulnerable(true);
        body.setCollidable(false);
        body.setDespawnDelay(0);
        body.getPathfinder().setCanOpenDoors(true);
        body.getPathfinder().setCanPassDoors(true);
        body.getPathfinder().setCanFloat(true);
        helper.body = body;
        if (helper.anchor == null) {
            helper.anchor = owner.getLocation();
        }
    }

    private void tick() {
        ticks++;
        if (ticks % 100 == 0) {
            reload();
        }
        int place = 0;
        for (Map.Entry<UUID, Helper> entry : new ArrayList<>(helpers.entrySet())) {
            Player owner = Bukkit.getPlayer(entry.getKey());
            Helper helper = entry.getValue();
            if (owner == null || (ticks + place++) % 10 != 0) {
                continue;
            }
            helper.beat++;
            try {
                if (!helper.body.isValid()) {
                    spawn(helper, owner);
                }
                if (helper.beat % 2 == 0) {
                    defend(helper);
                    feed(helper, owner);
                    warn(helper, owner);
                    if (helper.job != null && !helper.confirmed) {
                        work.builder.preview(helper, owner);
                    }
                }
                work.step(helper, owner);
                if (helper.beat % 4 == 0) {
                    save(entry.getKey(), helper, false);
                }
            } catch (RuntimeException | LinkageError e) {
                plugin.getLogger().warning("helper " + helper.order + ": " + e);
                helper.order = Order.FERMO;
                work.say(helper, owner, "Qualcosa è andato storto: mi fermo.");
            }
        }
    }

    /** Once a second: backs away from creepers, hits other monsters. Never players or animals. */
    private void defend(Helper helper) {
        if (!helper.defending || !work.settings.combat || helper.paused) {
            return;
        }
        double radius = helper.order == Order.GUARDIA ? 10 : 5;
        for (Entity entity : helper.body.getNearbyEntities(radius, 3, radius)) {
            if (entity instanceof Creeper) {
                Location here = helper.body.getLocation();
                Location there = entity.getLocation();
                if (here.distanceSquared(there) < 25) {
                    helper.body.getPathfinder().moveTo(here.clone().add((here.getX() - there.getX()) * 2, 0,
                            (here.getZ() - there.getZ()) * 2), 1.1);
                    return;
                }
            } else if (entity instanceof Monster monster) {
                int sword = Bag.find(helper.bag, m -> m.name().endsWith("_SWORD"));
                String kind = sword < 0 ? "" : helper.bag.getItem(sword).getType().name();
                helper.body.swingMainHand();
                monster.damage(Rules.swordDamage(kind), helper.body);
                Bag.wear(helper.bag, sword);
                return;
            }
        }
    }

    @EventHandler
    public void onDeath(PlayerDeathEvent event) {
        Helper helper = helpers.get(event.getEntity().getUniqueId());
        if (helper != null) {
            helper.death = event.getEntity().getLocation();
            work.say(helper, event.getEntity(), "Se vuoi vado a riprendere la tua roba: /bot recupera");
        }
    }

    /** A hungry owner gets food from the bag; three wheat become bread. */
    private void feed(Helper helper, Player owner) {
        if (owner.getFoodLevel() > 14 || !near(helper, owner, 5) || Bag.has(owner.getInventory(), Bag::isMeal)) {
            return;
        }
        ItemStack meal = null;
        int slot = Bag.find(helper.bag, Bag::isMeal);
        if (slot >= 0) {
            meal = helper.bag.getItem(slot);
            helper.bag.setItem(slot, null);
        } else if (tableNear(helper) && Bag.take(helper.bag, org.bukkit.Material.WHEAT, 3)) {
            meal = new ItemStack(org.bukkit.Material.BREAD);
        }
        if (meal != null) {
            hand(owner, meal);
            work.say(helper, owner, "Hai fame: tieni.");
            helper.lastSaid = "";
        }
    }

    /** Bread is three wide: it takes a crafting table. */
    private static boolean tableNear(Helper helper) {
        Block here = helper.body.getLocation().getBlock();
        for (int x = -4; x <= 4; x++) {
            for (int y = -2; y <= 2; y++) {
                for (int z = -4; z <= 4; z++) {
                    if (here.getRelative(x, y, z).getType() == org.bukkit.Material.CRAFTING_TABLE) {
                        return true;
                    }
                }
            }
        }
        return false;
    }

    private void warn(Helper helper, Player owner) {
        if (helper.warned > 0) {
            helper.warned--;
            return;
        }
        for (Entity entity : owner.getNearbyEntities(8, 4, 8)) {
            if (entity instanceof Creeper) {
                helper.warned = 20;
                owner.sendMessage("[" + helper.name + "] Attento, c'è un creeper!");
                return;
            }
        }
        if (owner.getHealth() < 7) {
            helper.warned = 30;
            owner.sendMessage("[" + helper.name + "] Hai poca vita: mettiti al sicuro e mangia.");
        }
    }

    private static boolean near(Helper helper, Player owner, double distance) {
        return owner.getWorld().equals(helper.body.getWorld())
                && owner.getLocation().distanceSquared(helper.body.getLocation()) <= distance * distance;
    }

    private static void hand(Player player, ItemStack item) {
        for (ItemStack rest : player.getInventory().addItem(item).values()) {
            player.getWorld().dropItemNaturally(player.getLocation(), rest);
        }
    }

    private void give(Helper helper, Player player) {
        int stacks = 0;
        for (int slot = 0; slot < Helper.ROOM; slot++) {
            ItemStack item = helper.bag.getItem(slot);
            if (item != null && !Bag.isTool(item.getType())) {
                helper.bag.setItem(slot, null);
                hand(player, item);
                stacks++;
            }
        }
        save(player.getUniqueId(), helper, false);
        work.say(helper, player, stacks > 0 ? "Ecco tutto (gli attrezzi li tengo)." : "Non ho niente da darti.");
        helper.lastSaid = "";
    }

    private void report(Helper helper, Player player) {
        StringBuilder text = new StringBuilder("Sto facendo: ").append(helper.order.title)
                .append(helper.paused ? " (in pausa)" : "");
        if (!helper.plan.isEmpty()) {
            text.append(". In coda: ").append(String.join(", ", helper.plan.texts()));
        }
        text.append(". Zaino:");
        boolean empty = true;
        for (ItemStack item : helper.bag.getContents()) {
            if (item != null) {
                empty = false;
                text.append(' ').append(item.getAmount()).append(' ')
                        .append(item.getType().name().toLowerCase(Locale.ROOT));
            }
        }
        player.sendMessage("[" + helper.name + "] " + text + (empty ? " vuoto" : ""));
    }

    /** Reads the file; a damaged one is set aside, never silently overwritten. */
    private YamlConfiguration read() {
        YamlConfiguration yaml = new YamlConfiguration();
        if (!file.exists()) {
            return yaml;
        }
        try {
            yaml.load(file);
        } catch (IOException | InvalidConfigurationException e) {
            File aside = new File(file.getPath() + ".rotto-" + System.currentTimeMillis());
            plugin.getLogger().warning("aiutanti.yml unreadable, kept as " + aside.getName() + ": " + e.getMessage());
            if (!file.renameTo(aside)) {
                throw new IllegalStateException("cannot set aside a damaged aiutanti.yml");
            }
        }
        return yaml;
    }

    private void load(UUID id, Helper helper) {
        YamlConfiguration yaml = read();
        String name = yaml.getString(id + ".name");
        if (name != null) {
            helper.name = name;
        }
        Location home = yaml.getLocation(id + ".home");
        if (home != null && home.isWorldLoaded()) {
            helper.home = home;
        }
        List<?> items = yaml.getList(id + ".bag");
        if (items != null) {
            for (int slot = 0; slot < items.size() && slot < Helper.ROOM; slot++) {
                if (items.get(slot) instanceof ItemStack item) {
                    helper.bag.setItem(slot, item);
                }
            }
        }
        List<?> assigned = yaml.getList(id + ".assigned");
        if (assigned != null) {
            for (Object at : assigned) {
                if (at instanceof Location location) {
                    helper.assigned.add(location);
                }
            }
        }
        helper.plan.load(yaml.getStringList(id + ".plan"));
        if (yaml.getList(id + ".activities") != null) {
            helper.activities.clear();
            yaml.getStringList(id + ".activities").stream().filter(Helper.ACTIVITIES::contains)
                    .forEach(helper.activities::add);
        }
        helper.defending = yaml.getBoolean(id + ".defending", true);
        helper.field1 = yaml.getLocation(id + ".field1");
        helper.field2 = yaml.getLocation(id + ".field2");
    }

    /** Writes only when something changed, so that little is lost in a crash. */
    private void save(UUID id, Helper helper, boolean always) {
        List<ItemStack> items = new ArrayList<>();
        StringBuilder print = new StringBuilder();
        for (ItemStack item : helper.bag.getContents()) {
            items.add(item);
            // The hash also changes when a tool wears down.
            print.append(item == null ? 0 : item.hashCode()).append(';');
        }
        // The job in progress comes back first in the queue.
        List<String> plan = new ArrayList<>(helper.plan.texts());
        if (helper.current != null) {
            plan.add(0, helper.current.text());
        }
        print.append(plan);
        if (!always && print.toString().equals(helper.saved)) {
            return;
        }
        YamlConfiguration yaml = read();
        yaml.set(id + ".bag", items);
        yaml.set(id + ".name", helper.name);
        yaml.set(id + ".home", helper.home);
        yaml.set(id + ".assigned", helper.assigned);
        yaml.set(id + ".plan", plan);
        yaml.set(id + ".activities", new ArrayList<>(helper.activities));
        yaml.set(id + ".defending", helper.defending);
        yaml.set(id + ".field1", helper.field1);
        yaml.set(id + ".field2", helper.field2);
        if (write(yaml)) {
            helper.saved = print.toString();
        }
    }

    /** Whether the helper should be back the next time the player joins. */
    private void remember(UUID id, boolean wanted) {
        YamlConfiguration yaml = read();
        yaml.set(id + ".on", wanted);
        write(yaml);
    }

    private boolean write(YamlConfiguration yaml) {
        try {
            // Written aside and swapped in: a crash never leaves half a file.
            File temp = new File(file.getPath() + ".tmp");
            yaml.save(temp);
            Files.move(temp.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING);
            return true;
        } catch (IOException e) {
            plugin.getLogger().warning("helper not saved: " + e.getMessage());
            return false;
        }
    }

    private void remove(UUID id) {
        Helper helper = helpers.remove(id);
        if (helper != null) {
            save(id, helper, true);
            helper.body.remove();
        }
    }

    void removeAll() {
        for (UUID id : new ArrayList<>(helpers.keySet())) {
            remove(id);
        }
    }

    private UUID ownerOf(Entity entity) {
        for (Map.Entry<UUID, Helper> entry : helpers.entrySet()) {
            if (entry.getValue().body.getUniqueId().equals(entity.getUniqueId())) {
                return entry.getKey();
            }
        }
        return null;
    }

    @EventHandler
    public void onJoin(PlayerJoinEvent event) {
        Player player = event.getPlayer();
        if (allowed && read().getBoolean(player.getUniqueId() + ".on")) {
            call(player);
        }
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        remove(event.getPlayer().getUniqueId());
    }

    /** A click on your own helper opens the menu; nobody trades with it. */
    @EventHandler
    public void onClick(PlayerInteractEntityEvent event) {
        UUID owner = ownerOf(event.getRightClicked());
        if (owner != null) {
            event.setCancelled(true);
            if (owner.equals(event.getPlayer().getUniqueId())) {
                Menu.open(event.getPlayer(), "", helpers.get(owner));
            }
        }
    }

    @EventHandler
    public void onMenu(InventoryClickEvent event) {
        if (!(event.getInventory().getHolder() instanceof Menu menu)) {
            return;
        }
        event.setCancelled(true);
        String word = menu.command(event.getRawSlot());
        if (word != null && event.getWhoClicked() instanceof Player player) {
            // Closing and reopening must wait until this click is over.
            Bukkit.getScheduler().runTaskLater(plugin, () -> {
                player.closeInventory();
                command(player, word.split(" "));
            }, 1L);
        }
    }

    @EventHandler
    public void onDrag(InventoryDragEvent event) {
        if (event.getInventory().getHolder() instanceof Menu) {
            event.setCancelled(true);
        }
    }

    /** It must not trample the field it is looking after. */
    @EventHandler
    public void onTrample(EntityChangeBlockEvent event) {
        if (ownerOf(event.getEntity()) != null) {
            event.setCancelled(true);
        }
    }
}
