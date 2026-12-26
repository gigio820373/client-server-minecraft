package dev.cairn.android

import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

/** On a real Android: Java runs, a server is downloaded, starts, answers and stops. */
@RunWith(AndroidJUnit4::class)
class ServerTest {
    private val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as App

    private fun waitFor(seconds: Int, what: String, done: () -> Boolean) {
        repeat(seconds) {
            if (done()) return
            Thread.sleep(1000)
        }
        app.engine.console().takeLast(60).forEach { Log.e("CairnTest", it) }
        throw AssertionError("$what: ${app.engine.error}")
    }

    @Test
    fun javaRuns() {
        val p = Jre(app).process(app.filesDir, listOf("-version")).start()
        val out = p.inputStream.bufferedReader().readText()
        Log.i("CairnTest", out)
        assertTrue(out, p.waitFor() == 0 && "25" in out)
    }

    /** Starts a real Minecraft server: only for whoever accepted https://aka.ms/MinecraftEULA. */
    private fun run(type: String) {
        assumeTrue("acceptEula", InstrumentationRegistry.getArguments().getString("acceptEula") == "true")
        val engine = app.engine
        val version = Providers.versions(type).first { v -> runCatching { Providers.plan(type, v) }.isSuccess }
        Log.i("CairnTest", "$type $version")
        engine.create("prova-$type", type, version, 1024, true)
        waitFor(900, "creazione $type") { engine.busy == null }
        assertTrue(engine.error, engine.error == null)
        val server = engine.store.list().first { it.name == "prova-$type" }
        val plugins = java.io.File(engine.store.game(server.id), "plugins")
        if (type == "paper") {
            Addons.playit(plugins, app.assets.open("playit.jar"))
            Addons.chunky(plugins, type, version)
        }
        engine.start(server.id)
        waitFor(900, "avvio $type") { engine.state == Engine.State.RUNNING || engine.state == Engine.State.STOPPED }
        assertTrue(engine.error + engine.console().takeLast(30), engine.state == Engine.State.RUNNING)
        if (type == "paper") {
            waitFor(90, "playit non mostra il link") { engine.console().any { "playit.gg" in it } }
            engine.console().filter { "playit" in it.lowercase() }.forEach { Log.i("CairnTest", it) }
        }
        if (type == "paper") {
            engine.command("chunky radius 100")
            engine.command("chunky start")
            waitFor(300, "Chunky non finisce") { engine.console().any { "Task finished" in it } }
        }
        engine.backup(server.id)
        assertTrue(Backups.list(engine.store.backups(server.id)).isNotEmpty())
        engine.stop()
        waitFor(120, "arresto $type") { engine.state == Engine.State.STOPPED }
    }

    @Test fun paper() = run("paper")

    @Test fun fabric() = run("fabric")

    /** What Android keeps private and whether files can take each other's place there. */
    @Test
    fun backupAndRestoreOnTheDevice() {
        val home = java.io.File(app.filesDir, "prova-backup").apply { deleteRecursively() }
        try {
            val game = java.io.File(home, "game")
            val level = java.io.File(game, "world/level.dat")
            level.parentFile!!.mkdirs()
            level.writeText("uno")
            val backup = Backups.create(game, java.io.File(home, "backups"))
            level.writeText("due")
            Backups.restore(backup, game, java.io.File(home, "backups"))
            assertTrue(level.readText(), level.readText() == "uno")
            assertTrue(home.list()!!.none { it.startsWith("restore") })
        } finally {
            home.deleteRecursively()
        }
    }
}
