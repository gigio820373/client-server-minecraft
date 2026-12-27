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
    @Volatile private var askedTick = 0L
    val players = CopyOnWriteArrayList<String>()
    private val lines = ArrayDeque<String>()
    @Volatile private var process: Process? = null
    val listeners = CopyOnWriteArrayList<() -> Unit>()

    init {
        // Before any other job: nothing is being created yet.
        work.execute { runCatching { store.discardUnfinished() }; runCatching { worlds.recover() } }
    }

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
    fun suggestedMemoryMb() = Tune.memoryMb(tier())

    /** "hot" when Android reports that the device is throttling. */
    fun hot(): Boolean = Build.VERSION.SDK_INT >= 29 &&
        (context.getSystemService(Context.POWER_SERVICE) as android.os.PowerManager).currentThermalStatus >= android.os.PowerManager.THERMAL_STATUS_SEVERE

    /** Writes the light settings into a server, on request or when it is created. */
    fun optimize(server: Server, tier: Tune.Tier) {
        store.setProperties(server.id, Tune.properties(tier))
        if (Providers.plugins(server.type)) Tune.writeYaml(store.game(server.id), tier)
        store.save(server.copy(memoryMb = Tune.memoryMb(tier)))
        changed()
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
            } catch (e: OutOfMemoryError) {
                error = "Memoria del dispositivo insufficiente"
                log("Errore: $error")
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
            store.unfinished(server.id).writeText("")
            try {
                Backups.requireRoom(game, 500L * 1024 * 1024)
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
                if (Providers.plugins(type)) Tune.writeYaml(game, tier())
                if (pack != null) Addons.install(pack, game, progress)
                store.save(server)
                store.unfinished(server.id).delete()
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
        players.clear()
        synchronized(lines) { lines.clear() }
        keepAlive(true)
        changed()
        Thread {
            try {
                val game = store.game(id)
                Restore.recover(game)
                val args = Tune.javaFlags(server.memoryMb, is64Bit).toMutableList()
                if (Providers.plugins(server.type)) {
                    if (server.helper) {
                        val target = File(game, "plugins/CairnBridge.jar").apply { parentFile!!.mkdirs() }
                        context.assets.open("CairnBridge.jar").use { i -> target.outputStream().use { i.copyTo(it) } }
                        args.add("-Dcairn.helper=on")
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
                while (true) {
                    Thread.sleep(15_000)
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
    private val tickAnswer = Regex("The game is (running|frozen)|Target tick rate|Average time per tick|Percentiles:")

    private fun read(line: String) {
        // The answers to our own measuring question stay out of the console.
        if (System.currentTimeMillis() - askedTick < 3000 && tickAnswer.containsMatchIn(line)) {
            percentile.find(line)?.let { tickMs = it.groupValues[1].toFloatOrNull(); changed() }
            return
        }
        log(line)
        if (state == State.STARTING && "Done (" in line) {
            state = State.RUNNING
            notify("Server acceso.")
        }
        joined.find(line)?.let { players.addIfAbsent(it.groupValues[1]); notify("${it.groupValues[1]} è entrato") }
        left.find(line)?.let { players.remove(it.groupValues[1]); notify("${it.groupValues[1]} è uscito") }
    }

    fun command(text: String) {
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
        val p = process ?: return
        state = State.STOPPING
        p.destroyForcibly()
    }

    /** One at a time: the end of one would switch saving back on under the other. */
    private val copying = Any()

    fun backup(id: String) = synchronized(copying) {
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
                    if (state == State.RUNNING) runCatching { backup(server.id) }.onFailure { log("Backup non riuscito: ${it.message}") }
                }
            } catch (_: InterruptedException) {
            }
        }.also { it.start() }
    }

    val worlds by lazy { Worlds(store.root) }

    private fun level(id: String) = Worlds.levelName(store.property(id, "level-name")?.let(Property::unescape))

    private fun requireOff(id: String) = require(active?.id != id) { "Ferma prima il server" }

    /** Replaces a stopped server's world with one from a .zip; the old one is kept aside. */
    fun importWorld(id: String, open: () -> java.io.InputStream) = job("Importo il mondo") {
        requireOff(id)
        val server = store.get(id)
        val world = worlds.import(server.name, open)
        worlds.use(world, server, store.game(id), level(id), "${server.name} (prima dell'importazione)")
        log("Mondo importato. Quello di prima è nella scheda Mondi.")
    }

    fun useWorld(server: Server, world: String) = job("Cambio il mondo") {
        requireOff(server.id)
        worlds.use(world, server, store.game(server.id), level(server.id), server.name)
    }

    /** The server makes a new world on its next start, from [seed] if there is one. */
    fun freshWorld(server: Server, seed: String) = job("Metto da parte il mondo") {
        requireOff(server.id)
        worlds.shelve(store.game(server.id), level(server.id), server.name)
        store.setProperties(server.id, mapOf("level-seed" to Property.escape(seed)))
    }

    /** Every value is checked before any is written, and a backup comes first. */
    fun changeProperties(server: Server, changes: Map<String, String>) {
        requireOff(server.id)
        val good = changes.map { (key, value) ->
            val property = Property.all.first { it.key == key }
            require(!property.locked && property.existsIn(server.version)) { "${property.label}: qui non si cambia" }
            key to Property.escape(property.check(value))
        }.toMap()
        if (store.game(server.id).listFiles().orEmpty().any { File(it, "level.dat").exists() }) backup(server.id)
        store.setProperties(server.id, good)
    }

    /** Something quick that may refuse. */
    fun quietly(work: () -> Unit) {
        error = runCatching(work).exceptionOrNull()?.message
        changed()
    }

    fun delete(id: String) {
        // A backup or a restore may be using these files.
        if (active?.id == id || busy != null) {
            error = "Aspetta che finisca il lavoro in corso, poi riprova"
            changed()
            return
        }
        store.home(id).deleteRecursively()
        changed()
    }
}
