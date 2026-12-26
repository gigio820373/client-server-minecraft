package dev.cairn.android

import java.io.File
import java.io.InputStream
import java.util.zip.ZipInputStream

object WorldZip {
    private const val LIMIT = 6L * 1024 * 1024 * 1024

    /** Writes a .zip inside [target] and nowhere else. */
    fun unpack(input: InputStream, target: File) {
        val root = target.canonicalPath + File.separator
        var total = 0L
        ZipInputStream(input.buffered()).use { zip ->
            val buffer = ByteArray(65536)
            while (true) {
                val entry = zip.nextEntry ?: break
                val out = File(target, entry.name.replace('\\', '/'))
                require(out.canonicalPath.startsWith(root)) { "Il file .zip non è sicuro" }
                if (entry.isDirectory) continue
                out.parentFile!!.mkdirs()
                out.outputStream().use { file ->
                    while (true) {
                        val n = zip.read(buffer)
                        if (n < 0) break
                        total += n
                        require(total <= LIMIT) { "Il mondo è troppo grande" }
                        file.write(buffer, 0, n)
                    }
                }
            }
        }
    }
}
