package dev.cairn.android

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.io.DataInputStream
import java.io.InputStream
import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.concurrent.Executors
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * Remote control on the same network: status, log, start, stop. Same protocol as the computer
 * version: every message is sealed with AES-256-GCM under a key made from the code.
 */
object Sealed {
    const val PORT = 25580
    private const val ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
    private val random = SecureRandom()

    fun newCode() = (1..16).map { ALPHABET[random.nextInt(32)] }.joinToString("").chunked(4).joinToString("-")

    fun bytes(n: Int) = ByteArray(n).also { random.nextBytes(it) }

    private fun cipher(mode: Int, code: String, iv: ByteArray, aad: String): Cipher {
        val plain = code.filter { it.isLetterOrDigit() }.uppercase()
        val key = MessageDigest.getInstance("SHA-256").digest("cairn-link-1:$plain".toByteArray())
        return Cipher.getInstance("AES/GCM/NoPadding").apply {
            init(mode, SecretKeySpec(key, "AES"), GCMParameterSpec(128, iv))
            updateAAD(aad.toByteArray())
        }
    }

    fun seal(code: String, aad: String, plain: ByteArray): ByteArray {
        val iv = bytes(12)
        return iv + cipher(Cipher.ENCRYPT_MODE, code, iv, aad).doFinal(plain)
    }

    /** Null when the code is wrong or a byte was changed. */
    fun open(code: String, aad: String, sealed: ByteArray): ByteArray? = runCatching {
        cipher(Cipher.DECRYPT_MODE, code, sealed.copyOfRange(0, 12), aad).doFinal(sealed, 12, sealed.size - 12)
    }.getOrNull()

    /** Reads an HTTP head and its body; the first line and the body. */
    fun read(input: InputStream, limit: Int): Pair<String, ByteArray> {
        val data = DataInputStream(input.buffered())
        val head = StringBuilder()
        while (!head.endsWith("\r\n\r\n")) {
            require(head.length < 4096) { "intestazione troppo lunga" }
            head.append(data.readUnsignedByte().toChar())
        }
        val lines = head.split("\r\n")
        val length = lines.firstOrNull { it.startsWith("content-length:", true) }
            ?.substringAfter(':')?.trim()?.toInt() ?: 0
        require(length in 0..limit) { "messaggio troppo grande" }
        return lines[0] to ByteArray(length).also { data.readFully(it) }
    }
}

/** This device obeys the remote control. Off until the user turns it on. */
class LinkHost(context: Context, private val engine: Engine) {
    private val prefs = context.getSharedPreferences("link", Context.MODE_PRIVATE)
    private var server: ServerSocket? = null
    private val workers = Executors.newFixedThreadPool(3)
    private val seen = HashMap<String, Long>()
    @Volatile var problem = ""; private set

    val enabled get() = prefs.getBoolean("enabled", false)
    val code get() = prefs.getString("code", "") ?: ""

    fun set(on: Boolean) {
        if (code.isEmpty()) newCode()
        prefs.edit().putBoolean("enabled", on).apply()
        start()
        engine.hold()
    }

    fun newCode() = prefs.edit().putString("code", Sealed.newCode()).apply()

    @Synchronized
    fun start() {
        runCatching { server?.close() }
        server = null
        problem = ""
        if (!enabled) return
        try {
            val socket = ServerSocket()
            socket.reuseAddress = true
            socket.bind(InetSocketAddress(Sealed.PORT))
            server = socket
            Thread {
                while (!socket.isClosed) {
                    val client = runCatching { socket.accept() }.getOrNull() ?: continue
                    if (nearby(client.inetAddress)) workers.execute { runCatching { client.use(::serve) } }
                    else runCatching { client.close() }
                }
            }.start()
        } catch (e: Exception) {
            problem = "La porta ${Sealed.PORT} non è disponibile: ${e.message}"
        }
    }

    /** Home networks and private tunnels only. */
    private fun nearby(a: InetAddress): Boolean {
        val b = a.address
        return a.isLoopbackAddress || a.isSiteLocalAddress || a.isLinkLocalAddress && a is Inet4Address ||
            a is Inet4Address && b[0].toInt() == 100 && (b[1].toInt() and 0xff) in 64..127 ||
            a is Inet6Address && (b[0].toInt() and 0xfe) == 0xfc
    }

    private fun serve(client: Socket) {
        client.soTimeout = 10_000
        val (first, body) = Sealed.read(client.getInputStream(), 4096)
        require(first.startsWith("POST /cairn "))
        val out = client.getOutputStream()
        val request = Sealed.open(code, "cairn-req", body)?.let { runCatching { JSONObject(String(it)) }.getOrNull() }
        val nonce = request?.optString("n") ?: ""
        if (request == null || !nonce.matches(Regex("[0-9a-f]{32}"))) {
            out.write("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
            return
        }
        val fresh = synchronized(seen) {
            val now = System.currentTimeMillis()
            seen.values.removeAll { Math.abs(now - it) > 300_000 }
            Math.abs(now - request.getLong("t")) <= 300_000 && seen.put(nonce, request.getLong("t")) == null
        }
        val reply = if (!fresh) fail("richiesta scaduta: controlla l'ora dei due dispositivi")
        else runCatching { obey(request.getString("a"), request.optString("id")) }.getOrElse { fail(it.message ?: "errore") }
        val sealed = Sealed.seal(code, "cairn-res:$nonce", reply.toString().toByteArray())
        out.write("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: ${sealed.size}\r\nConnection: close\r\n\r\n".toByteArray())
        out.write(sealed)
        out.flush()
    }

    private fun fail(why: String) = JSONObject().put("ok", false).put("error", why)

    private fun obey(action: String, id: String): JSONObject {
        val ok = JSONObject().put("ok", true)
        val servers = engine.store.list()
        if (action == "list") {
            val list = JSONArray()
            for (s in servers) {
                val mine = engine.active?.id == s.id
                list.put(JSONObject().put("id", s.id).put("name", s.name).put("type", s.type).put("version", s.version)
                    .put("state", if (mine) engine.state.name.lowercase() else "stopped")
                    .put("players", if (mine) engine.players.size else 0))
            }
            return ok.put("servers", list)
        }
        require(servers.any { it.id == id }) { "server non trovato" }
        when (action) {
            "log" -> ok.put("lines", JSONArray(if (engine.active?.id == id) engine.console().takeLast(60).map { it.take(300) } else emptyList<String>()))
            "start" -> {
                require(engine.state == Engine.State.STOPPED && engine.busy == null) { "c'è già un server acceso o un lavoro in corso" }
                engine.start(id)
            }
            "stop" -> {
                require(engine.active?.id == id) { "non è acceso" }
                engine.stop()
            }
            else -> error("comando non permesso")
        }
        return ok
    }
}

/** This device commands another one: a computer, a tablet or a phone. */
class LinkClient(private val address: String, private val code: String) {
    /** [more] is what some commands need besides; older devices ignore it. */
    fun call(action: String, id: String = "", more: JSONObject? = null): JSONObject {
        val host = address.trim().substringBefore(':')
        val port = address.trim().substringAfter(':', "").toIntOrNull() ?: Sealed.PORT
        require(host.isNotEmpty()) { "Scrivi l'indirizzo" }
        val nonce = Sealed.bytes(16).joinToString("") { "%02x".format(it) }
        val request = JSONObject().put("t", System.currentTimeMillis()).put("n", nonce).put("a", action).put("id", id)
        if (more != null) request.put("m", more)
        val body = Sealed.seal(code, "cairn-req", request.toString().toByteArray())
        Socket().use { socket ->
            socket.connect(InetSocketAddress(host, port), 5000)
            socket.soTimeout = 20_000
            val out = socket.getOutputStream()
            out.write("POST /cairn HTTP/1.1\r\nHost: $host\r\nContent-Length: ${body.size}\r\nConnection: close\r\n\r\n".toByteArray() + body)
            out.flush()
            val (first, sealed) = Sealed.read(socket.getInputStream(), 200_000)
            require(!first.contains(" 403 ")) { "Codice sbagliato" }
            val plain = Sealed.open(code, "cairn-res:$nonce", sealed) ?: error("Risposta non valida: controlla il codice")
            val reply = JSONObject(String(plain))
            require(reply.getBoolean("ok")) { reply.optString("error") }
            return reply
        }
    }
}
