package dev.cairn.android

import android.content.Context
import android.os.Build
import org.tukaani.xz.XZInputStream
import java.io.File
import java.util.zip.ZipInputStream

/** Java for Android, shipped inside the app and unpacked at the first use. */
class Jre(private val context: Context) {
    private val home = File(context.filesDir, "jre")
    private val stamp = File(home, ".version")

    @Synchronized
    fun ensure() {
        @Suppress("DEPRECATION")
        val version = context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime.toString()
        if (stamp.exists() && stamp.readText() == version) return
        home.deleteRecursively()
        // The first of the processor's kinds the app carries a Java for.
        val packed = context.assets.list("").orEmpty()
        val asset = Build.SUPPORTED_ABIS.map { "jre-$it.zip.xz" }.firstOrNull { it in packed }
            ?: error("Questo processore non è supportato")
        ZipInputStream(XZInputStream(context.assets.open(asset).buffered()).buffered()).use { zip ->
            while (true) {
                val entry = zip.nextEntry ?: break
                val out = File(home, entry.name)
                check(out.canonicalPath.startsWith(home.canonicalPath + File.separator))
                if (entry.isDirectory) continue
                out.parentFile!!.mkdirs()
                out.outputStream().use { zip.copyTo(it) }
            }
        }
        File(home, "bin/java").setExecutable(true)
        File(home, "lib/jspawnhelper").setExecutable(true)
        stamp.writeText(version)
    }

    /** A Java process running in [dir], with its error output joined to the normal one. */
    fun process(dir: File, args: List<String>): ProcessBuilder {
        ensure()
        val tmp = File(context.cacheDir, "tmp").apply { mkdirs() }
        val command = listOf(
            File(home, "bin/java").path,
            "-Djava.io.tmpdir=${tmp.path}",
            "-Duser.home=${context.filesDir.path}",
            "-Djavax.net.ssl.trustStore=${File(home, "lib/security/cacerts").path}",
            "-Djna.tmpdir=${tmp.path}",
            "-Dio.netty.transport.noNative=true",
            "-Dterminal.jline=false",
            "-Dterminal.ansi=false",
        ) + args
        val builder = ProcessBuilder(command).directory(dir).redirectErrorStream(true)
        builder.environment().apply {
            put("JAVA_HOME", home.path)
            put("LD_LIBRARY_PATH", listOf("lib", "lib/server", "termux-lib").joinToString(":") { File(home, it).path })
            put("HOME", context.filesDir.path)
            put("TMPDIR", tmp.path)
        }
        return builder
    }
}
