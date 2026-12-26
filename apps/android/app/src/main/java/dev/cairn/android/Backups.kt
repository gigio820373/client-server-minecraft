package dev.cairn.android

import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.zip.ZipEntry
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream

/** Zips of the worlds and settings. What can be downloaded again stays out. */
object Backups {
    private val skip = setOf("libraries", "versions", "cache", "logs", "crash-reports")

    fun create(game: File, dir: File, keep: Int = 10): File {
        dir.mkdirs()
        val name = SimpleDateFormat("yyyy-MM-dd_HH-mm-ss", Locale.ROOT).format(Date())
        val part = File(dir, "$name.part")
        ZipOutputStream(part.outputStream().buffered()).use { zip ->
            game.walkTopDown()
                .onEnter { it == game || !(it.parentFile == game && it.name in skip) }
                .filter { it.isFile && !(it.parentFile == game && it.extension == "jar") && it.name != "session.lock" }
                .forEach { f ->
                    zip.putNextEntry(ZipEntry(f.relativeTo(game).invariantSeparatorsPath))
                    f.inputStream().use { it.copyTo(zip) }
                    zip.closeEntry()
                }
        }
        val done = File(dir, "$name.zip")
        check(part.renameTo(done))
        list(dir).drop(keep).forEach { it.delete() }
        return done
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
        val data = backup.readBytes()
        create(game, dir, keep = 11)
        game.listFiles().orEmpty().filter { File(it, "level.dat").exists() || it.name.startsWith("world") }
            .forEach { it.deleteRecursively() }
        unzip(data.inputStream(), game)
    }

    fun export(backup: File, out: OutputStream) = out.use { o -> backup.inputStream().use { it.copyTo(o) } }
}
