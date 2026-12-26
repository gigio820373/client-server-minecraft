package dev.cairn.android

import org.json.JSONObject
import java.io.File
import java.net.URLEncoder
import java.util.zip.ZipFile

/** Plugins, mods and modpacks. */
object Addons {
    fun folder(server: Server, game: File) = File(game, if (Providers.plugins(server.type)) "plugins" else "mods")

    fun list(dir: File): List<File> = dir.listFiles().orEmpty()
        .filter { it.name.endsWith(".jar") || it.name.endsWith(".jar.disabled") }.sortedBy { it.name.lowercase() }

    fun toggle(file: File) {
        val name = if (file.name.endsWith(".disabled")) file.name.removeSuffix(".disabled") else file.name + ".disabled"
        file.renameTo(File(file.parentFile, name))
    }

    /** Geyser, Floodgate and ViaVersion from their publishers: Bedrock players on a Paper server. */
    fun bedrock(plugins: File) {
        for ((project, name) in listOf("geyser" to "Geyser-Spigot.jar", "floodgate" to "floodgate-spigot.jar")) {
            val base = "https://download.geysermc.org/v2/projects/$project"
            val build = Net.json("$base/versions/latest/builds/latest")
            val sha = build.getJSONObject("downloads").getJSONObject("spigot").getString("sha256")
            val url = "$base/versions/${build.getString("version")}/builds/${build.getInt("build")}/downloads/spigot"
            Net.download(Remote(url, "SHA-256", sha), File(plugins, name))
        }
        val query = URLEncoder.encode("[\"paper\"]", "UTF-8")
        val release = Net.array("https://api.modrinth.com/v2/project/viaversion/version?loaders=$query&include_changelog=false")
            .map { it }.first { it.getString("version_type") == "release" }
        val file = release.getJSONArray("files").map { it }.first { it.getBoolean("primary") }
        Net.download(Remote(file.getString("url"), "SHA-512", file.getJSONObject("hashes").getString("sha512")), File(plugins, "ViaVersion.jar"))
    }

    /** playit.gg's own plugin: friends from outside join without opening ports. */
    fun playit(plugins: File) {
        val assets = Net.json("https://api.github.com/repos/playit-cloud/playit-minecraft-plugin/releases/latest").getJSONArray("assets").map { it }
        val jar = assets.firstOrNull { it.getString("name").endsWith(".jar") } ?: error("Plugin playit non trovato")
        val digest = jar.optString("digest").removePrefix("sha256:").takeIf { it.length == 64 }
        Net.download(
            Remote(jar.getString("browser_download_url"), if (digest != null) "SHA-256" else "", digest ?: ""),
            File(plugins, "playit.jar"),
        )
    }

    /** Chunky draws the world in advance, so exploring later costs the server little. */
    fun chunky(dir: File, type: String, version: String) {
        val loader = URLEncoder.encode("[\"$type\"]", "UTF-8")
        val game = URLEncoder.encode("[\"$version\"]", "UTF-8")
        val base = "https://api.modrinth.com/v2/project/chunky/version?loaders=$loader&include_changelog=false"
        val release = Net.array("$base&game_versions=$game").map { it }.firstOrNull() ?: error("Chunky non c'è ancora per $type $version")
        val file = release.getJSONArray("files").map { it }.first { it.getBoolean("primary") }
        Net.download(Remote(file.getString("url"), "SHA-512", file.getJSONObject("hashes").getString("sha512")), File(dir, "Chunky.jar"))
    }

    data class Pack(val type: String, val version: String, val name: String)

    private fun index(zip: ZipFile): JSONObject {
        val entry = zip.getEntry("modrinth.index.json") ?: error("Non è un modpack .mrpack")
        return JSONObject(zip.getInputStream(entry).bufferedReader().readText())
    }

    fun read(mrpack: File): Pack = ZipFile(mrpack).use { zip ->
        val j = index(zip)
        val deps = j.getJSONObject("dependencies")
        val type = when {
            deps.has("fabric-loader") -> "fabric"
            deps.has("quilt-loader") -> "quilt"
            deps.has("neoforge") -> "neoforge"
            deps.has("forge") -> "forge"
            else -> "vanilla"
        }
        Pack(type, deps.getString("minecraft"), j.optString("name", "Modpack"))
    }

    /** Server-side files only, each checked against the pack's SHA-512. */
    fun install(mrpack: File, game: File, progress: (String) -> Unit) {
        val base = game.canonicalPath + File.separator
        ZipFile(mrpack).use { zip ->
            val files = index(zip).getJSONArray("files").map { it }
                .filter { it.optJSONObject("env")?.optString("server") != "unsupported" }
            files.forEachIndexed { i, f ->
                val out = File(game, f.getString("path"))
                require(out.canonicalPath.startsWith(base)) { "Percorso non valido nel modpack" }
                val url = f.getJSONArray("downloads").getString(0)
                val allowed = listOf("https://cdn.modrinth.com/", "https://github.com/", "https://raw.githubusercontent.com/", "https://gitlab.com/")
                require(allowed.any { url.startsWith(it) }) { "Il modpack scarica da un sito non ammesso" }
                progress("Mod ${i + 1} di ${files.size}")
                Net.download(Remote(url, "SHA-512", f.getJSONObject("hashes").getString("sha512")), out)
            }
        }
        // server-overrides wins over overrides.
        for (prefix in listOf("overrides/", "server-overrides/")) Backups.unzip(mrpack.inputStream(), game, prefix)
    }
}
