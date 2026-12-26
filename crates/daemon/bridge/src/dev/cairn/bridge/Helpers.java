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
    private static final String USAGE = "/bot (apre il menu) oppure /bot segui, fermo, guardia, orto, legna, "
            + "miniera, animali, raccogli, pesca, cucina, torce, cassa, prendi, tutto, casa, torna, vieni, zaino, "
            + "dammi, stato, consiglio, nome <nome>, off. Con una quantità: /bot legna 32, /bot crea torcia 16. "
            + "Coda: /bot coda legna 64, poi /bot coda cassa. Anche: pausa, riprendi, annulla, ordina, assegna, "
            + "dimentica";

    private final JavaPlugin plugin;
    private final Work work = new Work();
    private final Map<UUID, Helper> helpers = new HashMap<>();
    private final File file;
    private boolean allowed;
    private int ticks;

    Helpers(JavaPlugin plugin, boolean allowed) {
        this.plugin = plugin;
        this.allowed = allowed;
        this.file = new File(plugin.getDataFolder(), "aiutanti.yml");
        Bukkit.getScheduler().runTaskTimer(plugin, this::tick, 20L, 10L);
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
            if (word.equals("on") || word.isEmpty()) {
                return;
            }
        }
        switch (word) {
            case "", "menu" -> Menu.open(player);
            case "on" -> work.say(helper, player, "Ci sono già.");
            case "aiuto" -> player.sendMessage(USAGE);
            case "zaino" -> player.openInventory(helper.bag);
            case "dammi" -> give(helper, player);
            case "stato" -> report(helper, player);
            case "consiglio" -> player.sendMessage("[" + helper.name + "] " + Advice.next(player));
            case "vieni" -> {
                helper.body.teleport(player.getLocation());
                helper.begin(Order.SEGUI);
            }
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
            default -> start(helper, player, word, args);
        }
    }

    private void start(Helper helper, Player player, String word, String[] args) {
        if (word.equals("crea") && args.length < 2) {
            Menu.recipes(player);
            return;
        }
        for (Order order : Order.values()) {
            if (!order.word().equals(word)) {
                continue;
            }
            Plan.Step step = Plan.read(String.join(" ", args));
            if (step == null && args.length > 1) {
                player.sendMessage(USAGE);
                return;
            }
            // A new order replaces whatever was queued.
            helper.plan.clear();
            helper.begin(order);
            helper.current = step;
            work.say(helper, player, order.answer);
            save(player.getUniqueId(), helper, true);
            return;
        }
        player.sendMessage(USAGE);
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
        if (helper.current == null && !helper.paused) {
            work.next(helper, player);
        }
        save(player.getUniqueId(), helper, true);
    }

    private void resume(Helper helper, Player player) {
        helper.paused = false;
        helper.lastSaid = "";
        if (helper.current == null && work.next(helper, player)) {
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

    private Helper call(Player player) {
        UUID id = player.getUniqueId();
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
        helper.body = body;
        if (helper.anchor == null) {
            helper.anchor = owner.getLocation();
        }
    }

    private void tick() {
        ticks++;
        for (Map.Entry<UUID, Helper> entry : new ArrayList<>(helpers.entrySet())) {
            Player owner = Bukkit.getPlayer(entry.getKey());
            Helper helper = entry.getValue();
            if (owner == null) {
                continue;
            }
            try {
                if (!helper.body.isValid()) {
                    spawn(helper, owner);
                }
                if (helper.body.isInWater() && helper.order == Order.SEGUI) {
                    helper.body.teleport(owner.getLocation());
                }
                if (ticks % 2 == 0) {
                    defend(helper);
                    feed(helper, owner);
                    warn(helper, owner);
                }
                work.step(helper, owner);
                if (ticks % 4 == 0) {
                    save(entry.getKey(), helper, false);
                }
            } catch (RuntimeException | LinkageError e) {
                plugin.getLogger().warning("helper " + helper.order + ": " + e);
                helper.order = Order.FERMO;
                work.say(helper, owner, "Qualcosa è andato storto: mi fermo.");
            }
        }
    }

    private void defend(Helper helper) {
        double radius = helper.order == Order.GUARDIA ? 10 : 5;
        for (Entity entity : helper.body.getNearbyEntities(radius, 3, radius)) {
            if (entity instanceof Monster monster && !(entity instanceof Creeper)) {
                int sword = Bag.find(helper.bag, m -> m.name().endsWith("_SWORD"));
                helper.body.swingMainHand();
                monster.damage(sword >= 0 ? 7.0 : 4.0, helper.body);
                Bag.wear(helper.bag, sword);
                return;
            }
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
                Menu.open(event.getPlayer());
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
