package dev.cairn.android

import org.json.JSONArray
import org.json.JSONObject

/** One line of `server.properties`, as the computer version describes it. */
class Property(json: JSONObject) {
    val key: String = json.getString("key")
    val group: String = json.getString("group")
    val label: String = json.getString("label")
    val hint: String = json.getString("hint")
    val default: String = json.getString("default")
    val advanced = json.getBoolean("advanced")
    private val since = json.optString("since").takeIf { !json.isNull("since") }
    private val until = json.optString("until").takeIf { !json.isNull("until") }
    private val lockedThere = json.getBoolean("locked")
    private val kind = json.getJSONObject("kind")
    val type: String = kind.getString("type")
    /** Pairs of value and Italian name. */
    val choices: List<Pair<String, String>> = kind.optJSONArray("values")?.let { all ->
        List(all.length()) { i -> all.getJSONArray(i).let { it.getString(0) to it.getString(1) } }
    } ?: emptyList()

    /** On a phone the server is often open to the network: accounts stay checked. */
    val locked get() = lockedThere || key == "online-mode"

    fun existsIn(version: String) =
        (since == null || (Level.compare(version, since) ?: 0) >= 0) && (until == null || (Level.compare(version, until) ?: -1) < 0)

    fun defaultIn(version: String) = if (key == "white-list" && (Level.compare(version, "26.3") ?: -1) >= 0) "true" else default

    /** The value as the file wants it, or an error that says why not. */
    fun check(value: String): String = when (type) {
        "bool" -> value.also { require(it == "true" || it == "false") { "$label: serve sì o no" } }
        "int" -> {
            val number = requireNotNull(value.trim().toLongOrNull()) { "$label: serve un numero" }
            val (min, max) = kind.getLong("min") to kind.getLong("max")
            require(number in min..max) { "$label: deve stare fra $min e $max" }
            number.toString()
        }
        "choice" -> value.also { v -> require(choices.any { it.first == v }) { "$label: scelta sconosciuta" } }
        else -> value.also {
            require(it.length <= kind.getInt("max") && '\n' !in it && '\r' !in it) { "$label: testo troppo lungo o su più righe" }
        }
    }

    companion object {
        /** Written by the engine's own tests from the one list. */
        val all: List<Property> by lazy {
            val text = Property::class.java.getResourceAsStream("/cairn/properties.json")!!.use { it.readBytes().decodeToString() }
            JSONArray(text).let { array -> List(array.length()) { Property(array.getJSONObject(it)) } }
        }

        /** Java's escapes: every version reads them, whatever encoding it expects. */
        fun escape(plain: String) = buildString {
            plain.forEachIndexed { i, c ->
                when {
                    c == '\\' -> append("\\\\")
                    c == ' ' && i == 0 -> append("\\ ")
                    c in ' '..'~' -> append(c)
                    else -> append("\\u%04X".format(c.code))
                }
            }
        }

        fun unescape(raw: String) = buildString {
            var i = 0
            while (i < raw.length) {
                val c = raw[i++]
                if (c != '\\' || i == raw.length) {
                    append(c)
                    continue
                }
                when (val next = raw[i++]) {
                    'u' -> {
                        raw.substring(i, minOf(i + 4, raw.length)).toIntOrNull(16)?.let { append(it.toChar()) }
                        i = minOf(i + 4, raw.length)
                    }
                    'n' -> append('\n')
                    't' -> append('\t')
                    'r' -> append('\r')
                    else -> append(next)
                }
            }
        }
    }
}
