package dev.cairn.bridge;

import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import org.bukkit.Bukkit;
import org.bukkit.Location;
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
            + "dammi, stato, consiglio, nome <nome>, off";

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
            default -> {
                for (Order order : Order.values()) {
                    if (order.word().equals(word)) {
                        helper.begin(order);
                        work.say(helper, player, order.answer);
                        return;
                    }
                }
                player.sendMessage(USAGE);
            }
        }
    }

    private Helper call(Player player) {
        UUID id = player.getUniqueId();
        Helper helper = new Helper(Bukkit.createInventory(null, Helper.ROOM, "Zaino"),
                "Aiutante di " + player.getName());
        load(id, helper);
        spawn(helper, player);
        helpers.put(id, helper);
        remember(id, true);
        work.say(helper, player, "Eccomi! Scrivi /bot per il menu.");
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
        } else if (Bag.take(helper.bag, org.bukkit.Material.WHEAT, 3)) {
            meal = new ItemStack(org.bukkit.Material.BREAD);
        }
        if (meal != null) {
            hand(owner, meal);
            work.say(helper, owner, "Hai fame: tieni.");
            helper.lastSaid = "";
        }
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
        StringBuilder text = new StringBuilder("Sto facendo: ").append(helper.order.title).append(". Zaino:");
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

    private void load(UUID id, Helper helper) {
        YamlConfiguration yaml = YamlConfiguration.loadConfiguration(file);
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
    }

    /** Writes only when the bag changed, so that nothing is lost in a crash. */
    private void save(UUID id, Helper helper, boolean always) {
        List<ItemStack> items = new ArrayList<>();
        StringBuilder print = new StringBuilder();
        for (ItemStack item : helper.bag.getContents()) {
            items.add(item);
            print.append(item == null ? "-" : item.getType().name() + item.getAmount()).append(';');
        }
        if (!always && print.toString().equals(helper.saved)) {
            return;
        }
        YamlConfiguration yaml = YamlConfiguration.loadConfiguration(file);
        yaml.set(id + ".bag", items);
        yaml.set(id + ".name", helper.name);
        yaml.set(id + ".home", helper.home);
        if (write(yaml)) {
            helper.saved = print.toString();
        }
    }

    /** Whether the helper should be back the next time the player joins. */
    private void remember(UUID id, boolean wanted) {
        YamlConfiguration yaml = YamlConfiguration.loadConfiguration(file);
        yaml.set(id + ".on", wanted);
        write(yaml);
    }

    private boolean write(YamlConfiguration yaml) {
        try {
            yaml.save(file);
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
        if (allowed && YamlConfiguration.loadConfiguration(file).getBoolean(player.getUniqueId() + ".on")) {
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
        if (!(event.getInventory().getHolder() instanceof Menu)) {
            return;
        }
        event.setCancelled(true);
        String word = Menu.order(event.getRawSlot());
        if (word != null && event.getWhoClicked() instanceof Player player) {
            // Closing and reopening must wait until this click is over.
            Bukkit.getScheduler().runTaskLater(plugin, () -> {
                player.closeInventory();
                command(player, new String[] {word});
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
