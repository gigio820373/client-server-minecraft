package dev.cairn.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.io.RandomAccessFile

class BackupsTest {
    @get:Rule val temp = TemporaryFolder()
    private val home by lazy { File(temp.root, "s1").apply { mkdirs() } }
    private val game by lazy { File(home, "game").apply { mkdirs() } }
    private val backups by lazy { File(home, "backups") }

    private fun put(path: String, text: String) = File(game, path).run { parentFile!!.mkdirs(); writeText(text) }
    private fun get(path: String) = File(game, path).takeIf { it.isFile }?.readText()
    private fun clean() = home.list().orEmpty().none { it.startsWith("restore") }

    private fun world() {
        put("world/level.dat", "uno")
        put("world/region/r.mca", "terra")
        put("server.properties", "motd=uno")
        put("server.jar", "programma")
    }

    @Test
    fun restoreBringsBackTheWorldAndNothingElse() {
        world()
        val backup = Backups.create(game, backups)
        put("world/level.dat", "due")
        put("world/region/new.mca", "nuovo")
        put("world_nether/level.dat", "inferno nuovo")
        put("server.properties", "motd=due")
        put("plugins/mio.yml", "resta")
        put("world-prima-123/level.dat", "messo da parte")
        Backups.restore(backup, game, backups)
        assertEquals("uno", get("world/level.dat"))
        assertEquals("terra", get("world/region/r.mca"))
        assertEquals(null, get("world/region/new.mca"))
        assertFalse(File(game, "world_nether").exists())
        assertEquals("motd=uno", get("server.properties"))
        assertEquals("resta", get("plugins/mio.yml"))
        assertEquals("programma", get("server.jar"))
        assertEquals("messo da parte", get("world-prima-123/level.dat"))
        assertTrue(clean())
    }

    @Test
    fun twoBackupsInTheSameSecondAreTwo() {
        world()
        val made = List(3) { Backups.create(game, backups) }
        assertEquals(3, made.distinct().size)
        assertEquals(made.reversed(), Backups.list(backups))
    }

    @Test
    fun aDamagedBackupChangesNothing() {
        world()
        val backup = Backups.create(game, backups)
        put("world/level.dat", "due")
        RandomAccessFile(backup, "rw").use { it.setLength(it.length() / 2) }
        assertThrows(Exception::class.java) { Backups.restore(backup, game, backups) }
        assertEquals("due", get("world/level.dat"))
        assertTrue(clean())
    }

    @Test
    fun theBackupBeingRestoredIsNeverPruned() {
        world()
        val oldest = Backups.create(game, backups).let { File(it.parentFile, "2000-01-01_00-00-00.zip").also(it::renameTo) }
        repeat(10) { File(backups, "2001-01-01_00-00-%02d.zip".format(it)).writeText("x") }
        Backups.restore(oldest, game, backups)
        assertTrue(oldest.exists())
    }

    /** The battery can end at any step: the server is always the old one or the new one. */
    @Test
    fun aRestoreCutShortIsUndone() {
        for (step in 0..3) {
            game.deleteRecursively()
            put("world/level.dat", "vecchio")
            val new = Restore.staging(game)
            val old = File(home, "restore.old")
            new.deleteRecursively()
            for (n in listOf("world/level.dat", "world/extra.dat")) File(new, n).run { parentFile!!.mkdirs(); writeText("nuovo") }
            File(home, "restore.journal").writeText("""["world/level.dat","world/extra.dat"]""")
            fun move(a: File, b: File) { b.parentFile!!.mkdirs(); assertTrue(a.renameTo(b)) }
            if (step > 0) move(File(game, "world"), File(old, "world"))
            if (step > 1) move(File(new, "world/level.dat"), File(game, "world/level.dat"))
            if (step > 2) move(File(new, "world/extra.dat"), File(game, "world/extra.dat"))
            Restore.recover(game)
            assertEquals("step $step", "vecchio", get("world/level.dat"))
            assertEquals("step $step", null, get("world/extra.dat"))
            assertTrue(clean())
        }
    }

    @Test
    fun anImpossibleSizeIsRefused() {
        assertThrows(IllegalArgumentException::class.java) { Backups.requireRoom(File(game, "not/yet/there"), Long.MAX_VALUE / 2) }
    }

    @Test
    fun aPathOutsideIsRefused() {
        val zip = File(temp.root, "evil.zip")
        java.util.zip.ZipOutputStream(zip.outputStream()).use {
            it.putNextEntry(java.util.zip.ZipEntry("../fuori.txt")); it.write(1); it.closeEntry()
        }
        assertThrows(IllegalArgumentException::class.java) { Backups.restore(zip, game, backups) }
        assertFalse(File(home, "fuori.txt").exists() || File(temp.root, "fuori.txt").exists())
    }
}
