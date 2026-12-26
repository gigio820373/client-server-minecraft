package dev.cairn.android

import dev.cairn.android.AutoTune.Choices
import dev.cairn.android.AutoTune.Distances
import dev.cairn.android.AutoTune.Facts
import dev.cairn.android.AutoTune.Hardware
import dev.cairn.android.AutoTune.Mode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

private fun device(totalMb: Int, threads: Int = 8, fast: Int? = 4, is64: Boolean = true, available: Int? = null, hot: Boolean? = false) =
    Hardware("aarch64", is64, threads, fast, fast?.let { threads - it }, totalMb, available, false, 20_000, hot, false)

private val cheap = device(3700)
private val middle = device(7400)
private val strong = device(11_500)
private val paper = Facts("paper", 1024, 0, 0, 100)
private val nothing: (String, List<String>) -> String? = { _, _ -> null }

class AutoTuneTest {
    private fun temp() = Files.createTempDirectory("cairn").toFile()

    @Test fun levels() {
        assertEquals(AutoTune.Level.LOW, cheap.level())
        assertEquals(AutoTune.Level.MEDIUM, middle.level())
        assertEquals(AutoTune.Level.HIGH, strong.level())
        assertEquals(AutoTune.Level.LOW, device(11_500, is64 = false).level())
        assertEquals(4, device(8000, fast = null).usableFastCores)
    }

    @Test fun memoryNeverStarvesTheDevice() {
        for (total in listOf(2800, 3700, 5600, 7400, 11_500, 15_500)) for (mode in Mode.entries) {
            val heap = AutoTune.memoryMb(device(total), mode, Facts("forge", 0, 200, 40, 9000))
            assertTrue("$total $mode $heap", heap >= 768 && (heap == 768 || heap * 1.25 + 250 + 1500 <= total))
        }
        assertTrue(AutoTune.memoryMb(device(11_500, is64 = false), Mode.PERFORMANCE, paper) <= 1024)
        assertTrue(AutoTune.memoryCeilingMb(device(11_500, available = 1800)) < AutoTune.memoryCeilingMb(strong))
    }

    @Test fun customMemoryIsCapped() {
        val plan = AutoTune.plan(cheap, Choices(Mode.CUSTOM, memoryMb = 9000), paper, nothing)
        assertEquals(AutoTune.memoryCeilingMb(cheap), plan.memoryMb)
        assertTrue(plan.notes.any { "ridotta" in it })
    }

    @Test fun workers() {
        assertNull(AutoTune.chunkWorkers(strong, Mode.AUTO))
        assertEquals(1, AutoTune.chunkWorkers(strong, Mode.BATTERY))
        assertEquals(3, AutoTune.chunkWorkers(strong, Mode.PERFORMANCE))
        assertEquals(4, AutoTune.chunkWorkers(device(15_000, threads = 16, fast = 12), Mode.PERFORMANCE))
    }

    @Test fun preserveVanillaTouchesNothingThatChangesFarms() {
        for (mode in listOf(Mode.AUTO, Mode.BALANCED, Mode.PERFORMANCE, Mode.BATTERY)) {
            val plan = AutoTune.plan(cheap, Choices(mode), paper, nothing)
            assertTrue(plan.changes.none { it.file == "bukkit.yml" || it.file == "spigot.yml" })
            assertTrue(plan.changes.none { it.label == "simulation-distance" || it.label == "pause-when-empty-seconds" })
            assertTrue(plan.changes.all { it.gameplay == null })
        }
    }

    @Test fun gameplayChangesAreExplained() {
        val plan = AutoTune.plan(cheap, Choices(preserveVanilla = false), paper, nothing)
        val risky = plan.changes.filter { it.file == "spigot.yml" || it.file == "bukkit.yml" || it.label == "simulation-distance" }
        assertTrue(risky.isNotEmpty())
        assertTrue(risky.all { !it.gameplay.isNullOrBlank() })
    }

    @Test fun moddedServersGetNoPaperSettings() {
        for (type in listOf("fabric", "forge", "neoforge", "quilt", "vanilla", "folia")) {
            val plan = AutoTune.plan(cheap, Choices(Mode.PERFORMANCE, preserveVanilla = false), paper.copy(type = type), nothing)
            assertTrue(type, plan.changes.all { it.file == AutoTune.PROPERTIES || it.file == AutoTune.MEMORY_FILE })
        }
    }

    @Test fun workerThreadsOnlyWhenTheServerAlreadyWroteThem() {
        val choices = Choices(Mode.PERFORMANCE)
        assertTrue(AutoTune.plan(strong, choices, paper, nothing).changes.none { it.file.endsWith("paper-global.yml") })
        val plan = AutoTune.plan(strong, choices, paper) { file, _ -> if (file.endsWith("paper-global.yml")) "-1" else null }
        assertNotNull(plan.changes.firstOrNull { it.file.endsWith("paper-global.yml") })
    }

    @Test fun nothingToChangeTheSecondTime() {
        val dir = temp()
        val first = AutoTune.plan(middle, Choices(), paper, nothing)
        first.changes.filter { it.file != AutoTune.MEMORY_FILE }.forEach { Configs.write(File(dir, it.file), it.key, it.new) }
        val second = AutoTune.plan(middle, Choices(), paper.copy(memoryMb = first.memoryMb)) { f, k -> Configs.read(File(dir, f), k) }
        assertEquals(emptyList<AutoTune.Change>(), second.changes)
    }

    @Test fun msptThresholds() {
        val c = Choices()
        assertEquals(AutoTune.Load.EASY, AutoTune.load(12f, c))
        assertEquals(AutoTune.Load.NORMAL, AutoTune.load(30f, c))
        assertEquals(AutoTune.Load.BUSY, AutoTune.load(40f, c))
        assertEquals(AutoTune.Load.OVERLOAD, AutoTune.load(47f, c))
    }

    @Test fun governorWaitsThenLowersTheViewOnly() {
        val g = AutoTune.Governor(Distances(8, 5), Choices())
        var at = 0L
        repeat(5) { assertNull(g.observe(48f, false, at)); at += 15_000 }
        assertEquals(Distances(7, 5), g.observe(48f, false, at))
        // Quiet for two minutes, then again.
        repeat(7) { at += 15_000; assertNull(g.observe(48f, false, at)) }
        at += 15_000
        assertEquals(Distances(6, 5), g.observe(48f, false, at))
    }

    @Test fun governorIgnoresOneSpikeAndNeverExceedsTheStart() {
        val g = AutoTune.Governor(Distances(8, 5), Choices())
        var at = 0L
        for (ms in listOf(10f, 10f, 80f, 10f, 10f, 10f, 10f, 10f, 10f, 10f, 10f, 10f)) {
            assertNull(g.observe(ms, false, at))
            at += 15_000
        }
        assertEquals(Distances(8, 5), g.now)
    }

    @Test fun governorHasAFloorAndRecovers() {
        val g = AutoTune.Governor(Distances(6, 5), Choices(preserveVanilla = false))
        var at = 0L
        repeat(120) { g.observe(60f, false, at); at += 15_000 }
        assertEquals(Distances(4, 3), g.now)
        repeat(200) { g.observe(8f, false, at); at += 15_000 }
        assertEquals(Distances(6, 5), g.now)
    }

    @Test fun choicesSurviveAndBadFilesGiveDefaults() {
        val file = File(temp(), "autotune/scelte.txt")
        assertEquals(Choices(), AutoTune.readChoices(file))
        val mine = Choices(Mode.BATTERY, false, true, 1536, 6, 4, 30, 40)
        AutoTune.writeChoices(file, mine)
        assertEquals(mine, AutoTune.readChoices(file))
        file.writeText("mode=BOH\nreduceMs=abc\nprotectMs=1\n")
        val read = AutoTune.readChoices(file)
        assertEquals(Mode.AUTO, read.mode)
        assertTrue(read.preserveVanilla && read.protectMs > read.reduceMs)
    }

    @Test fun yamlKeepsEveryOtherLine() {
        val file = File(temp(), "spigot.yml")
        val text = "# mine\nsettings:\n  debug: false\nworld-settings:\n  default:\n    merge-radius:\n      item: 0.5 # raggio\n      exp: -1.0\n    view-distance: default\n"
        file.writeText(text)
        val key = listOf("world-settings", "default", "merge-radius", "item")
        assertEquals("0.5", Configs.read(file, key))
        assertTrue(Configs.write(file, key, "3.5"))
        assertEquals(text.replace("item: 0.5", "item: 3.5"), file.readText())
        assertTrue(Configs.write(file, listOf("world-settings", "default", "entity-activation-range", "animals"), "16"))
        assertEquals("16", Configs.read(file, listOf("world-settings", "default", "entity-activation-range", "animals")))
        assertEquals("false", Configs.read(file, listOf("settings", "debug")))
        assertEquals("-1.0", Configs.read(file, listOf("world-settings", "default", "merge-radius", "exp")))
        // A value where a block was expected: hands off.
        assertFalse(Configs.write(file, listOf("settings", "debug", "deeper"), "1"))
    }

    @Test fun newYamlFile() {
        val file = File(temp(), "bukkit.yml")
        assertTrue(Configs.write(file, listOf("spawn-limits", "monsters"), "30"))
        assertTrue(Configs.write(file, listOf("spawn-limits", "animals"), "6"))
        assertEquals("30", Configs.read(file, listOf("spawn-limits", "monsters")))
        assertEquals("6", Configs.read(file, listOf("spawn-limits", "animals")))
    }

    @Test fun rollback() {
        val home = temp()
        val properties = File(home, "game/server.properties").apply { parentFile!!.mkdirs(); writeText("view-distance=10\n") }
        val world = File(home, "game/world/level.dat").apply { parentFile!!.mkdirs(); writeText("mondo") }
        val copy = Configs.snapshot(home, 1000)
        Configs.write(properties, listOf("view-distance"), "5")
        val created = File(home, "game/bukkit.yml").apply { writeText("x: 1\n") }
        Configs.restore(home, copy)
        assertEquals("view-distance=10\n", properties.readText())
        assertFalse(created.exists())
        assertEquals("mondo", world.readText())
        Configs.snapshot(home, 2000)
        assertEquals("2000", Configs.snapshots(home).first().name)
    }

    @Test fun benchmarkSummary() {
        val gc = Benchmark.gc(listOf(
            "[2.1s][info][gc] GC(0) Pause Young (Normal) (G1 Evacuation Pause) 90M->30M(512M) 12.500ms",
            "[3.0s][info][gc] GC(1) Concurrent Mark Cycle 40.000ms",
            "[4.0s][info][gc] GC(2) Pause Remark 60M->60M(512M) 7,500ms",
        ))
        assertEquals(2, gc.first)
        assertEquals(20f, gc.second, 0.01f)
        val r = Benchmark.summary(5, "Redstone", 60, listOf(
            Benchmark.Sample(20f, 30f, 40, 900, 1), Benchmark.Sample(80f, 90f, null, 1100, 2),
        ), gc)
        assertEquals(50f, r.tickAverage!!, 0.01f)
        assertEquals(90f, r.tickWorst!!, 0.01f)
        assertEquals(1100, r.memoryPeakMb)
        assertEquals(20f, r.tps!!, 0.01f)
        assertNull(Benchmark.summary(6, "x", 60, emptyList(), null).tps)
        val dir = temp()
        Benchmark.save(dir, r)
        assertEquals(listOf(r), Benchmark.list(dir))
    }
}
