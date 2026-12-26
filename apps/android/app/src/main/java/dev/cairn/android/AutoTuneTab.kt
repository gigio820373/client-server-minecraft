package dev.cairn.android

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt

@Composable
private fun Toggle(label: String, on: Boolean, change: (Boolean) -> Unit) =
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f))
        Switch(on, change)
    }

@Composable
private fun Dial(label: String, value: Int, range: IntRange, step: Int, done: (Int) -> Unit) {
    var now by remember(value) { mutableIntStateOf(value) }
    Note("$label: $now")
    Slider(now.toFloat(), { now = (it / step).roundToInt() * step }, valueRange = range.first.toFloat()..range.last.toFloat(),
        onValueChangeFinished = { done(now) })
}

private fun ms(value: Float?) = value?.let { "%.1f ms".format(it) } ?: "non disponibile"

@Composable
fun AutoTuneTab(engine: Engine, server: Server, tick: Int, stopped: Boolean, running: Boolean) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val choices = remember(server.id, tick) { engine.choices(server.id) }
    var device by remember { mutableStateOf(emptyList<String>()) }
    var plan by remember(server.id, server.memoryMb) { mutableStateOf<AutoTune.Plan?>(null) }
    var note by remember { mutableStateOf("") }
    var scenario by remember { mutableStateOf(Benchmark.SCENARIOS[0]) }
    val results = remember(server.id, tick) { engine.results(server.id) }
    fun choose(next: AutoTune.Choices) {
        engine.setChoices(server.id, next)
        plan = null
        note = ""
    }
    fun attempt(work: () -> String) {
        note = runCatching(work).getOrElse { it.message ?: "Non riuscito" }
    }

    Column(Modifier.verticalScroll(rememberScrollState())) {
        Box1 {
            Text("Dispositivo", fontWeight = FontWeight.Bold)
            Note("Memoria consigliata per il server: ${engine.suggestedMemoryMb()} MB · impostata: ${server.memoryMb} MB")
            Button({ device = Device.describe(context) }) { Text("Analizza dispositivo") }
            device.forEach { Note(it) }
        }
        Box1 {
            Text("Come regolare", fontWeight = FontWeight.Bold)
            Chips(AutoTune.Mode.entries.map { it.label }, choices.mode.label) { label ->
                choose(choices.copy(mode = AutoTune.Mode.entries.first { it.label == label }))
            }
            Toggle("Preserva vanilla", choices.preserveVanilla) { choose(choices.copy(preserveVanilla = it)) }
            Note(if (choices.preserveVanilla) "Non cambio nulla che tocchi farm, mob e redstone."
                else "Posso ridurre mob e distanze: il gioco cambia un po'. Ogni modifica è spiegata qui sotto.")
            if (choices.mode == AutoTune.Mode.CUSTOM) {
                Dial("Memoria (MB)", choices.memoryMb.takeIf { it > 0 } ?: server.memoryMb, 768..maxOf(1024, engine.totalMemoryMb() * 6 / 10), 128) { choose(choices.copy(memoryMb = it)) }
                Dial("Distanza visiva", choices.viewDistance.takeIf { it > 0 } ?: 8, 3..16, 1) { choose(choices.copy(viewDistance = it)) }
                Dial("Distanza di simulazione", choices.simulationDistance.takeIf { it > 0 } ?: 5, 3..12, 1) { choose(choices.copy(simulationDistance = it)) }
            }
            Button({
                note = ""
                scope.launch { plan = withContext(Dispatchers.IO) { runCatching { engine.plan(server.id) }.getOrNull() } }
            }) { Text("Ottimizza") }
            plan?.let { p ->
                Text(if (p.changes.isEmpty()) "Le impostazioni sono già quelle consigliate." else "Modifiche proposte", fontWeight = FontWeight.Bold)
                p.changes.forEach { c ->
                    Text("${c.label}: ${c.old ?: "predefinito"} → ${c.new}")
                    Note(c.reason)
                    c.gameplay?.let { Text("⚠ $it", color = MaterialTheme.colorScheme.error) }
                }
                p.notes.forEach { Note(it) }
                if (p.changes.isNotEmpty()) {
                    Note("Si applicano al prossimo avvio. Prima salvo una copia delle impostazioni di ora.")
                    Button({ attempt { engine.apply(server.id, p).also { plan = null } } }, enabled = stopped) { Text("Applica modifiche") }
                    if (!stopped) Note("Ferma il server per applicarle.")
                }
            }
            OutlinedButton({ attempt { engine.restorePrevious(server.id).also { plan = null } } },
                enabled = stopped && remember(tick, note) { Configs.snapshots(engine.store.home(server.id)).isNotEmpty() }) {
                Text("Ripristina configurazione precedente")
            }
            if (note.isNotEmpty()) Note(note)
        }
        Box1 {
            Text("Controllo mentre si gioca", fontWeight = FontWeight.Bold)
            Toggle("Regola da solo", choices.dynamic) { choose(choices.copy(dynamic = it)) }
            Note("Con Paper e Purpur abbassa e rialza le distanze; con tutti mette in pausa la generazione del mondo e rimanda i backup se il server è in affanno. Non ferma mai il server. Vale dal prossimo avvio, da Minecraft 1.20.3.")
            Dial("Riduco i lavori oltre (ms per tick)", choices.reduceMs, 25..48, 1) { choose(choices.copy(reduceMs = it, protectMs = maxOf(choices.protectMs, it + 2))) }
            Dial("Proteggo il server oltre (ms per tick)", choices.protectMs, 27..60, 1) { choose(choices.copy(protectMs = maxOf(it, choices.reduceMs + 2))) }
            if (running) engine.load?.let { load ->
                Note("Ora: ${load.label}" + (engine.distances?.let { " · distanze ${it.view}/${it.simulation}" } ?: ""))
            }
        }
        Box1 {
            Text("Benchmark", fontWeight = FontWeight.Bold)
            Note("Osserva il server acceso senza aggiungere carico. Prepara tu la situazione e scegli quale stai misurando.")
            Chips(Benchmark.SCENARIOS, scenario) { scenario = it }
            val busy = engine.measuring
            if (busy != null) Note(busy) else Row {
                Button({ engine.benchmark(scenario, 60) }, enabled = running) { Text("Esegui 1 min") }
                TextButton({ engine.benchmark(scenario, 300) }, enabled = running) { Text("5 minuti") }
            }
            if (!running) Note("Avvia il server per misurarlo.")
            results.take(2).forEachIndexed { i, r ->
                Text(if (i == 0) "Ultima misura" else "Quella di prima", fontWeight = FontWeight.Bold, modifier = Modifier.padding(top = 8.dp))
                Note("${r.scenario} · ${r.seconds} s · giocatori: ${r.players}")
                Note("TPS: ${r.tps?.let { "%.1f".format(it) } ?: "non disponibile"} · tick medio ${ms(r.tickAverage)} · 95% ${ms(r.tickP95)} · peggiore ${ms(r.tickWorst)}")
                Note("CPU ${r.cpu?.let { "$it%" } ?: "?"} · RAM massima ${r.memoryPeakMb?.let { "$it MB" } ?: "?"} · pause di Java ${r.gcPauses?.let { "$it (${r.gcTotalMs?.roundToInt()} ms)" } ?: "?"}")
            }
            if (results.size > 1 && results[0].scenario != results[1].scenario) Note("Le due misure sono di situazioni diverse: il confronto vale poco.")
        }
    }
}
