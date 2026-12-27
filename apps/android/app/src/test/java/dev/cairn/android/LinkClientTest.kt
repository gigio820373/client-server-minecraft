package dev.cairn.android

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.InetAddress
import java.net.ServerSocket
import kotlin.concurrent.thread

/** The phone's side of the link against a computer that answers what we decide. */
class LinkClientTest {
    private val code = "ABCD-EFGH-JKLM-NPQR"

    private fun with(answer: JSONObject, sealedWith: String = code, use: (LinkClient) -> Unit): JSONObject {
        lateinit var request: JSONObject
        ServerSocket(0, 1, InetAddress.getLoopbackAddress()).use { server ->
            val computer = thread {
                server.accept().use { socket ->
                    val (first, body) = Sealed.read(socket.getInputStream(), 4096)
                    assertTrue(first.startsWith("POST /cairn "))
                    request = JSONObject(String(Sealed.open(code, "cairn-req", body)!!))
                    val sealed = Sealed.seal(sealedWith, "cairn-res:${request.getString("n")}", answer.toString().toByteArray())
                    socket.getOutputStream().write("HTTP/1.1 200 OK\r\nContent-Length: ${sealed.size}\r\n\r\n".toByteArray() + sealed)
                }
            }
            use(LinkClient("127.0.0.1:${server.localPort}", code))
            computer.join()
        }
        return request
    }

    @Test
    fun aMapIsAskedForInOneSmallSealedMessage() {
        val map = JSONObject().put("name", "Città").put("side", 1.5).put("profile", "Inverno").put("center", JSONArray(listOf(44.49, 11.34)))
        val sent = with(JSONObject().put("ok", true).put("job", 7)) { client ->
            assertEquals(7, client.call("map", more = map).getInt("job"))
        }
        assertEquals("map", sent.getString("a"))
        assertEquals(1.5, sent.getJSONObject("m").getDouble("side"), 0.0)
        assertTrue(sent.toString().toByteArray().size < 4096)
    }

    @Test
    fun oldCommandsAreAsTheyWere() {
        val sent = with(JSONObject().put("ok", true)) { it.call("start", "abc") }
        assertEquals(setOf("t", "n", "a", "id"), sent.keySet())
    }

    @Test
    fun refusalsAndForgeriesAreErrors() {
        with(JSONObject().put("ok", false).put("error", "comando non permesso")) { client ->
            val refused = assertThrows(IllegalArgumentException::class.java) { client.call("map") }
            assertEquals("comando non permesso", refused.message)
        }
        with(JSONObject().put("ok", true), "ZZZZ-ZZZZ-ZZZZ-ZZZZ") { client ->
            assertThrows(IllegalStateException::class.java) { client.call("list") }
        }
    }
}
