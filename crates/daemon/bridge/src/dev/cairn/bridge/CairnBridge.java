package dev.cairn.bridge;

import java.util.UUID;
import org.bukkit.Bukkit;
import org.bukkit.World;
import org.bukkit.command.Command;
import org.bukkit.command.CommandSender;
import org.bukkit.command.ConsoleCommandSender;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.player.AsyncPlayerPreLoginEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.plugin.java.JavaPlugin;
import org.geysermc.floodgate.api.FloodgateApi;

/** Distances and Bedrock access for Cairn (console only), and the players' helpers. */
public final class CairnBridge extends JavaPlugin implements Listener {
    private static final String CLOSED = "L'accesso da Bedrock è chiuso su questo server.";
    private volatile boolean bedrockOpen = true;
    private Helpers helpers;

    @Override
    public void onEnable() {
        bedrockOpen = !"closed".equals(System.getProperty("cairn.bedrock"));
        Bukkit.getPluginManager().registerEvents(this, this);
        helpers = new Helpers(this, "on".equals(System.getProperty("cairn.helper")));
        Bukkit.getPluginManager().registerEvents(helpers, this);
        getLogger().info("ready");
    }

    @Override
    public void onDisable() {
        helpers.removeAll();
    }

    @Override
    public java.util.List<String> onTabComplete(CommandSender sender, Command command, String alias, String[] args) {
        return command.getName().equals("bot") && args.length == 1 ? Helpers.complete(args[0]) : java.util.List.of();
    }

    @Override
    public boolean onCommand(CommandSender sender, Command command, String label, String[] args) {
        if (command.getName().equals("bot")) {
            if (sender instanceof Player player) {
                helpers.command(player, args);
            }
            return true;
        }
        if (!(sender instanceof ConsoleCommandSender) || args.length < 2) {
            return true;
        }
        if (args[0].equals("distance") && args.length == 3) {
            distance(parse(args[1]), parse(args[2]));
        } else if (args[0].equals("order") && args.length == 3) {
            // An order given from Telegram or Discord through Cairn.
            Player owner = Bukkit.getPlayerExact(args[1]);
            if (owner != null) {
                helpers.command(owner, new String[] {args[2]});
            }
        } else if (args[0].equals("helper") && args.length == 2) {
            helpers.allow(args[1].equals("on"));
        } else if (args[0].equals("bedrock") && args.length == 2) {
            bedrock(args[1].equals("on"));
        }
        return true;
    }

    private void distance(int view, int simulation) {
        if (view < 3 || view > 32 || simulation < 3 || simulation > 32) {
            return;
        }
        for (World world : Bukkit.getWorlds()) {
            world.setViewDistance(view);
            world.setSimulationDistance(simulation);
        }
        getLogger().info("view=" + view + " simulation=" + simulation);
    }

    private void bedrock(boolean open) {
        bedrockOpen = open;
        if (!open) {
            for (Player player : Bukkit.getOnlinePlayers().toArray(new Player[0])) {
                if (isBedrock(player.getUniqueId())) {
                    player.kickPlayer(CLOSED);
                }
            }
        }
        getLogger().info("bedrock=" + (open ? "on" : "off"));
    }

    @EventHandler
    public void beforeLogin(AsyncPlayerPreLoginEvent event) {
        if (!bedrockOpen && isBedrock(event.getUniqueId())) {
            event.disallow(AsyncPlayerPreLoginEvent.Result.KICK_OTHER, CLOSED);
        }
    }

    /** In case the player was not yet known to Floodgate before login. */
    @EventHandler
    public void onJoin(PlayerJoinEvent event) {
        if (!bedrockOpen && isBedrock(event.getPlayer().getUniqueId())) {
            event.getPlayer().kickPlayer(CLOSED);
        }
    }

    private static boolean isBedrock(UUID id) {
        try {
            return FloodgateApi.getInstance().isFloodgatePlayer(id);
        } catch (NoClassDefFoundError absent) {
            return false;
        }
    }

    private static int parse(String text) {
        try {
            return Integer.parseInt(text);
        } catch (NumberFormatException e) {
            return -1;
        }
    }
}
