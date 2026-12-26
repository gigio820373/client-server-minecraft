package dev.cairn.android

import org.json.JSONArray
import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption

/**
 * Puts files prepared next to a server in its place. First what is there goes
 * aside, then the new files come in: whatever stops it, even the battery, the
 * previous files come back.
 */
object Restore {
    private fun journal(game: File) = File(game.parentFile, "restore.journal")
    private fun aside(game: File) = File(game.parentFile, "restore.old")
    fun staging(game: File) = File(game.parentFile, "restore.new")

    private fun move(from: File, to: File) {
        to.parentFile!!.mkdirs()
        check(from.renameTo(to)) { "Non riesco a spostare ${from.name}" }
    }

    private fun files(root: File) = root.walkTopDown().filter { it.isFile }.map { it.relativeTo(root).path }.toList()

    /** [away]: files and folders of the server that the new ones replace as a whole. */
    @Synchronized
    fun swap(game: File, away: List<File>) {
        val new = staging(game)
        val old = aside(game)
        old.deleteRecursively()
        val names = files(new)
        journal(game).writeSafely(JSONArray(names).toString())
        try {
            away.forEach { move(it, File(old, it.relativeTo(game).path)) }
            names.map { File(game, it) }.filter { it.exists() }.forEach { move(it, File(old, it.relativeTo(game).path)) }
            names.forEach { move(File(new, it), File(game, it)) }
        } catch (e: Throwable) {
            recover(game)
            throw IllegalStateException("Ripristino non riuscito: i file di prima sono tornati al loro posto", e)
        }
        check(journal(game).delete())
        new.deleteRecursively()
        old.deleteRecursively()
    }

    /** Undoes a swap that did not finish; can itself be interrupted and run again. */
    @Synchronized
    fun recover(game: File) {
        val journal = journal(game)
        if (!journal.exists()) return
        val names = JSONArray(journal.readText()).strings()
        // A name no longer in the staging folder is in place: it goes back there.
        for (name in names) {
            val ready = File(staging(game), name)
            if (!ready.exists() && File(game, name).isFile) move(File(game, name), ready)
        }
        val old = aside(game)
        for (name in files(old)) move(File(old, name), File(game, name))
        journal.delete()
        old.deleteRecursively()
        staging(game).deleteRecursively()
    }
}

/** Never leaves half a file: the old text stays until the new one is on disk. */
fun File.writeSafely(text: String) {
    parentFile!!.mkdirs()
    val part = File(path + ".part")
    part.outputStream().use {
        it.write(text.toByteArray())
        it.fd.sync()
    }
    Files.move(part.toPath(), toPath(), StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
}
