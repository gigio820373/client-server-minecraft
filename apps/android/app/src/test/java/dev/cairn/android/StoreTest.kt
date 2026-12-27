package dev.cairn.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class StoreTest {
    @get:Rule val temp = TemporaryFolder()
    private val store by lazy { Store(temp.root) }
    private val server = Server("s1", "Casa è bella", "paper", "1.21.4", 1024)

    @Test
    fun aServerIsSavedOverAnOldOneWithNoLeftovers() {
        store.save(server)
        store.save(server.copy(memoryMb = 2048, helper = true))
        assertEquals(listOf(server.copy(memoryMb = 2048, helper = true)), store.list())
        assertEquals(listOf("server.json"), store.home("s1").list()!!.toList())
    }

    @Test
    fun propertiesKeepWhatTheyDoNotTouch() {
        File(store.game("s1").apply { mkdirs() }, "server.properties").writeText("# nota\nmotd=ciao\nserver-port=25565\n")
        store.setProperties("s1", mapOf("server-port" to "25570", "white-list" to "true"))
        assertEquals("# nota\nmotd=ciao\nserver-port=25570\nwhite-list=true\n", File(store.game("s1"), "server.properties").readText())
    }

    @Test
    fun onlyInterruptedCreationsAreDiscarded() {
        store.save(server)
        store.game("s2").mkdirs()
        store.unfinished("s2").writeText("")
        // No server.json, but nobody was creating it: it may hold a world.
        File(store.game("s3"), "world").mkdirs()
        store.discardUnfinished()
        assertTrue(store.home("s1").exists() && store.home("s3").exists())
        assertFalse(store.home("s2").exists())
    }
}
