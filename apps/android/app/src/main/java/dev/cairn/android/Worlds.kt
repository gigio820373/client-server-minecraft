package dev.cairn.android

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/**
 * Worlds kept aside. Using one in a server moves it there, and the world that
 * server had comes here: nothing is copied over, nothing is lost. Every move is
 * written down first, so that a flat battery in the middle is undone.
 */
class Worlds(private val root: File) {
    data class Kept(val id: String, val name: String, val createdAt: Long, val trashedAt: Long, val folder: File) {
        val main get() = File(folder, LEVEL)
        val level: Level? by lazy { runCatching { Level.read(main) }.getOrNull() }
    }

    companion object {
        private const val LEVEL = "world"
        private val PARTS = listOf("", "_nether", "_the_end")

        /** The folder a server's world is in, if its name is a plain one. */
        fun levelName(property: String?): String =
            property?.takeIf { it.matches(Regex("[\\w .-]+")) && !it.startsWith(".") && !it.endsWith(".") } ?: LEVEL
    }

    private val library = File(root, "worlds")
    private val journal = File(root, "worlds.journal")

    @Synchronized
    fun list(): List<Kept> = library.listFiles().orEmpty().mapNotNull { folder ->
        runCatching {
            val json = JSONObject(File(folder, "world.json").readText())
            Kept(folder.name, json.getString("name"), json.getLong("createdAt"), json.optLong("trashedAt"), folder)
        }.getOrNull()
    }.sortedByDescending { it.createdAt }

    private fun save(folder: File, name: String, createdAt: Long, trashedAt: Long = 0) =
        File(folder, "world.json").writeSafely(
            JSONObject().put("name", name).put("createdAt", createdAt).put("trashedAt", trashedAt).toString()
        )

    private fun find(id: String) = list().firstOrNull { it.id == id } ?: error("Questo mondo non c'è più")

    private fun newFolder(): File {
        val stamp = System.currentTimeMillis()
        return generateSequence(stamp) { it + 1 }.map { File(library, it.toString(16)) }.first { !it.exists() }
    }

    /** All of these renames or none, even if Android closes the app halfway. */
    private fun moveAll(moves: List<Pair<File, File>>) {
        recover()
        // Free now, or freed by one of the moves before it.
        moves.forEachIndexed { i, (_, to) ->
            check(!to.exists() || moves.take(i).any { it.first == to }) { "${to.name} esiste già" }
        }
        journal.writeSafely(JSONArray(moves.map { (from, to) -> JSONArray(listOf(from.path, to.path)) }).toString())
        try {
            moves.forEach { (from, to) ->
                to.parentFile!!.mkdirs()
                check(from.renameTo(to)) { "Non riesco a spostare ${from.name}" }
            }
        } catch (e: Throwable) {
            recover()
            throw IllegalStateException("Non ho cambiato niente: ${e.message}", e)
        }
        check(journal.delete())
    }

    /** Undoes moves that did not finish. */
    @Synchronized
    fun recover() {
        if (!journal.exists()) return
        val moves = JSONArray(journal.readText())
        for (i in moves.length() - 1 downTo 0) {
            val (from, to) = moves.getJSONArray(i).let { File(it.getString(0)) to File(it.getString(1)) }
            if (to.exists() && !from.exists()) check(to.renameTo(from)) { "Non riesco a rimettere a posto ${from.name}" }
        }
        journal.delete()
        // Folders made for a world that never arrived.
        library.listFiles().orEmpty().filter { !File(it, LEVEL).exists() && !File(it, "importing").exists() }
            .forEach { folder -> if (PARTS.none { File(folder, LEVEL + it).exists() }) folder.deleteRecursively() }
    }

    /** Where each part of the server's world goes in the library. */
    private fun away(game: File, level: String, folder: File) =
        PARTS.map { File(game, level + it) to File(folder, LEVEL + it) }.filter { (from, _) -> from.exists() }

    /** Puts a kept world in a stopped server; the one it had comes here under [oldName]. */
    @Synchronized
    fun use(id: String, server: Server, game: File, level: String, oldName: String) {
        val kept = find(id)
        check(kept.trashedAt == 0L) { "È nel cestino: prima ripristinalo" }
        val found = Level.read(kept.main)
        found.version?.let {
            val order = Level.compare(it, server.version)
            check(order == null || order <= 0) { "Il mondo è della versione $it, più nuova del server (${server.version}): si rovinerebbe" }
        }
        val folder = newFolder()
        val out = away(game, level, folder)
        val enter = PARTS.map { File(kept.folder, LEVEL + it) to File(game, level + it) }.filter { (from, _) -> from.exists() }
        moveAll(out + enter)
        if (out.isNotEmpty()) save(folder, oldName, System.currentTimeMillis())
        kept.folder.deleteRecursively()
        adapt(game, level, server.type in setOf("paper", "purpur", "folia"))
    }

    /** Sets a server's world aside: it makes a new one on its next start. */
    @Synchronized
    fun shelve(game: File, level: String, name: String) {
        val folder = newFolder()
        val out = away(game, level, folder)
        check(out.isNotEmpty()) { "Questo server non ha ancora un mondo" }
        moveAll(out)
        save(folder, name, System.currentTimeMillis())
    }

    /**
     * Paper keeps Nether and End beside the world, the others inside it. Paper
     * takes them out by itself, unless their folders are there from last time.
     */
    private fun adapt(game: File, level: String, paper: Boolean) {
        for ((suffix, dimension) in listOf("_nether" to "DIM-1", "_the_end" to "DIM1")) {
            val inside = File(File(game, level), dimension)
            val folder = File(game, level + suffix)
            val beside = File(folder, dimension)
            if (paper && inside.exists() && folder.exists() && !beside.exists()) inside.renameTo(beside)
            if (!paper && beside.exists() && !inside.exists()) beside.renameTo(inside)
        }
    }

    /** Takes a world out of a .zip. Whatever fails, nothing is listed. */
    fun import(name: String, open: () -> InputStream): String {
        val folder = newFolder()
        val work = File(folder, "importing")
        try {
            work.mkdirs()
            open().use { WorldZip.unpack(it, work) }
            val main = work.walkTopDown().maxDepth(3).filter { File(it, "level.dat").isFile }
                .minByOrNull { it.path.length } ?: error("Nel file .zip non c'è un mondo (manca level.dat)")
            Level.read(main)
            for (suffix in PARTS) {
                val part = if (suffix.isEmpty()) main else File(main.path + suffix)
                if (part != work && part.isDirectory || suffix.isEmpty()) {
                    check(part.renameTo(File(folder, LEVEL + suffix))) { "Non riesco a sistemare il mondo" }
                }
            }
            work.deleteRecursively()
            save(folder, name.trim().ifEmpty { "Mondo importato" }.take(80), System.currentTimeMillis())
            return folder.name
        } catch (e: Throwable) {
            folder.deleteRecursively()
            throw e
        }
    }

    fun export(id: String, out: OutputStream) {
        val folder = find(id).folder
        ZipOutputStream(out.buffered()).use { zip ->
            folder.walkTopDown().filter { it.isFile && it.name != "session.lock" && it.parentFile != folder }.forEach { file ->
                zip.putNextEntry(ZipEntry(file.relativeTo(folder).invariantSeparatorsPath))
                file.inputStream().use { it.copyTo(zip) }
                zip.closeEntry()
            }
        }
    }

    @Synchronized
    fun rename(id: String, name: String) = find(id).let {
        require(name.isNotBlank()) { "Dai un nome al mondo" }
        save(it.folder, name.trim().take(80), it.createdAt, it.trashedAt)
    }

    @Synchronized
    fun trash(id: String, on: Boolean) = find(id).let {
        save(it.folder, it.name, it.createdAt, if (on) System.currentTimeMillis() else 0)
    }

    /** Only from the trash. */
    @Synchronized
    fun purge(id: String) {
        val kept = find(id)
        check(kept.trashedAt != 0L) { "Prima spostalo nel cestino" }
        // Without its record it is no longer a world, however far this gets.
        File(kept.folder, "world.json").delete()
        kept.folder.deleteRecursively()
    }
}
