package dev.cairn.android

import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Handler
import android.os.Looper
import java.io.File
import java.net.Inet4Address
import java.net.NetworkInterface
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors

/** The one running server and everything done to the others. Lives as long as the app process. */
class Engine(private val context: Context) {
    enum class State { STOPPED, STARTING, RUNNING, STOPPING }

    val store = Store(context.filesDir)
    private val jre = Jre(context)
    private val work = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    @Volatile var state = State.STOPPED; private set
    @Volatile var active: Server? = null; private set
    /** What the long job in progress is doing, or null. */
    @Volatile var busy: String? = null; private set
    @Volatile var error: String? = null
    /** Time of a game tick, 95th percentile, in ms; null until the server has said. */
    @Volatile var tickMs: Float? = null; private set
    @Volatile var tickAverageMs: Float? = null; private set
    @Volatile private var askedTick = 0L
    @Volatile private var tickEveryMs = 15_000L
    @Volatile private var governor: AutoTune.Governor? = null
    /** What the live control is doing, or null when it is off. */
    val load get() = governor?.load
    val distances get() = governor?.now
    @Volatile private var chunkyRunning = false
    @Volatile private var chunkyHeld = false
    @Volatile var measuring: String? = null; private set
    val players = CopyOnWriteArrayList<String>()
    private val lines = ArrayDeque<String>()
    @Volatile private var process: Process? = null
    val listeners = CopyOnWriteArrayList<() -> Unit>()
    /** News for the bots: started, stopped, who joined. */
    var notify: (String) -> Unit = {}

    private val pending = java.util.concurrent.atomic.AtomicBoolean()

    /** Many console lines in a moment make one redraw: the screen never competes with the server. */
    private fun changed() {
        if (pending.compareAndSet(false, true)) main.postDelayed({
            pending.set(false)
            listeners.forEach { it() }
        }, 250)
    }

    fun refresh() { changed() }

    fun console(): List<String> = synchronized(lines) { lines.toList() }

    private fun log(line: String) {
        synchronized(lines) {
            lines.addLast(line.take(600))
            while (lines.size > 500) lines.removeFirst()
        }
        changed()
    }

    fun totalMemoryMb(): Int {
        val info = ActivityManager.MemoryInfo()
        (context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager).getMemoryInfo(info)
        return (info.totalMem / 1_048_576).toInt()
    }

    val is64Bit = Build.SUPPORTED_64_BIT_ABIS.isNotEmpty()

    fun tier() = Tune.tier(totalMemoryMb(), is64Bit)
    fun suggestedMemoryMb() = minOf(Tune.memoryMb(tier()), AutoTune.memoryCeilingMb(Device.hardware(context).copy(availableMb = null)))

    /** "hot" when Android reports that the device is throttling. */
    fun hot(): Boolean = Build.VERSION.SDK_INT >= 29 &&
        (context.getSystemService(Context.POWER_SERVICE) as android.os.PowerManager).currentThermalStatus >= android.os.PowerManager.THERMAL_STATUS_SEVERE

    private fun choicesFile(id: String) = File(store.home(id), "autotune/scelte.properties")
    fun choices(id: String) = AutoTune.readChoices(choicesFile(id))
    fun setChoices(id: String, choices: AutoTune.Choices) {
        AutoTune.writeChoices(choicesFile(id), choices)
        changed()
    }

    /** The proposal for one server. Walks its folder: call it off the screen thread. */
    fun plan(id: String): AutoTune.Plan {
        val server = store.get(id)
        val game = store.game(id)
        fun jars(folder: String) = File(game, folder).listFiles().orEmpty().count { it.name.endsWith(".jar") && it.name != "CairnBridge.jar" }
        val world = store.property(id, "level-name") ?: "world"
        val worldMb = listOf("", "_nether", "_the_end")
            .sumOf { s -> File(game, world + s).walkTopDown().filter { it.isFile }.sumOf { it.length() } } / 1_048_576
        val facts = AutoTune.Facts(server.type, server.memoryMb, jars("mods"), jars("plugins"), worldMb)
        return AutoTune.plan(Device.hardware(context), choices(id), facts) { file, key -> Configs.read(File(game, file), key) }
    }

    /** Writes a proposal into a stopped server, after a copy of what was there. */
    fun apply(id: String, plan: AutoTune.Plan): String {
        check(active?.id != id && busy == null) { "Ferma prima il server" }
        if (plan.changes.isEmpty()) return "Niente da cambiare."
        Configs.snapshot(store.home(id), System.currentTimeMillis())
        val left = plan.changes.filter { change ->
            if (change.file == AutoTune.MEMORY_FILE) {
                store.save(store.get(id).copy(memoryMb = plan.memoryMb))
                false
            } else !Configs.write(File(store.game(id), change.file), change.key, change.new)
        }
        changed()
        return if (left.isEmpty()) "Fatto: vale dal prossimo avvio." else "Fatto, tranne: ${left.joinToString { it.label }}"
    }

    fun restorePrevious(id: String): String {
        check(active?.id != id && busy == null) { "Ferma prima il server" }
        val copy = Configs.snapshots(store.home(id)).firstOrNull() ?: return "Non c'è una configurazione precedente."
        Configs.restore(store.home(id), copy)
        changed()
        return "Configurazione precedente ripristinata."
    }

    fun results(id: String) = Benchmark.list(File(store.home(id), "autotune/misure"))

    /** Watches the running server for a while and writes down what it saw. It adds no load. */
    fun benchmark(scenario: String, seconds: Int) {
        val server = active ?: return
        if (state != State.RUNNING || measuring != null) return
        measuring = "Misuro…"
        changed()
        Thread {
            try {
                tickEveryMs = 5_000
                val gcLog = File(store.game(server.id), "gc.log")
                val from = gcLog.length()
                val stats = Stats().apply { read() }
                val samples = mutableListOf<Benchmark.Sample>()
                val end = System.currentTimeMillis() + seconds * 1000L
                tickAverageMs = null
                tickMs = null
                while (System.currentTimeMillis() < end) {
                    Thread.sleep(5_000)
                    if (state != State.RUNNING || active?.id != server.id) return@Thread
                    val now = stats.read()
                    samples.add(Benchmark.Sample(tickAverageMs, tickMs, now?.cpuPercent, now?.memoryMb, players.size))
                    measuring = "Misuro… ${((end - System.currentTimeMillis()) / 1000).coerceAtLeast(0)} s"
                    changed()
                }
                val gc = runCatching {
                    val text = gcLog.readText()
                    Benchmark.gc(text.substring(if (from <= text.length) from.toInt() else 0).lines())
                }.getOrNull()
                Benchmark.save(File(store.home(server.id), "autotune/misure"),
                    Benchmark.summary(System.currentTimeMillis(), scenario, seconds, samples, gc))
            } catch (e: Exception) {
                log("Misura non riuscita: ${e.message}")
            } finally {
                tickEveryMs = 15_000
                measuring = null
                changed()
            }
        }.start()
    }

    /** Only what can change while people play: distances (Paper), the world being made ahead, backups. */
    private fun govern(server: Server, p95: Float) {
        val control = governor ?: return
        val next = control.observe(p95, hot(), System.currentTimeMillis())
        if (next != null && AutoTune.paperFamily(server.type)) {
            command("cairnbridge distance ${next.view} ${next.simulation}")
            log("Auto-Tuner: distanza visiva ${next.view}, simulazione ${next.simulation}.")
        }
        val strained = control.load == AutoTune.Load.BUSY || control.load == AutoTune.Load.OVERLOAD
        if (strained && chunkyRunning && !chunkyHeld) {
            chunkyHeld = true
            send("chunky pause")
            log("Auto-Tuner: pausa alla generazione del mondo, il server fatica.")
        } else if (control.load == AutoTune.Load.EASY && chunkyHeld) {
            chunkyHeld = false
            send("chunky continue")
            log("Auto-Tuner: riprendo la generazione del mondo.")
        }
    }

    fun address(port: String): String {
        val ip = runCatching {
            NetworkInterface.getNetworkInterfaces().asSequence()
                .filter { it.isUp && !it.isLoopback && (it.name.startsWith("wlan") || it.name.startsWith("ap") || it.name.startsWith("swlan") || it.name.startsWith("eth")) }
                .flatMap { it.inetAddresses.asSequence() }.filterIsInstance<Inet4Address>().firstOrNull()?.hostAddress
        }.getOrNull()
        return if (ip == null) "collegati a una Wi-Fi" else "$ip:$port"
    }

    /** Runs a slow job off the screen thread, one at a time, and keeps its error. */
    fun job(label: String, block: ((String) -> Unit) -> Unit) {
        if (busy != null) {
            error = "Aspetta che finisca: $busy"
            changed()
            return
        }
        busy = label
        error = null
        keepAlive(true)
        changed()
        work.execute {
            try {
                block { busy = it; changed() }
            } catch (e: Exception) {
                error = e.message ?: e.javaClass.simpleName
                log("Errore: $error")
            } finally {
                busy = null
                if (state == State.STOPPED) keepAlive(false)
                changed()
            }
        }
    }

    /** Whether something else, like the remote control, needs the app to stay up. */
    var held: () -> Boolean = { false }
    fun hold() = keepAlive(held() || state != State.STOPPED || busy != null)

    private fun keepAlive(wanted: Boolean) {
        val on = wanted || held()
        val intent = Intent(context, KeepAlive::class.java)
        // Stopping goes through the service too: Android closes an app whose service
        // is stopped before it has shown its notification.
        if (!on) intent.action = "stop"
        runCatching { context.startForegroundService(intent) }
    }

    fun create(name: String, type: String, version: String, memoryMb: Int, acceptEula: Boolean, pack: File? = null) =
        job("Preparo il server") { progress ->
            require(acceptEula) { "Devi accettare l'EULA di Minecraft" }
            require(name.isNotBlank()) { "Dai un nome al server" }
            val server = Server("s" + System.currentTimeMillis(), name.trim().take(40), type, version, memoryMb)
            val game = store.game(server.id).apply { mkdirs() }
            try {
                progress("Cerco $type $version")
                val plan = Providers.plan(type, version)
                val jar = File(game, if (plan.installer == null) "server.jar" else "installer.jar")
                var shown = 0L
                Net.download(plan.file, jar) { if (it - shown > 2_000_000) { shown = it; progress("Scarico: ${it / 1_000_000} MB") } }
                if (plan.installer != null) {
                    progress("Installo $type (può durare diversi minuti)")
                    val p = jre.process(game, listOf("-jar", jar.name) + plan.installer).start()
                    p.inputStream.bufferedReader().forEachLine { log(it) }
                    check(p.waitFor() == 0) { "L'installazione di $type non è riuscita: guarda la console" }
                    jar.delete()
                }
                File(game, "eula.txt").writeText("eula=true\n")
                store.setProperties(server.id, mapOf(
                    "server-ip" to "127.0.0.1", "server-port" to "25565", "online-mode" to "true",
                    "use-native-transport" to "false", "motd" to "Server Cairn su Android",
                ) + Tune.properties(tier()))
                if (pack != null) Addons.install(pack, game, progress)
                store.save(server)
            } catch (e: Exception) {
                store.home(server.id).deleteRecursively()
                throw e
            }
        }

    private fun launchArgs(game: File): List<String> {
        for (jar in listOf("quilt-server-launch.jar", "fabric-server-launch.jar", "server.jar")) {
            if (File(game, jar).exists()) return listOf("-jar", jar)
        }
        // Forge and NeoForge list their arguments in a file.
        val args = File(game, "libraries").walkTopDown().firstOrNull { it.name == "unix_args.txt" }
        if (args != null) return listOf("@" + args.relativeTo(game).invariantSeparatorsPath)
        val jar = game.listFiles().orEmpty().firstOrNull { it.name.startsWith("forge-") && it.extension == "jar" }
            ?: error("Non trovo il file del server: ricrealo")
        return listOf("-jar", jar.name)
    }

    @Synchronized
    fun start(id: String) {
        if (state != State.STOPPED || busy != null) {
            error = "C'è già un server acceso o un lavoro in corso"
            changed()
            return
        }
        val server = store.get(id)
        state = State.STARTING
        active = server
        error = null
        tickMs = null
        tickAverageMs = null
        chunkyRunning = false
        chunkyHeld = false
        players.clear()
        synchronized(lines) { lines.clear() }
        keepAlive(true)
        changed()
        Thread {
            try {
                val game = store.game(id)
                val args = Tune.javaFlags(server.memoryMb, is64Bit).toMutableList()
                // The garbage collector writes its pauses here, for the benchmark.
                args.add("-Xlog:gc:file=gc.log:time:filecount=1,filesize=2m")
                val choices = choices(id)
                governor = if (choices.dynamic && hasTickQuery(server)) {
                    fun distance(key: String) = store.property(id, key)?.toIntOrNull() ?: 10
                    AutoTune.Governor(AutoTune.Distances(distance("view-distance"), distance("simulation-distance")), choices)
                } else null
                if (Providers.plugins(server.type)) {
                    if (server.helper || governor != null && AutoTune.paperFamily(server.type)) {
                        val target = File(game, "plugins/CairnBridge.jar").apply { parentFile!!.mkdirs() }
                        context.assets.open("CairnBridge.jar").use { i -> target.outputStream().use { i.copyTo(it) } }
                        if (server.helper) args.add("-Dcairn.helper=on")
                    } else File(game, "plugins/CairnBridge.jar").delete()
                }
                val p = jre.process(game, args + launchArgs(game) + "nogui").start()
                process = p
                val auto = autoBackup(server)
                val meter = tickMeter(server)
                p.inputStream.bufferedReader().forEachLine { read(it) }
                val code = p.waitFor()
                auto?.interrupt()
                meter?.interrupt()
                if (code != 0 && state != State.STOPPING) {
                    error = "Il server si è chiuso (codice $code). ${cause()}"
                    notify("Il server si è chiuso da solo.")
                } else notify("Server spento.")
            } catch (e: Exception) {
                error = e.message ?: e.javaClass.simpleName
            } finally {
                process = null
                governor = null
                state = State.STOPPED
                active = null
                players.clear()
                keepAlive(false)
                changed()
            }
        }.start()
    }

    private fun cause(): String {
        val text = console().joinToString("\n")
        return when {
            "OutOfMemoryError" in text || "Could not reserve" in text -> "Memoria insufficiente: cambia la memoria del server."
            "Address already in use" in text || "FAILED TO BIND" in text -> "La porta è già usata da un altro programma."
            "UnsupportedClassVersionError" in text -> "Questa versione chiede un Java diverso."
            else -> "Guarda le ultime righe della console."
        }
    }

    private val joined = Regex("""]: (\.?\w{2,16}) joined the game""")
    private val left = Regex("""]: (\.?\w{2,16}) left the game""")

    /** "tick query" exists from 1.20.3; Folia does not have it. */
    private fun hasTickQuery(server: Server): Boolean {
        if (server.type == "folia") return false
        val v = server.version.split('.').map { it.toIntOrNull() ?: 0 }
        val minor = v.getOrElse(1) { 0 }
        return v[0] > 1 || minor > 20 || (minor == 20 && v.getOrElse(2) { 0 } >= 3)
    }

    private fun tickMeter(server: Server): Thread? {
        if (!hasTickQuery(server)) return null
        return Thread {
            try {
                var waited = 0L
                while (true) {
                    Thread.sleep(1_000)
                    waited += 1_000
                    if (waited < tickEveryMs) continue
                    waited = 0
                    if (state == State.RUNNING) {
                        askedTick = System.currentTimeMillis()
                        command("tick query")
                    }
                }
            } catch (_: InterruptedException) {
            }
        }.also { it.start() }
    }

    private val percentile = Regex("""P95: ([0-9.]+)ms""")
    private val average = Regex("""Average time per tick: ([0-9.]+)\s*ms""")
    private val tickAnswer = Regex("The game is (running|frozen)|Target tick rate|Average time per tick|Percentiles:")

    private fun read(line: String) {
        // The answers to our own measuring question stay out of the console.
        if (System.currentTimeMillis() - askedTick < 3000 && tickAnswer.containsMatchIn(line)) {
            average.find(line)?.let { tickAverageMs = it.groupValues[1].toFloatOrNull() }
            percentile.find(line)?.let {
                tickMs = it.groupValues[1].toFloatOrNull()
                val server = active
                val ms = tickMs
                if (server != null && ms != null && state == State.RUNNING) govern(server, ms)
                changed()
            }
            return
        }
        log(line)
        if (state == State.STARTING && "Done (" in line) {
            state = State.RUNNING
            notify("Server acceso.")
        }
        if ("Task finished" in line && "Chunky" in line) chunkyRunning = false
        joined.find(line)?.let { players.addIfAbsent(it.groupValues[1]); notify("${it.groupValues[1]} è entrato") }
        left.find(line)?.let { players.remove(it.groupValues[1]); notify("${it.groupValues[1]} è uscito") }
    }

    fun command(text: String) {
        // What the user asked of the world maker: a pause of theirs is never undone.
        val asked = text.trim().lowercase()
        if (asked.startsWith("chunky start") || asked.startsWith("chunky continue")) chunkyRunning = true
        if (asked.startsWith("chunky pause") || asked.startsWith("chunky cancel")) {
            chunkyRunning = false
            chunkyHeld = false
        }
        send(text)
    }

    private fun send(text: String) {
        val p = process ?: return
        val clean = text.replace("\r", " ").replace("\n", " ").trim()
        if (clean.isEmpty()) return
        runCatching {
            p.outputStream.write((clean + "\n").toByteArray())
            p.outputStream.flush()
        }
    }

    /** Asks the server to save and close; after a minute it is closed by force. */
    fun stop() {
        val p = process ?: return
        state = State.STOPPING
        command("stop")
        changed()
        Thread {
            if (!p.waitFor(60, java.util.concurrent.TimeUnit.SECONDS)) p.destroyForcibly()
        }.start()
    }

    fun kill() {
        state = State.STOPPING
        process?.destroyForcibly()
    }

    fun backup(id: String) {
        val game = store.game(id)
        val running = active?.id == id
        try {
            if (running) {
                val before = console().count { "Saved the game" in it }
                command("save-off")
                command("save-all flush")
                var waited = 0
                while (console().count { "Saved the game" in it } <= before && waited++ < 120) Thread.sleep(500)
                check(waited < 120) { "Il server non ha confermato il salvataggio" }
            }
            val file = Backups.create(game, store.backups(id))
            log("Backup fatto: ${file.name}")
        } finally {
            if (running) command("save-on")
        }
    }

    private fun autoBackup(server: Server): Thread? {
        if (server.backupMinutes <= 0) return null
        return Thread {
            try {
                while (true) {
                    Thread.sleep(server.backupMinutes * 60_000L)
                    // A struggling server is left alone for a while, never longer than ten minutes.
                    var held = 0
                    while (load == AutoTune.Load.OVERLOAD && held++ < 20) Thread.sleep(30_000)
                    if (state == State.RUNNING) runCatching { backup(server.id) }.onFailure { log("Backup non riuscito: ${it.message}") }
                }
            } catch (_: InterruptedException) {
            }
        }.also { it.start() }
    }

    /** Replaces a stopped server's world with one from a .zip; the old world is kept aside. */
    fun importWorld(id: String, open: () -> java.io.InputStream) = job("Importo il mondo") {
        require(active?.id != id) { "Ferma prima il server" }
        val game = store.game(id)
        val stamp = System.currentTimeMillis()
        // A fresh folder: whatever fails, the current world is untouched.
        val work = File(game, "import-$stamp").apply { mkdirs() }
        try {
        WorldZip.unpack(open(), work)
        val world = work.walkTopDown().maxDepth(3).filter { File(it, "level.dat").isFile }
            .minByOrNull { it.path.length } ?: error("Nel file .zip non c'è un mondo (manca level.dat)")
        val level = store.property(id, "level-name")?.takeIf { it.matches(Regex("[\\w .-]+")) && !it.startsWith(".") } ?: "world"
        for (suffix in listOf("", "_nether", "_the_end")) {
            val old = File(game, level + suffix)
            if (old.exists()) require(old.renameTo(File(game, "$level$suffix-prima-$stamp"))) { "Non riesco a spostare il mondo attuale" }
        }
        require(world.renameTo(File(game, level))) { "Non riesco a mettere il nuovo mondo" }
        log("Mondo importato. Quello di prima è nella cartella $level-prima-$stamp.")
        } finally {
            // Only the folder made above; after a success at most leftovers remain in it.
            if (work.exists()) work.deleteRecursively()
        }
    }

    fun delete(id: String) {
        if (active?.id == id) return
        store.home(id).deleteRecursively()
        changed()
    }
}
