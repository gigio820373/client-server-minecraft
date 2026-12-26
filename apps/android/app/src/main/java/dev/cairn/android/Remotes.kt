package dev.cairn.android

import android.content.Context
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.json.JSONArray
import org.json.JSONObject
import java.security.SecureRandom
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/**
 * Telegram and Discord bots created by the user. They answer private messages only, and only
 * from whoever sent the pairing code shown in the app. Tokens stay in this app's private storage.
 */
class Remotes(context: Context, private val engine: Engine) {
    private val prefs = context.getSharedPreferences("remote", Context.MODE_PRIVATE)
    private val http = OkHttpClient.Builder().readTimeout(70, TimeUnit.SECONDS).build()
    private val timer = Executors.newScheduledThreadPool(2)
    private val json = "application/json".toMediaType()
    @Volatile private var generation = 0
    private var socket: WebSocket? = null
    @Volatile private var code = ""
    @Volatile private var codeUntil = 0L
    @Volatile var problem = ""; private set

    fun connected(service: String) = prefs.getString("$service.token", null) != null
    fun paired(service: String) = prefs.getString("$service.chat", null) != null

    fun connect(service: String, token: String) {
        val clean = token.trim()
        require(clean.length > 20 && clean.all { it.isLetterOrDigit() || it in ":._-" }) { "Token non valido" }
        prefs.edit().putString("$service.token", clean).remove("$service.chat").apply()
        start()
    }

    fun disconnect(service: String) {
        prefs.edit().remove("$service.token").remove("$service.chat").apply()
        start()
    }

    fun pairingCode(): String {
        code = "%06d".format(SecureRandom().nextInt(1_000_000))
        codeUntil = System.currentTimeMillis() + 600_000
        return code
    }

    @Synchronized
    fun start() {
        val mine = ++generation
        socket?.cancel()
        socket = null
        problem = ""
        prefs.getString("telegram.token", null)?.let { token -> Thread { telegram(token, mine) }.start() }
        prefs.getString("discord.token", null)?.let { discord(it, mine) }
    }

    fun news(text: String) {
        timer.execute {
            prefs.getString("telegram.token", null)?.let { t -> prefs.getString("telegram.chat", null)?.let { sendTelegram(t, it, text) } }
            prefs.getString("discord.token", null)?.let { t -> prefs.getString("discord.chat", null)?.let { sendDiscord(t, it, text) } }
        }
    }

    private fun call(request: Request): String = http.newCall(request).execute().use {
        val body = it.body?.string() ?: ""
        if (!it.isSuccessful) error("risposta ${it.code}")
        body
    }

    private fun sendTelegram(token: String, chat: String, text: String) = runCatching {
        val body = JSONObject().put("chat_id", chat).put("text", text).toString().toRequestBody(json)
        call(Request.Builder().url("https://api.telegram.org/bot$token/sendMessage").post(body).build())
    }

    private fun telegram(token: String, mine: Int) {
        var offset = 0L
        while (generation == mine) {
            try {
                val answer = JSONObject(call(Request.Builder().url("https://api.telegram.org/bot$token/getUpdates?timeout=50&offset=$offset").build()))
                problem = ""
                for (update in answer.getJSONArray("result").map { it }) {
                    offset = update.getLong("update_id") + 1
                    val message = update.optJSONObject("message") ?: continue
                    val chat = message.getJSONObject("chat")
                    if (chat.getString("type") != "private" || System.currentTimeMillis() / 1000 - message.getLong("date") > 120) continue
                    val reply = handle("telegram", chat.getLong("id").toString(), message.optString("text")) ?: continue
                    sendTelegram(token, chat.getLong("id").toString(), reply)
                }
            } catch (e: Exception) {
                problem = "Telegram non risponde: controlla token e connessione"
                Thread.sleep(5000)
            }
        }
    }

    private fun sendDiscord(token: String, channel: String, text: String) = runCatching {
        val body = JSONObject().put("content", text.take(1900)).put("allowed_mentions", JSONObject().put("parse", JSONArray())).toString().toRequestBody(json)
        call(Request.Builder().url("https://discord.com/api/v10/channels/$channel/messages").header("Authorization", "Bot $token").post(body).build())
    }

    private fun discord(token: String, mine: Int) {
        if (generation != mine) return
        var sequence: Int? = null
        var beat: java.util.concurrent.ScheduledFuture<*>? = null
        fun retry() {
            beat?.cancel(false)
            if (generation == mine) timer.schedule({ discord(token, mine) }, 10, TimeUnit.SECONDS)
        }
        socket = http.newWebSocket(Request.Builder().url("wss://gateway.discord.gg/?v=10&encoding=json").build(), object : WebSocketListener() {
            override fun onMessage(webSocket: WebSocket, text: String) {
                val j = JSONObject(text)
                if (!j.isNull("s")) sequence = j.getInt("s")
                when (j.getInt("op")) {
                    10 -> {
                        val every = j.getJSONObject("d").getLong("heartbeat_interval")
                        beat = timer.scheduleAtFixedRate({ webSocket.send(JSONObject().put("op", 1).put("d", sequence ?: JSONObject.NULL).toString()) }, every / 2, every, TimeUnit.MILLISECONDS)
                        val who = JSONObject().put("os", "android").put("browser", "cairn").put("device", "cairn")
                        // 4096: direct messages only.
                        webSocket.send(JSONObject().put("op", 2).put("d", JSONObject().put("token", token).put("intents", 4096).put("properties", who)).toString())
                    }
                    7, 9 -> webSocket.close(4000, null)
                    0 -> if (j.getString("t") == "MESSAGE_CREATE") {
                        val d = j.getJSONObject("d")
                        if (d.has("guild_id") || d.getJSONObject("author").optBoolean("bot")) return
                        val channel = d.getString("channel_id")
                        timer.execute { handle("discord", channel, d.optString("content"))?.let { sendDiscord(token, channel, it) } }
                    }
                }
            }

            override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                webSocket.close(1000, null)
                if (code == 4004) problem = "Discord: token sbagliato" else retry()
            }

            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) = retry()
        })
    }

    private fun handle(service: String, chat: String, text: String): String? {
        val words = text.trim().removePrefix("/").split(Regex("\\s+"))
        val owner = prefs.getString("$service.chat", null)
        if (owner != chat) {
            val given = words.lastOrNull() ?: return null
            if (code.isNotEmpty() && given == code && System.currentTimeMillis() < codeUntil) {
                code = ""
                prefs.edit().putString("$service.chat", chat).apply()
                return "Collegato. Scrivi aiuto per i comandi."
            }
            return null
        }
        val rest = words.drop(1).joinToString(" ")
        val servers = engine.store.list()
        return when (words[0].lowercase()) {
            "stato" -> engine.active?.let { "${it.name}: ${engine.state.name.lowercase()}, giocatori ${engine.players.size}" } ?: "Nessun server acceso."
            "server" -> servers.joinToString("\n") { "${it.name} (${it.type} ${it.version})" }.ifEmpty { "Nessun server." }
            "avvia" -> {
                val found = if (rest.isEmpty()) servers.singleOrNull() else servers.firstOrNull { it.name.equals(rest, true) }
                if (found == null) "Scrivi: avvia nome" else { engine.start(found.id); engine.error ?: "Avvio ${found.name}." }
            }
            "ferma" -> if (engine.active == null) "Nessun server acceso." else if (rest.lowercase() != "si") "Per spegnere scrivi: ferma si" else { engine.stop(); "Spengo." }
            "giocatori" -> engine.players.joinToString().ifEmpty { "Nessuno." }
            "di" -> if (engine.active == null || rest.isEmpty()) "Server spento o messaggio vuoto." else { engine.command("say $rest"); "Inviato." }
            "whitelist" -> if (engine.active == null || !rest.matches(Regex("\\.?\\w{2,16}"))) "Scrivi: whitelist Nome, a server acceso." else { engine.command("whitelist add $rest"); "Aggiunto $rest." }
            "backup" -> engine.active?.let { s -> engine.job("Backup") { engine.backup(s.id) }; "Faccio il backup." } ?: "Nessun server acceso."
            else -> "Comandi: stato, server, avvia, ferma si, giocatori, di testo, whitelist Nome, backup"
        }
    }
}
