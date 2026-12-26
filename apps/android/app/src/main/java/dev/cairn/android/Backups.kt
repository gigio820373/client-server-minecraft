package dev.cairn.android

import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream

/** Zips of the worlds and settings. What can be downloaded again stays out. */
object Backups {
    private val skip = setOf("libraries", "versions", "cache", "logs", "crash-reports")
    /** Worlds put aside by an import: they stay where they are, in no backup. */
    private val aside = Regex(".+-prima-\\d+")
    /** Left free for Android and the running server, which break on a full disk. */
    private const val RESERVE = 300L * 1024 * 1024

    fun requireRoom(dir: File, needed: Long) {
        val free = generateSequence(dir) { it.parentFile }.first { it.exists() }.usableSpace
        require(free >= needed + RESERVE) {
            "Spazio insufficiente: servono ${(needed + RESERVE) / 1_000_000} MB liberi, ce ne sono ${free / 1_000_000}"
        }
    }

    /** One at a time: a scheduled backup may meet one asked for by hand. */
    @Synchronized
    fun create(game: File, dir: File, keep: Int = 10, protect: File? = null): File {
        Restore.recover(game)
        dir.mkdirs()
        // What an interrupted backup left.
        dir.listFiles().orEmpty().filter { it.extension == "part" }.forEach { it.delete() }
        val files = game.walkTopDown()
            .onEnter { it == game || !(it.parentFile == game && (it.name in skip || aside.matches(it.name))) }
            .filter { it.isFile && !(it.parentFile == game && it.extension == "jar") && it.name != "session.lock" }
        requireRoom(dir, files.sumOf { it.length() })
        val moment = SimpleDateFormat("yyyy-MM-dd_HH-mm-ss", Locale.ROOT).format(Date())
        // Two in the same second must not become one.
        val name = generateSequence(1) { it + 1 }.map { if (it == 1) moment else "${moment}_$it" }
            .first { !File(dir, "$it.zip").exists() }
        val part = File(dir, "$name.part")
        try {
            write(files, game, part)
        } catch (e: Throwable) {
            part.delete()
            throw e
        }
        val done = File(dir, "$name.zip")
        check(part.renameTo(done)) { "Non riesco a salvare il backup" }
        list(dir).filter { it != protect }.drop(keep).forEach { it.delete() }
        return done
    }

    private fun write(files: Sequence<File>, game: File, part: File) {
        ZipOutputStream(part.outputStream().buffered()).use { zip ->
            files.forEach { f ->
                val input = try {
                    f.inputStream()
                } catch (e: java.io.FileNotFoundException) {
                    // A running server removes its temporary files meanwhile.
                    if (f.exists()) throw e else return@forEach
                }
                zip.putNextEntry(ZipEntry(f.relativeTo(game).invariantSeparatorsPath))
                input.use { it.copyTo(zip) }
                zip.closeEntry()
            }
        }
    }

    fun list(dir: File): List<File> = dir.listFiles().orEmpty().filter { it.extension == "zip" }.sortedByDescending { it.name }

    fun unzip(input: InputStream, into: File, prefix: String = "") {
        val base = into.canonicalPath + File.separator
        ZipInputStream(input.buffered()).use { zip ->
            while (true) {
                val entry = zip.nextEntry ?: break
                if (entry.isDirectory || !entry.name.startsWith(prefix)) continue
                val out = File(into, entry.name.removePrefix(prefix))
                require(out.canonicalPath.startsWith(base)) { "Lo zip contiene percorsi non validi" }
                out.parentFile!!.mkdirs()
                out.outputStream().use { zip.copyTo(it) }
            }
        }
    }

    /** Replaces the worlds with the backup's; the current state is saved first. */
    fun restore(backup: File, game: File, dir: File) {
        Restore.recover(game)
        val ready = Restore.staging(game)
        ready.deleteRecursively()
        try {
            val expected = ZipFile(backup).use { zip ->
                val entries = zip.entries().asSequence().filter { !it.isDirectory }.toList()
                requireRoom(game, entries.sumOf { maxOf(it.size, 0) })
                entries.size
            }
            // Reading to the end checks every file against its checksum.
            backup.inputStream().use { unzip(it, ready) }
            check(ready.walkTopDown().count { it.isFile } == expected) { "Il backup è rovinato: non ho cambiato niente" }
            create(game, dir, protect = backup)
        } catch (e: Throwable) {
            ready.deleteRecursively()
            throw e
        }
        val worlds = game.listFiles().orEmpty()
            .filter { (File(it, "level.dat").exists() || it.name.startsWith("world")) && !aside.matches(it.name) }
        Restore.swap(game, worlds)
    }

    fun export(backup: File, out: OutputStream) = out.use { o -> backup.inputStream().use { it.copyTo(o) } }
}
