package dev.cairn.android

import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class WorldZipTest {
    private fun zip(name: String) = ByteArrayOutputStream().also { out ->
        ZipOutputStream(out).use { it.putNextEntry(ZipEntry(name)); it.write(1) }
    }.toByteArray()

    private val cache = InstrumentationRegistry.getInstrumentation().targetContext.cacheDir

    @Test
    fun unpacksInside() {
        val folder = File(cache, "zip-" + System.nanoTime()).apply { mkdirs() }
        WorldZip.unpack(ByteArrayInputStream(zip("mondo/level.dat")), folder)
        assertEquals(1, File(folder, "mondo/level.dat").length())
    }

    @Test
    fun refusesToLeaveTheFolder() {
        val folder = File(cache, "zip-" + System.nanoTime()).apply { mkdirs() }
        assertTrue(runCatching { WorldZip.unpack(ByteArrayInputStream(zip("../fuori")), folder) }.isFailure)
    }
}
