package dev.cairn.android

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/** A file to download, with the checksum its publisher gives (algorithm "" when there is none). */
data class Remote(val url: String, val algorithm: String = "", val digest: String = "")

object Net {
    private const val AGENT = "Cairn-Android/0.1 (https://github.com/gigio820373/client-server-minecraft)"

    /** A phone's connection drops and comes back: a failed connection is tried three times. */
    private fun open(url: String): HttpURLConnection {
        var wait = 2000L
        repeat(2) {
            try {
                return openOnce(url)
            } catch (e: java.io.IOException) {
                Thread.sleep(wait)
                wait *= 3
            }
        }
        return openOnce(url)
    }

    private fun openOnce(url: String): HttpURLConnection {
        require(url.startsWith("https://")) { "Indirizzo non sicuro: $url" }
        val c = URL(url).openConnection() as HttpURLConnection
        c.setRequestProperty("User-Agent", AGENT)
        c.connectTimeout = 20_000
        c.readTimeout = 60_000
        if (c.responseCode !in 200..299) error("Il sito ha risposto ${c.responseCode}: ${URL(url).host}")
        return c
    }

    fun text(url: String): String = open(url).inputStream.bufferedReader().use { it.readText() }
    fun json(url: String) = JSONObject(text(url))
    fun array(url: String) = JSONArray(text(url))

    /** Writes to a temporary file first: a half download never takes the final name. */
    fun download(remote: Remote, to: File, progress: (Long) -> Unit = {}) {
        to.parentFile?.mkdirs()
        val part = File(to.path + ".part")
        val hash = if (remote.algorithm.isEmpty()) null else MessageDigest.getInstance(remote.algorithm)
        var total = 0L
        open(remote.url).inputStream.use { input ->
            part.outputStream().use { out ->
                val buffer = ByteArray(1 shl 16)
                while (true) {
                    val n = input.read(buffer)
                    if (n < 0) break
                    out.write(buffer, 0, n)
                    hash?.update(buffer, 0, n)
                    total += n
                    progress(total)
                }
            }
        }
        val found = hash?.digest()?.joinToString("") { "%02x".format(it) }
        if (found != null && !found.equals(remote.digest, ignoreCase = true)) {
            part.delete()
            error("File scaricato rovinato o alterato: ${to.name}")
        }
        to.delete()
        check(part.renameTo(to)) { "Non riesco a salvare ${to.name}" }
    }
}

fun <T> JSONArray.map(f: (JSONObject) -> T): List<T> = (0 until length()).map { f(getJSONObject(it)) }
fun JSONArray.strings(): List<String> = (0 until length()).map { getString(it) }
