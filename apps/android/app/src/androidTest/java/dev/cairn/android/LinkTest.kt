package dev.cairn.android

import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LinkTest {
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as App

    /** The same vector as the computer and iPhone code. */
    @Test
    fun vector() {
        val sealed = "0707070707070707070707071e97d2d0a4aebef4f5dc8475656f66009d394084".chunked(2).map { it.toInt(16).toByte() }.toByteArray()
        assertEquals("ciao", String(Sealed.open("ABCD-EFGH-JKLM-NPQR", "cairn-req", sealed)!!))
        assertNull(Sealed.open("ABCD-EFGH-JKLM-NPQS", "cairn-req", sealed))
    }

    @Test
    fun commandsThisDevice() {
        app.link.set(true)
        try {
            Thread.sleep(500)
            val client = LinkClient("127.0.0.1", app.link.code)
            assertEquals(true, client.call("list").has("servers"))
            val wrong = runCatching { LinkClient("127.0.0.1", "AAAA-AAAA-AAAA-AAAA").call("list") }
            assertEquals("Codice sbagliato", wrong.exceptionOrNull()?.message)
            val unknown = runCatching { client.call("start", "nessuno") }
            assertEquals("server non trovato", unknown.exceptionOrNull()?.message)
        } finally {
            app.link.set(false)
        }
    }
}
