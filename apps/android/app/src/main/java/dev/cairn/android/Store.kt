package dev.cairn.android

import org.json.JSONObject
import java.io.File

data class Server(
    val id: String,
    val name: String,
    val type: String,
    val version: String,
    val memoryMb: Int,
    val helper: Boolean = false,
    val backupMinutes: Int = 0,
)

/** One folder per server: server.json is ours, game/ is the server's. */
class Store(val root: File) {
    fun home(id: String) = File(root, "servers/$id")
    fun game(id: String) = File(home(id), "game")
    fun backups(id: String) = File(home(id), "backups")

    fun list(): List<Server> = File(root, "servers").listFiles().orEmpty()
        .mapNotNull { runCatching { read(File(it, "server.json")) }.getOrNull() }
        .sortedBy { it.name.lowercase() }

    /** Present while a server is being made: without it the folder is somebody's world. */
    fun unfinished(id: String) = File(home(id), "creating")

    /** Removes servers whose creation was cut short, as when Android closes the app. */
    fun discardUnfinished() = File(root, "servers").listFiles().orEmpty()
        .filter { unfinished(it.name).exists() && !File(it, "server.json").exists() }
        .forEach { it.deleteRecursively() }

    fun get(id: String) = read(File(home(id), "server.json"))

    private fun read(file: File): Server {
        val j = JSONObject(file.readText())
        return Server(j.getString("id"), j.getString("name"), j.getString("type"), j.getString("version"),
            j.getInt("memory"), j.optBoolean("helper"), j.optInt("backupMinutes"))
    }

    fun save(s: Server) {
        home(s.id).mkdirs()
        File(home(s.id), "server.json").writeSafely(
            JSONObject().put("id", s.id).put("name", s.name).put("type", s.type).put("version", s.version)
                .put("memory", s.memoryMb).put("helper", s.helper).put("backupMinutes", s.backupMinutes).toString()
        )
    }

    fun property(id: String, key: String): String? = File(game(id), "server.properties").takeIf { it.exists() }
        ?.readLines()?.firstOrNull { it.startsWith("$key=") }?.substringAfter('=')

    fun setProperties(id: String, values: Map<String, String>) {
        val file = File(game(id), "server.properties")
        val lines = if (file.exists()) file.readLines().toMutableList() else mutableListOf()
        for ((key, value) in values) {
            require('\n' !in value && '\r' !in value)
            val at = lines.indexOfFirst { it.startsWith("$key=") }
            if (at >= 0) lines[at] = "$key=$value" else lines.add("$key=$value")
        }
        file.writeSafely(lines.joinToString("\n", postfix = "\n"))
    }
}
