package dev.cairn.android

import java.io.File

/** Reads and changes single values of the server's files, leaving every other line as it was. */
object Configs {
    private class Line(val indent: Int, val key: String, val value: String, val comment: String)

    private fun parse(text: String): Line? {
        val indent = text.indexOfFirst { it != ' ' }
        if (indent < 0 || text[indent] == '#' || text[indent] == '-') return null
        val colon = text.indexOf(':', indent)
        if (colon < 0) return null
        val rest = text.substring(colon + 1)
        val hash = rest.indexOf(" #")
        return Line(indent, text.substring(indent, colon).trim().trim('"', '\''),
            (if (hash < 0) rest else rest.substring(0, hash)).trim(), if (hash < 0) "" else rest.substring(hash))
    }

    /** The line holding [key], or -1. */
    private fun find(lines: List<String>, key: List<String>): Int {
        val path = ArrayList<Pair<Int, String>>()
        lines.forEachIndexed { at, text ->
            val line = parse(text) ?: return@forEachIndexed
            while (path.isNotEmpty() && path.last().first >= line.indent) path.removeAt(path.lastIndex)
            path.add(line.indent to line.key)
            if (path.size == key.size && path.indices.all { path[it].second == key[it] }) return at
        }
        return -1
    }

    fun read(file: File, key: List<String>): String? {
        if (!file.isFile) return null
        val lines = file.readLines()
        if (file.name.endsWith(".properties")) {
            return lines.firstOrNull { it.startsWith("${key.single()}=") }?.substringAfter('=')
        }
        val at = find(lines, key)
        return if (at < 0) null else parse(lines[at])!!.value.takeIf { it.isNotEmpty() }
    }

    /** False when the key is not where expected: the file is then left alone. */
    fun write(file: File, key: List<String>, value: String): Boolean {
        require('\n' !in value && '\r' !in value)
        val properties = file.name.endsWith(".properties")
        val lines = if (file.isFile) file.readLines().toMutableList() else mutableListOf()
        if (properties) {
            val line = "${key.single()}=$value"
            val at = lines.indexOfFirst { it.startsWith("${key.single()}=") }
            if (at >= 0) lines[at] = line else lines.add(line)
        } else {
            val at = find(lines, key)
            if (at >= 0) {
                val line = parse(lines[at])!!
                lines[at] = " ".repeat(line.indent) + lines[at].trim().substringBefore(':') + ": " + value + line.comment
            } else {
                // Add under the deepest block already there; the server fills in the rest.
                var depth = key.size - 1
                var parent = -1
                while (depth > 0) {
                    parent = find(lines, key.subList(0, depth))
                    if (parent >= 0) break
                    depth--
                }
                if (parent >= 0 && parse(lines[parent])!!.value.isNotEmpty()) return false
                var indent = if (parent < 0) 0 else parse(lines[parent])!!.indent + 2
                if (parent >= 0) {
                    // Keep the indentation the block already uses.
                    lines.drop(parent + 1).firstNotNullOfOrNull { parse(it) }
                        ?.takeIf { it.indent > parse(lines[parent])!!.indent }?.let { indent = it.indent }
                }
                val added = (depth until key.size).map { i ->
                    " ".repeat(indent + (i - depth) * 2) + key[i] + if (i == key.lastIndex) ": $value" else ":"
                }
                lines.addAll(if (parent < 0) lines.size else parent + 1, added)
            }
        }
        file.parentFile?.mkdirs()
        val part = File(file.path + ".cairn-part")
        part.writeText(lines.joinToString("\n", postfix = "\n"))
        check(part.renameTo(file)) { "Non riesco a scrivere ${file.name}" }
        return true
    }

    /** The files the tuner may touch, relative to the server's folder. */
    private val FILES = listOf(
        "game/server.properties", "game/bukkit.yml", "game/spigot.yml",
        "game/config/paper-global.yml", "server.json",
    )

    private fun folder(home: File) = File(home, "autotune/prima")

    fun snapshots(home: File): List<File> = folder(home).listFiles().orEmpty()
        .filter { it.isDirectory }.sortedByDescending { it.name.toLongOrNull() ?: 0 }

    /** A copy of the configurations as they are now. */
    fun snapshot(home: File, now: Long): File {
        val dir = File(folder(home), "$now").apply { mkdirs() }
        val absent = StringBuilder()
        for (path in FILES) {
            val file = File(home, path)
            if (file.isFile) file.copyTo(File(dir, path), overwrite = true) else absent.appendLine(path)
        }
        File(dir, "mancanti.txt").writeText(absent.toString())
        return dir
    }

    /** Puts the files back; one that did not exist then is removed. */
    fun restore(home: File, snapshot: File) {
        val absent = File(snapshot, "mancanti.txt").readLines().toSet()
        for (path in FILES) {
            val saved = File(snapshot, path)
            val file = File(home, path)
            if (saved.isFile) saved.copyTo(file, overwrite = true) else if (path in absent) file.delete()
        }
    }
}
