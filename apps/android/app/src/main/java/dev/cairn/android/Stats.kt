package dev.cairn.android

import android.system.Os
import android.system.OsConstants
import java.io.File

/** How much the running server takes. It is our own child process, so /proc may be read. */
class Stats {
    data class Sample(val cpuPercent: Int, val memoryMb: Int)

    private var lastTicks = 0L
    private var lastAt = 0L

    private class Child(val ticks: Long, val memoryMb: Int)

    private fun children(): List<Child> = File("/proc").listFiles().orEmpty()
        .filter { it.name.all(Char::isDigit) }
        .mapNotNull { dir ->
            runCatching {
                // The name in the second field may hold spaces: count from the closing bracket.
                val fields = File(dir, "stat").readText().substringAfterLast(')').trim().split(' ')
                if (fields[1].toInt() != android.os.Process.myPid()) return@runCatching null
                val kb = File(dir, "status").readLines().firstOrNull { it.startsWith("VmRSS:") }
                    ?.filter(Char::isDigit)?.toLong() ?: 0L
                Child(fields[11].toLong() + fields[12].toLong(), (kb / 1024).toInt())
            }.getOrNull()
        }

    /** Null when there is no server process to measure. */
    fun read(): Sample? {
        val server = children().maxByOrNull { it.memoryMb } ?: return null
        val now = System.nanoTime()
        val perSecond = Os.sysconf(OsConstants._SC_CLK_TCK).coerceAtLeast(1L)
        val seconds = (now - lastAt) / 1e9
        val cores = Runtime.getRuntime().availableProcessors()
        val cpu = if (lastAt == 0L || seconds <= 0) 0
        else (100.0 * (server.ticks - lastTicks) / perSecond / seconds / cores).toInt().coerceIn(0, 100)
        lastTicks = server.ticks
        lastAt = now
        return Sample(cpu, server.memoryMb)
    }
}
