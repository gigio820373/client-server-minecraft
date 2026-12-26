package dev.cairn.android

/** Where each kind of server comes from. The same services the computer version uses. */
object Providers {
    val types = listOf("paper", "purpur", "vanilla", "folia", "fabric", "quilt", "neoforge", "forge")
    fun plugins(type: String) = type == "paper" || type == "purpur"

    private const val MANIFEST = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"
    private const val FILL = "https://fill.papermc.io/v3/projects"
    private const val PURPUR = "https://api.purpurmc.org/v2/purpur"

    private fun safe(v: String): String {
        require(v.isNotEmpty() && !v.startsWith("-") && v.all { it.isLetterOrDigit() || it in ".-+_" }) { "Versione non valida" }
        return v
    }

    /** Mojang releases from 1.20.5 on, newest first: the ones Java 25 runs well. */
    private fun releases(): List<String> {
        val all = Net.json(MANIFEST).getJSONArray("versions").map { it }
            .filter { it.getString("type") == "release" }.map { it.getString("id") }
        val oldest = all.indexOf("1.20.5")
        return if (oldest >= 0) all.take(oldest + 1) else all
    }

    fun versions(type: String): List<String> {
        val releases = releases()
        return when (type) {
            "paper", "folia" -> {
                val groups = Net.json("$FILL/$type").getJSONObject("versions")
                val known = groups.keys().asSequence().flatMap { groups.getJSONArray(it).strings().asSequence() }.toSet()
                releases.filter { it in known }
            }
            "purpur" -> {
                val known = Net.json(PURPUR).getJSONArray("versions").strings().toSet()
                releases.filter { it in known }
            }
            else -> releases
        }
    }

    private fun maven(url: String) = Remote(url, "SHA-1", Net.text("$url.sha1").trim().split(Regex("\\s+"))[0])

    private fun key(v: String) = v.split(Regex("[^0-9]+")).filter { it.isNotEmpty() }.map { it.toLong() }
    private fun newest(list: List<String>): String? {
        val order = Comparator<String> { a, b ->
            val x = key(a)
            val y = key(b)
            (0 until maxOf(x.size, y.size)).map { (x.getOrNull(it) ?: 0L).compareTo(y.getOrNull(it) ?: 0L) }.firstOrNull { it != 0 } ?: 0
        }
        val stable = list.filter { v -> listOf("beta", "alpha", "rc", "pre").none { it in v } }
        return (stable.ifEmpty { list }).maxWithOrNull(order)
    }

    /** What to download, and the installer's arguments when the download is an installer. */
    data class Plan(val file: Remote, val installer: List<String>? = null)

    fun plan(type: String, version: String): Plan {
        safe(version)
        return when (type) {
            "vanilla" -> {
                val entry = Net.json(MANIFEST).getJSONArray("versions").map { it }.first { it.getString("id") == version }
                val server = Net.json(entry.getString("url")).getJSONObject("downloads").getJSONObject("server")
                Plan(Remote(server.getString("url"), "SHA-1", server.getString("sha1")))
            }
            "paper", "folia" -> {
                val build = Net.array("$FILL/$type/versions/$version/builds").map { it }
                    .filter { it.getString("channel") == "STABLE" }.maxByOrNull { it.getInt("id") }
                    ?: error("Non c'è ancora una versione stabile di $type per $version: scegli quella prima.")
                val jar = build.getJSONObject("downloads").getJSONObject("server:default")
                Plan(Remote(jar.getString("url"), "SHA-256", jar.getJSONObject("checksums").getString("sha256")))
            }
            "purpur" -> {
                val build = Net.json("$PURPUR/$version/latest")
                check(build.getString("result") == "SUCCESS") { "L'ultima build di Purpur è rotta" }
                Plan(Remote("$PURPUR/$version/${safe(build.getString("build"))}/download", "MD5", build.getString("md5")))
            }
            "fabric" -> {
                val meta = "https://meta.fabricmc.net/v2/versions"
                val loader = safe(Net.array("$meta/loader/$version").getJSONObject(0).getJSONObject("loader").getString("version"))
                val installer = safe(Net.array("$meta/installer").map { it }.first { it.getBoolean("stable") }.getString("version"))
                Plan(
                    maven("https://maven.fabricmc.net/net/fabricmc/fabric-installer/$installer/fabric-installer-$installer.jar"),
                    listOf("server", "-mcversion", version, "-loader", loader, "-downloadMinecraft", "-dir", "."),
                )
            }
            "quilt" -> {
                val meta = "https://meta.quiltmc.org/v3/versions"
                val loaders = Net.array("$meta/loader/$version").map { it.getJSONObject("loader").getString("version") }
                val loader = safe(newest(loaders) ?: error("Quilt non supporta $version"))
                Plan(
                    maven(Net.array("$meta/installer").getJSONObject(0).getString("url")),
                    listOf("install", "server", version, loader, "--download-server", "--install-dir=."),
                )
            }
            "forge" -> {
                val promos = Net.json("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json").getJSONObject("promos")
                val loader = safe(promos.optString("$version-recommended").ifEmpty { promos.optString("$version-latest") }.ifEmpty { error("Forge non supporta $version") })
                val full = "$version-$loader"
                Plan(maven("https://maven.minecraftforge.net/net/minecraftforge/forge/$full/forge-$full-installer.jar"), listOf("--installServer", "."))
            }
            "neoforge" -> {
                val p = version.split(".")
                val prefix = when {
                    p[0] == "1" -> "${p[1]}.${p.getOrElse(2) { "0" }}."
                    p.size == 2 -> "$version.0."
                    else -> "$version."
                }
                val all = Net.json("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge").getJSONArray("versions").strings()
                val loader = safe(newest(all.filter { it.startsWith(prefix) }) ?: error("NeoForge non supporta $version"))
                Plan(maven("https://maven.neoforged.net/releases/net/neoforged/neoforge/$loader/neoforge-$loader-installer.jar"), listOf("--installServer", "."))
            }
            else -> error("Tipo di server sconosciuto")
        }
    }
}
