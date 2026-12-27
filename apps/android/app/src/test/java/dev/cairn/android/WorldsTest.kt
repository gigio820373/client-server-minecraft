package dev.cairn.android

import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.io.File
import java.util.zip.GZIPOutputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class WorldsTest {
    @get:Rule val temp = TemporaryFolder()
    private val worlds by lazy { Worlds(temp.root) }
    private val game by lazy { File(temp.root, "servers/s/game") }
    private val server = Server("s", "Casa", "vanilla", "1.21.4", 1024)

    private fun level(version: String, seed: Long): ByteArray {
        val bytes = ByteArrayOutputStream()
        DataOutputStream(GZIPOutputStream(bytes)).use { out ->
            fun tag(type: Int, name: String) { out.writeByte(type); out.writeUTF(name) }
            tag(10, "")
            tag(10, "Data")
            tag(9, "list"); out.writeByte(3); out.writeInt(2); out.writeInt(1); out.writeInt(2)
            tag(4, "RandomSeed"); out.writeLong(seed)
            tag(11, "ints"); out.writeInt(1); out.writeInt(9)
            tag(10, "Version"); tag(8, "Name"); out.writeUTF(version); out.writeByte(0)
            out.writeByte(0)
            out.writeByte(0)
        }
        return bytes.toByteArray()
    }

    private fun world(folder: File, marker: String, version: String = "1.21.4") {
        folder.mkdirs()
        File(folder, "level.dat").writeBytes(level(version, -5))
        File(folder, "marker").writeText(marker)
    }

    private fun zip(vararg files: Pair<String, ByteArray>): () -> ByteArrayInputStream {
        val bytes = ByteArrayOutputStream()
        ZipOutputStream(bytes).use { zip -> files.forEach { (name, data) -> zip.putNextEntry(ZipEntry(name)); zip.write(data); zip.closeEntry() } }
        return { ByteArrayInputStream(bytes.toByteArray()) }
    }

    private fun marker() = File(game, "world/marker").readText()

    @Test
    fun aWorldComesInAndTheOldOneIsKept() {
        world(File(game, "world"), "vecchio")
        val id = worlds.import("Isola", zip(
            "Isola/level.dat" to level("1.21.1", 7), "Isola/marker" to "isola".toByteArray(),
            "Isola_nether/DIM-1/r.mca" to "nether".toByteArray(),
        ))
        assertEquals(Level("1.21.1", 7), worlds.list().single().level)
        worlds.use(id, server, game, "world", "Casa")
        assertEquals("isola", marker())
        // Vanilla looks for the Nether inside.
        assertEquals("nether", File(game, "world/DIM-1/r.mca").readText())
        val old = worlds.list().single()
        assertEquals("Casa", old.name)
        assertEquals("vecchio", File(old.main, "marker").readText())

        val out = ByteArrayOutputStream()
        worlds.export(old.id, out)
        val again = worlds.import("Di nuovo") { ByteArrayInputStream(out.toByteArray()) }
        assertEquals("vecchio", File(worlds.list().first { it.id == again }.main, "marker").readText())
    }

    @Test
    fun aNewerWorldIsRefusedAndNothingMoves() {
        world(File(game, "world"), "vecchio")
        val id = worlds.import("", zip("level.dat" to level("26.3", 1)))
        val refused = assertThrows(IllegalStateException::class.java) { worlds.use(id, server, game, "world", "Casa") }
        assertTrue(refused.message!!.contains("26.3"))
        assertEquals("vecchio", marker())
        assertEquals(listOf("Mondo importato"), worlds.list().map { it.name })
    }

    @Test
    fun aMoveCutShortIsUndone() {
        world(File(game, "world"), "vecchio")
        val away = File(temp.root, "worlds/abc/world")
        away.parentFile!!.mkdirs()
        File(temp.root, "worlds.journal").writeText(JSONArray(listOf(
            JSONArray(listOf(File(game, "world").path, away.path)),
            JSONArray(listOf(File(temp.root, "worlds/def/world").path, File(game, "world").path)),
        )).toString())
        assertTrue(File(game, "world").renameTo(away))
        worlds.recover()
        assertEquals("vecchio", marker())
        assertFalse(File(temp.root, "worlds.journal").exists() || File(temp.root, "worlds/abc").exists())
        worlds.recover()
        assertEquals("vecchio", marker())
    }

    @Test
    fun backToPaperTheNetherIsTheSame() {
        val paper = server.copy(type = "paper")
        world(File(game, "world"), "uno")
        File(game, "world_nether/DIM-1").mkdirs()
        File(game, "world_nether/DIM-1/r.mca").writeText("mio")
        File(game, "world_nether/uid.dat").writeText("x")
        for (type in listOf(server, paper, server, paper)) {
            worlds.shelve(game, "world", "Uno")
            worlds.use(worlds.list().single().id, type, game, "world", "-")
        }
        assertEquals("mio", File(game, "world_nether/DIM-1/r.mca").readText())
        assertFalse(File(game, "world/DIM-1").exists())
    }

    @Test
    fun badArchivesLeaveNothing() {
        for (bad in listOf(
            zip("../fuori" to ByteArray(1), "level.dat" to level("1.21", 1)), zip("a.txt" to ByteArray(1)),
            zip("level.dat" to "rotto".toByteArray()), zip("level.dat" to byteArrayOf(0x1f, 0x8b.toByte(), 1)),
        )) assertThrows(Exception::class.java) { worlds.import("x", bad) }
        assertTrue(worlds.list().isEmpty() && File(temp.root, "worlds").list().orEmpty().isEmpty())
    }

    @Test
    fun onlyTheTrashDeletes() {
        val id = worlds.import("Uno", zip("level.dat" to level("1.21", 1)))
        assertThrows(IllegalStateException::class.java) { worlds.purge(id) }
        worlds.trash(id, true)
        assertThrows(IllegalStateException::class.java) { worlds.use(id, server, game, "world", "Casa") }
        worlds.purge(id)
        assertTrue(worlds.list().isEmpty())
    }

    @Test
    fun versionsHaveAnOrderAndSnapshotsDoNot() {
        assertTrue(Level.compare("1.21.11", "1.21.4")!! > 0)
        assertTrue(Level.compare("1.21", "1.21.1")!! < 0)
        assertEquals(0, Level.compare("26.1", "26.1"))
        assertNull(Level.compare("25w14a", "1.21"))
    }

    @Test
    fun theSharedListOfSettingsWorksHere() {
        val find = { key: String -> Property.all.first { it.key == key } }
        assertTrue(Property.all.size > 50)
        for (p in Property.all) assertEquals(p.key, p.default, p.check(p.default))
        assertTrue(find("pvp").existsIn("1.21.8") && !find("pvp").existsIn("1.21.9"))
        assertEquals("true", find("white-list").defaultIn("26.3"))
        assertTrue(find("online-mode").locked && find("server-port").locked && !find("motd").locked)
        assertThrows(IllegalArgumentException::class.java) { find("view-distance").check("99") }
        assertThrows(IllegalArgumentException::class.java) { find("motd").check("a\nonline-mode=false") }
        for (text in listOf("città", " spazio", "a\\b", "🏰")) assertEquals(text, Property.unescape(Property.escape(text)))
        assertEquals("citt\\u00E0", Property.escape("città"))
    }
}
