package dev.cairn.android

import java.io.DataInputStream
import java.io.File
import java.util.zip.GZIPInputStream

/** What `level.dat` says about a world. Anything a version does not write is null. */
data class Level(val version: String?, val seed: Long?) {
    companion object {
        /** Minecraft's own limit: a file nested deeper is a trap. */
        private const val DEEPEST = 512
        private const val LARGEST = 64L * 1024 * 1024

        /** Throws for anything a Java server could not open. */
        fun read(world: File): Level {
            val file = File(world, "level.dat")
            require(file.isFile) { "Qui non c'è un mondo: manca level.dat" }
            val gzip = file.inputStream().use { it.read() == 0x1f && it.read() == 0x8b }
            require(gzip || !File(world, "db").isDirectory) { "È un mondo Bedrock: un server Java non lo può aprire" }
            require(gzip) { "Il mondo è rovinato (level.dat)" }
            val found = HashMap<String, Any>()
            try {
                // The file itself is closed too when it turns out not to be compressed.
                file.inputStream().use { raw ->
                    val input = DataInputStream(Limited(GZIPInputStream(raw.buffered())).buffered())
                    check(input.readByte().toInt() == 10)
                    input.readUTF()
                    compound(input, "", 0, found)
                }
            } catch (e: Exception) {
                throw IllegalArgumentException("Il mondo è rovinato (level.dat)", e)
            }
            return Level(
                found["/Data/Version/Name"] as? String,
                (found["/Data/WorldGenSettings/seed"] ?: found["/Data/RandomSeed"]) as? Long,
            )
        }

        private class Limited(private val source: java.io.InputStream) : java.io.InputStream() {
            private var left = LARGEST
            override fun read(): Int = source.read().also { count(1) }
            override fun read(b: ByteArray, off: Int, len: Int): Int = source.read(b, off, len).also { count(it) }
            private fun count(n: Int) {
                left -= n
                check(left > 0) { "troppo grande" }
            }
        }

        private fun compound(input: DataInputStream, path: String, depth: Int, found: MutableMap<String, Any>) {
            check(depth < DEEPEST)
            while (true) {
                val type = input.readByte().toInt()
                if (type == 0) return
                value(input, type, "$path/${input.readUTF()}", depth + 1, found)
            }
        }

        private fun skip(input: DataInputStream, bytes: Long) {
            check(bytes >= 0)
            var left = bytes
            while (left > 0) {
                val n = input.skip(left)
                if (n > 0) left -= n else { input.readByte(); left-- }
            }
        }

        private fun value(input: DataInputStream, type: Int, path: String, depth: Int, found: MutableMap<String, Any>) {
            when (type) {
                1 -> skip(input, 1)
                2 -> skip(input, 2)
                3, 5 -> skip(input, 4)
                4 -> found[path] = input.readLong()
                6 -> skip(input, 8)
                7 -> skip(input, input.readInt().toLong())
                8 -> found[path] = input.readUTF()
                9 -> {
                    check(depth < DEEPEST)
                    val inner = input.readByte().toInt()
                    // Places in a list have no name of their own, and nothing here needs them.
                    repeat(input.readInt()) { value(input, inner, "", depth + 1, HashMap()) }
                }
                10 -> compound(input, path, depth, found)
                11 -> skip(input, input.readInt() * 4L)
                12 -> skip(input, input.readInt() * 8L)
                else -> error("tag $type")
            }
        }

        private fun parts(version: String) = version.split('.').map { it.toIntOrNull() ?: return null }.takeIf { it.size >= 2 }

        /** [a] against [b]; null for snapshots, which have no place in the order. */
        fun compare(a: String, b: String): Int? {
            val (x, y) = (parts(a) ?: return null) to (parts(b) ?: return null)
            for (i in 0 until maxOf(x.size, y.size)) {
                val order = x.getOrElse(i) { 0 }.compareTo(y.getOrElse(i) { 0 })
                if (order != 0) return order
            }
            return 0
        }
    }
}
