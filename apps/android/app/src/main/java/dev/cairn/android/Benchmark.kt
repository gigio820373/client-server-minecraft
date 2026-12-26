package dev.cairn.android

import java.io.File
import java.util.Properties

/** What a measurement of the running server found. Nothing is made up: a missing figure stays null. */
object Benchmark {
    val SCENARIOS = listOf("Server vuoto", "Giocatori", "Farm agricole", "Farm di mob", "Villager", "Redstone", "Tramogge", "Generazione di chunk")

    data class Sample(val tickAverage: Float?, val tickP95: Float?, val cpu: Int?, val memoryMb: Int?, val players: Int)

    data class Result(
        val at: Long,
        val scenario: String,
        val seconds: Int,
        val samples: Int,
        val tickAverage: Float?,
        val tickP95: Float?,
        val tickWorst: Float?,
        val cpu: Int?,
        val memoryPeakMb: Int?,
        val gcPauses: Int?,
        val gcTotalMs: Float?,
        val players: Int,
    ) {
        /** The game runs at most 20 ticks a second; slower only when a tick takes over 50 ms. */
        val tps: Float? get() = tickAverage?.let { if (it <= 50f) 20f else 1000f / it }
    }

    private val pause = Regex("""GC\(\d+\) Pause.* ([0-9]+[.,][0-9]+)ms""")

    /** Pauses and their total from the lines of Java's garbage collector log. */
    fun gc(lines: List<String>): Pair<Int, Float> {
        val times = lines.mapNotNull { pause.find(it)?.groupValues?.get(1)?.replace(',', '.')?.toFloatOrNull() }
        return times.size to times.sum()
    }

    fun summary(at: Long, scenario: String, seconds: Int, samples: List<Sample>, gc: Pair<Int, Float>?): Result {
        fun <T : Number> mean(values: List<T>) = if (values.isEmpty()) null else values.map { it.toFloat() }.average().toFloat()
        val p95 = samples.mapNotNull { it.tickP95 }
        return Result(
            at, scenario, seconds, samples.size,
            mean(samples.mapNotNull { it.tickAverage }),
            mean(p95), p95.maxOrNull(),
            mean(samples.mapNotNull { it.cpu })?.toInt(),
            samples.mapNotNull { it.memoryMb }.maxOrNull(),
            gc?.first, gc?.second,
            samples.maxOfOrNull { it.players } ?: 0,
        )
    }

    fun save(folder: File, r: Result) {
        folder.mkdirs()
        val p = Properties()
        fun put(key: String, value: Any?) { if (value != null) p.setProperty(key, "$value") }
        put("at", r.at); put("scenario", r.scenario); put("seconds", r.seconds); put("samples", r.samples)
        put("tickAverage", r.tickAverage); put("tickP95", r.tickP95); put("tickWorst", r.tickWorst)
        put("cpu", r.cpu); put("memoryPeakMb", r.memoryPeakMb); put("gcPauses", r.gcPauses)
        put("gcTotalMs", r.gcTotalMs); put("players", r.players)
        File(folder, "${r.at}.txt").outputStream().use { p.store(it, "Cairn benchmark") }
    }

    /** Newest first. */
    fun list(folder: File): List<Result> = folder.listFiles().orEmpty().mapNotNull { file ->
        runCatching {
            val p = Properties().apply { file.inputStream().use(::load) }
            fun f(key: String) = p.getProperty(key)?.toFloatOrNull()
            fun i(key: String) = p.getProperty(key)?.toIntOrNull()
            Result(p.getProperty("at").toLong(), p.getProperty("scenario"), i("seconds")!!, i("samples")!!,
                f("tickAverage"), f("tickP95"), f("tickWorst"), i("cpu"), i("memoryPeakMb"), i("gcPauses"),
                f("gcTotalMs"), i("players") ?: 0)
        }.getOrNull()
    }.sortedByDescending { it.at }
}
