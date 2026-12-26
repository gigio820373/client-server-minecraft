package dev.cairn.android

import java.io.File

/** Settings by size of the device. The same app everywhere: it measures the memory and picks. */
object Tune {
    enum class Tier(val label: String) { LIGHT("Leggero"), MEDIUM("Medio"), HIGH("Alto"), MAX("Massimo") }

    /** Android reports less than the memory printed on the box: an "8 GB" tablet shows about 7.4. */
    fun tier(totalMb: Int, is64Bit: Boolean) = when {
        !is64Bit || totalMb < 4600 -> Tier.LIGHT
        totalMb < 6600 -> Tier.MEDIUM
        totalMb < 10_500 -> Tier.HIGH
        else -> Tier.MAX
    }

    fun memoryMb(tier: Tier) = when (tier) {
        Tier.LIGHT -> 1024
        Tier.MEDIUM -> 1792
        Tier.HIGH -> 2560
        Tier.MAX -> 3584
    }

    private fun <T> Tier.pick(light: T, medium: T, high: T, max: T) = when (this) {
        Tier.LIGHT -> light
        Tier.MEDIUM -> medium
        Tier.HIGH -> high
        Tier.MAX -> max
    }

    /** G1 tuned for short pauses in little memory. Unknown flags are ignored, so 32-bit works too. */
    fun javaFlags(memoryMb: Int, is64Bit: Boolean) = listOf(
        "-XX:+IgnoreUnrecognizedVMOptions", "-XX:+UnlockExperimentalVMOptions",
        "-Xms${(memoryMb / 3).coerceAtLeast(256)}M", "-Xmx${memoryMb}M",
        "-XX:+UseG1GC", "-XX:MaxGCPauseMillis=130", "-XX:+ParallelRefProcEnabled",
        "-XX:G1NewSizePercent=28", "-XX:G1MaxNewSizePercent=45", "-XX:G1ReservePercent=18",
        "-XX:+DisableExplicitGC", "-XX:+PerfDisableSharedMem", "-XX:+UseStringDeduplication",
    ) + if (is64Bit) listOf("-XX:+UseCompactObjectHeaders") else emptyList()

    fun properties(tier: Tier) = mapOf(
        "view-distance" to tier.pick("4", "6", "8", "10"),
        "simulation-distance" to tier.pick("3", "4", "5", "6"),
        "max-players" to tier.pick("4", "8", "12", "16"),
        "entity-broadcast-range-percentage" to tier.pick("60", "75", "90", "100"),
        "network-compression-threshold" to "256",
        "sync-chunk-writes" to "false",
        // Cheaper to read and write than the usual compression.
        "region-file-compression" to "lz4",
        // An empty server stops ticking: the battery and the heat thank it.
        "pause-when-empty-seconds" to "60",
    )

    /** Fewer mobs and shorter ranges for Paper and Purpur on small devices; missing keys keep their defaults. */
    fun writeYaml(game: File, tier: Tier) {
        if (tier == Tier.HIGH || tier == Tier.MAX) return
        val light = tier == Tier.LIGHT
        merge(File(game, "bukkit.yml"), """
            spawn-limits:
              monsters: ${if (light) 30 else 50}
              animals: ${if (light) 6 else 8}
              water-animals: 3
              water-ambient: ${if (light) 4 else 10}
              ambient: 1
            ticks-per:
              monster-spawns: ${if (light) 10 else 4}
        """.trimIndent())
        merge(File(game, "spigot.yml"), """
            world-settings:
              default:
                mob-spawn-range: ${if (light) 3 else 5}
                entity-activation-range:
                  animals: ${if (light) 16 else 24}
                  monsters: ${if (light) 24 else 28}
                  misc: 8
                  villagers: ${if (light) 16 else 24}
                merge-radius:
                  item: 3.5
                  exp: 4.0
        """.trimIndent())
    }

    /** A file the user or the server already wrote stays as it is. */
    private fun merge(file: File, text: String) {
        if (!file.exists()) file.writeText(text + "\n")
    }
}
