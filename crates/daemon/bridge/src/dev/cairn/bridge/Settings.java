package dev.cairn.bridge;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.HashSet;
import java.util.Set;
import org.bukkit.configuration.InvalidConfigurationException;
import org.bukkit.configuration.file.YamlConfiguration;

/** What the owner of the server allows; read again whenever the file changes. */
final class Settings {
    static final String DEFAULTS = """
            # Impostazioni degli aiutanti. Si salvano e valgono subito.
            # Quanti aiutanti insieme.
            max-aiutanti: 10
            # Quanto lontano cercano lavoro (blocchi).
            raggio: 24
            # Blocchi al massimo per uno scavo o una costruzione.
            blocchi-massimi: 512
            # Se possono combattere i mostri.
            combattimento: true
            # Se possono scavare e costruire.
            scavo-e-costruzione: true
            # Animali per specie oltre cui non li fanno riprodurre.
            animali-massimi: 12
            # Comandi vietati, per esempio [miniera, scava]
            vietati: []
            """;

    final int maxHelpers;
    final int radius;
    final int maxBlocks;
    final int herd;
    final boolean combat;
    final boolean building;
    final Set<String> forbidden;

    private Settings(YamlConfiguration yaml) {
        maxHelpers = between(yaml.getInt("max-aiutanti", 10), 0, 100);
        radius = between(yaml.getInt("raggio", 24), 8, 48);
        maxBlocks = between(yaml.getInt("blocchi-massimi", 512), 1, 4096);
        herd = between(yaml.getInt("animali-massimi", 12), 2, 64);
        combat = yaml.getBoolean("combattimento", true);
        building = yaml.getBoolean("scavo-e-costruzione", true);
        forbidden = new HashSet<>(yaml.getStringList("vietati"));
    }

    private static int between(int value, int low, int high) {
        return Math.max(low, Math.min(high, value));
    }

    static Settings defaults() {
        return new Settings(new YamlConfiguration());
    }

    /** Null if the file cannot be read: whatever was in force stays. */
    static Settings read(File file) {
        try {
            if (!file.exists()) {
                file.getParentFile().mkdirs();
                Files.writeString(file.toPath(), DEFAULTS, StandardCharsets.UTF_8);
            }
            YamlConfiguration yaml = new YamlConfiguration();
            yaml.load(file);
            return new Settings(yaml);
        } catch (IOException | InvalidConfigurationException e) {
            return null;
        }
    }
}
