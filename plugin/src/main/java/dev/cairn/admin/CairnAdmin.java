package dev.cairn.admin;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import org.bukkit.plugin.java.JavaPlugin;

/** The server's side of "Amministrazione live". Adds nothing players can see or use. */
public final class CairnAdmin extends JavaPlugin {
    private static String version = "";
    private Gate gate;

    static String version() {
        return version;
    }

    @Override
    public void onEnable() {
        version = getPluginMeta().getVersion();
        Path folder = getDataFolder().toPath();
        try {
            Files.createDirectories(folder);
        } catch (IOException e) {
            getLogger().severe("La cartella del plugin non si può creare: " + e.getMessage());
            getServer().getPluginManager().disablePlugin(this);
            return;
        }
        ServerTicks ticks = new ServerTicks(this);
        ServerOperations server = new ServerOperations(ticks, new Edits(folder.resolve("edits"), ticks));
        Operations operations = new Operations();
        server.register(operations);
        gate = new Gate(folder, operations, server::about);
        gate.start();
        getLogger().info("ready");
    }

    @Override
    public void onDisable() {
        if (gate != null) {
            gate.close();
        }
    }
}
