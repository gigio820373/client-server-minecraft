package dev.cairn.android

import java.io.File
import java.util.Properties

/**
 * From "this device, this server" to the settings to propose, and what to do while it runs.
 * No Android classes here: everything is tested on an ordinary computer.
 */
object AutoTune {
    enum class Mode(val label: String) {
        AUTO("Automatica"), BALANCED("Bilanciata"), PERFORMANCE("Prestazioni"),
        BATTERY("Risparmio energetico"), CUSTOM("Personalizzata")
    }

    enum class Level { LOW, MEDIUM, HIGH }

    /** Null means the device did not say: nothing is guessed from it. */
    data class Hardware(
        val arch: String,
        val is64Bit: Boolean,
        val threads: Int,
        val fastCores: Int?,
        val slowCores: Int?,
        val totalMb: Int,
        val availableMb: Int?,
        val lowRam: Boolean,
        val freeDiskMb: Long?,
        val hot: Boolean?,
        val powerSave: Boolean?,
    ) {
        /** Without the split, half of the threads are taken as fast: a phone usually has fewer. */
        val usableFastCores get() = fastCores ?: (threads / 2).coerceAtLeast(1)

        fun level() = when {
            !is64Bit || lowRam || totalMb < 4600 || threads < 6 -> Level.LOW
            totalMb < 9000 -> Level.MEDIUM
            else -> Level.HIGH
        }
    }

    data class Choices(
        val mode: Mode = Mode.AUTO,
        val preserveVanilla: Boolean = true,
        val dynamic: Boolean = false,
        val memoryMb: Int = 0,
        val viewDistance: Int = 0,
        val simulationDistance: Int = 0,
        val reduceMs: Int = 35,
        val protectMs: Int = 45,
    )

    data class Facts(val type: String, val memoryMb: Int, val mods: Int, val plugins: Int, val worldMb: Long)

    /** One setting: where it lives, what it is now and what is proposed. */
    data class Change(
        val file: String,
        val key: List<String>,
        val old: String?,
        val new: String,
        val reason: String,
        val gameplay: String? = null,
    ) {
        val label get() = key.joinToString(".")
    }

    data class Plan(val memoryMb: Int, val changes: List<Change>, val notes: List<String>)

    const val MEMORY_FILE = "server.json"
    const val PROPERTIES = "server.properties"

    /** The most Java may take and still leave the device alive. */
    fun memoryCeilingMb(hw: Hardware): Int {
        // Android, the screen and the other apps.
        val system = maxOf(1536, (hw.totalMb * 0.38).toInt())
        // Java needs memory beyond the heap too: about a quarter more, plus 250 MB.
        var heap = ((hw.totalMb - system - 250) / 1.25).toInt()
        // What is free right now counts, with a margin: Android frees memory when asked.
        hw.availableMb?.let { heap = minOf(heap, ((it + 768 - 250) / 1.25).toInt()) }
        if (!hw.is64Bit) heap = minOf(heap, 1024)
        return (heap / 128 * 128).coerceAtLeast(768)
    }

    fun memoryMb(hw: Hardware, mode: Mode, facts: Facts): Int {
        var wanted = when (hw.level()) {
            Level.LOW -> 1024
            Level.MEDIUM -> 1792
            Level.HIGH -> 2816
        }
        if (facts.mods > 30) wanted += 768
        if (facts.plugins > 10) wanted += 256
        if (facts.worldMb > 2048) wanted += 256
        wanted += when (mode) {
            Mode.PERFORMANCE -> 768
            Mode.BATTERY -> -256
            else -> 0
        }
        return (minOf(wanted, memoryCeilingMb(hw)) / 128 * 128).coerceAtLeast(768)
    }

    private fun distances(hw: Hardware, mode: Mode): Pair<Int, Int> {
        val (view, sim) = when (hw.level()) {
            Level.LOW -> 5 to 4
            Level.MEDIUM -> 7 to 5
            Level.HIGH -> 9 to 6
        }
        return when (mode) {
            Mode.PERFORMANCE -> view + 1 to sim + 1
            Mode.BATTERY -> view - 1 to sim - 1
            Mode.BALANCED -> view to sim
            // Automatic backs off while the device is hot or saving power.
            else -> if (hw.hot == true || hw.powerSave == true) view - 1 to sim - 1 else view to sim
        }.let { (v, s) -> v.coerceIn(4, 12) to s.coerceIn(3, 8) }
    }

    /** Worlds tick on one thread: more workers only help to generate chunks, and heat the phone. */
    fun chunkWorkers(hw: Hardware, mode: Mode): Int? = when (mode) {
        Mode.PERFORMANCE -> (hw.usableFastCores - 1).coerceIn(1, 4)
        Mode.BATTERY -> 1
        else -> null
    }

    fun paperFamily(type: String) = type == "paper" || type == "purpur"

    /**
     * [current] reads a value from the server's files, null when the file does not say.
     * With "preserve vanilla" nothing that changes how farms, mobs or redstone behave is proposed.
     */
    fun plan(hw: Hardware, choices: Choices, facts: Facts, current: (String, List<String>) -> String?): Plan {
        val mode = choices.mode
        val notes = mutableListOf<String>()
        val changes = mutableListOf<Change>()
        fun add(file: String, key: List<String>, new: String, reason: String, gameplay: String? = null, onlyExisting: Boolean = false) {
            val old = current(file, key)
            if (old == new || (onlyExisting && old == null)) return
            changes += Change(file, key, old, new, reason, gameplay)
        }

        val ceiling = memoryCeilingMb(hw)
        val memory = if (mode == Mode.CUSTOM && choices.memoryMb > 0) choices.memoryMb.coerceIn(768, ceiling)
        else memoryMb(hw, mode, facts)
        if (mode == Mode.CUSTOM && choices.memoryMb > ceiling) notes += "Memoria ridotta a $ceiling MB: di più il dispositivo non regge."
        if (memory != facts.memoryMb) {
            changes += Change(MEMORY_FILE, listOf("memory"), "${facts.memoryMb}", "$memory",
                "${hw.totalMb} MB nel dispositivo: il resto serve ad Android e a Java stesso.")
        }

        val (autoView, autoSim) = distances(hw, mode)
        val view = if (mode == Mode.CUSTOM && choices.viewDistance > 0) choices.viewDistance.coerceIn(3, 32) else autoView
        val sim = if (mode == Mode.CUSTOM && choices.simulationDistance > 0) choices.simulationDistance.coerceIn(3, 32) else autoSim
        add(PROPERTIES, listOf("view-distance"), "$view", "Quanti chunk vedono i giocatori.")
        if (!choices.preserveVanilla || mode == Mode.CUSTOM && choices.simulationDistance > 0) {
            add(PROPERTIES, listOf("simulation-distance"), "$sim", "Quanta parte del mondo si muove attorno ai giocatori.",
                "Farm, raccolti e redstone più lontani di $sim chunk si fermano.")
        }
        add(PROPERTIES, listOf("sync-chunk-writes"), "false", "Il salvataggio non blocca il gioco.")
        add(PROPERTIES, listOf("network-compression-threshold"), "256", "Meno lavoro per inviare i dati.")
        add(PROPERTIES, listOf("pause-when-empty-seconds"), "60", "Senza giocatori il server si riposa.",
            "Senza nessuno collegato le farm si fermano dopo 60 secondi.".takeIf { choices.preserveVanilla.not() },
            onlyExisting = choices.preserveVanilla)

        if (paperFamily(facts.type)) {
            chunkWorkers(hw, mode)?.let {
                add("config/paper-global.yml", listOf("chunk-system", "worker-threads"), "$it",
                    "Thread che preparano i chunk nuovi.", onlyExisting = true)
            }
            if (!choices.preserveVanilla && (hw.level() != Level.HIGH || mode == Mode.BATTERY)) {
                val low = hw.level() == Level.LOW
                fun spigot(vararg key: String, value: String, why: String, effect: String) =
                    add("spigot.yml", listOf("world-settings", "default") + key, value, why, effect)
                add("bukkit.yml", listOf("spawn-limits", "monsters"), if (low) "30" else "50",
                    "Meno mostri da muovere.", "Le farm di mostri rendono meno.")
                add("bukkit.yml", listOf("spawn-limits", "animals"), if (low) "6" else "8",
                    "Meno animali generati.", "Nascono meno animali da soli.")
                spigot("entity-activation-range", "animals", value = if (low) "16" else "24",
                    why = "Gli animali lontani ragionano meno.", effect = "Allevamenti lontani dai giocatori rallentano.")
                spigot("entity-activation-range", "villagers", value = if (low) "16" else "24",
                    why = "I villager lontani ragionano meno.", effect = "Villager lontani lavorano e si riproducono meno.")
                spigot("merge-radius", "item", value = "3.5",
                    why = "Gli oggetti a terra vicini si uniscono.", effect = "Alcune farm con tramogge cambiano resa.")
            }
        } else if (facts.type != "vanilla") {
            notes += "Server con mod: cambio solo le impostazioni di Minecraft, non quelle di Paper."
        }
        if (choices.preserveVanilla) notes += "Preserva vanilla è attivo: farm, mob e redstone restano come nel gioco originale."
        if (hw.fastCores == null) notes += "Il dispositivo non dice quali core sono veloci: resto prudente."
        if (hw.availableMb == null) notes += "Memoria libera non rilevabile: uso solo quella totale."
        if (hw.hot == true) notes += "Il dispositivo è molto caldo: toglilo dalla custodia o dal sole."
        if ((hw.freeDiskMb ?: Long.MAX_VALUE) < 1024) notes += "Meno di 1 GB libero: il mondo potrebbe non salvarsi."
        return Plan(memory, changes, notes)
    }

    // ---- while the server runs ----

    enum class Load(val label: String) {
        EASY("Margine disponibile"), NORMAL("Funzionamento normale"),
        BUSY("Riduco i lavori non indispensabili"), OVERLOAD("Proteggo il server dai lavori pesanti")
    }

    fun load(ms: Float, choices: Choices) = when {
        ms > choices.protectMs -> Load.OVERLOAD
        ms > choices.reduceMs -> Load.BUSY
        ms > minOf(20, choices.reduceMs) -> Load.NORMAL
        else -> Load.EASY
    }

    data class Distances(val view: Int, val simulation: Int)

    /**
     * Judges the last tick times (95th percentile, one every 15 s). It waits for a whole window,
     * then leaves [QUIET_MS] between two changes, and never goes above what the server started with.
     */
    class Governor(private val start: Distances, private val choices: Choices) {
        private val window = ArrayDeque<Float>()
        private var changedAt: Long? = null
        var now = start; private set
        var load = Load.NORMAL; private set

        /** The new distances, or null when nothing should change. */
        fun observe(ms: Float, hot: Boolean, at: Long): Distances? {
            window.addLast(ms)
            while (window.size > SIZE) window.removeFirst()
            val average = window.average().toFloat()
            // A single spike does not count; two in the window do.
            val peaks = window.count { it > choices.protectMs }
            load = when {
                peaks >= 2 || hot -> Load.OVERLOAD
                else -> load(average, choices)
            }
            if (window.size < SIZE) return null
            if (changedAt?.let { at - it < QUIET_MS } == true) return null
            val next = when (load) {
                Load.OVERLOAD, Load.BUSY -> lower()
                Load.EASY -> raise()
                Load.NORMAL -> now
            }
            if (next == now) return null
            now = next
            changedAt = at
            window.clear()
            return next
        }

        private fun lower(): Distances {
            if (!choices.preserveVanilla && now.simulation > 3) return now.copy(simulation = now.simulation - 1)
            return now.copy(view = maxOf(minOf(4, now.view), now.view - 1))
        }

        private fun raise() = when {
            now.view < start.view -> now.copy(view = now.view + 1)
            now.simulation < start.simulation -> now.copy(simulation = now.simulation + 1)
            else -> now
        }

        companion object {
            const val SIZE = 6
            const val QUIET_MS = 120_000L
        }
    }

    // ---- choices kept next to the server ----

    fun readChoices(file: File): Choices {
        val p = Properties()
        runCatching { file.inputStream().use(p::load) }
        val base = Choices()
        fun int(key: String, fallback: Int) = p.getProperty(key)?.toIntOrNull() ?: fallback
        val reduce = int("reduceMs", base.reduceMs).coerceIn(25, 48)
        return Choices(
            mode = Mode.entries.firstOrNull { it.name == p.getProperty("mode") } ?: base.mode,
            preserveVanilla = p.getProperty("preserveVanilla") != "false",
            dynamic = p.getProperty("dynamic") == "true",
            memoryMb = int("memoryMb", 0),
            viewDistance = int("viewDistance", 0),
            simulationDistance = int("simulationDistance", 0),
            reduceMs = reduce,
            protectMs = int("protectMs", base.protectMs).coerceIn(reduce + 2, 60),
        )
    }

    fun writeChoices(file: File, c: Choices) {
        val p = Properties()
        p.setProperty("mode", c.mode.name)
        p.setProperty("preserveVanilla", "${c.preserveVanilla}")
        p.setProperty("dynamic", "${c.dynamic}")
        p.setProperty("memoryMb", "${c.memoryMb}")
        p.setProperty("viewDistance", "${c.viewDistance}")
        p.setProperty("simulationDistance", "${c.simulationDistance}")
        p.setProperty("reduceMs", "${c.reduceMs}")
        p.setProperty("protectMs", "${c.protectMs}")
        file.parentFile?.mkdirs()
        file.outputStream().use { p.store(it, "Cairn Auto-Tuner") }
    }
}
