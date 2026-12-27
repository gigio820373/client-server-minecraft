@file:OptIn(ExperimentalLayoutApi::class)

package dev.cairn.android

import android.content.Context
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

@Composable
private fun Small(text: String) = Text(text, color = MaterialTheme.colorScheme.onSurfaceVariant, fontSize = 13.sp)

@Composable
private fun Block(content: @Composable ColumnScope.() -> Unit) =
    Card(Modifier.fillMaxWidth().padding(vertical = 4.dp)) { Column(Modifier.padding(12.dp), content = content) }

@Composable
fun LinkScreen(app: App) {
    var refresh by remember { mutableIntStateOf(0) }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        key(refresh) {
            Block {
                Text("Fai comandare questo dispositivo", fontWeight = FontWeight.Bold)
                Small("Da un altro telefono, iPhone o iPad sulla stessa Wi-Fi: stato, log, avvia e ferma.")
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Switch(app.link.enabled, { app.link.set(it); refresh++ })
                    Text(if (app.link.enabled) "  Attivo" else "  Spento")
                }
                if (app.link.enabled) {
                    Small("Indirizzo: ${app.engine.address(Sealed.PORT.toString())}")
                    SelectionContainer { Text(app.link.code, fontSize = 22.sp, fontFamily = FontFamily.Monospace) }
                    Small("Chi ha il codice può accendere e spegnere i tuoi server.")
                    TextButton({ app.link.newCode(); refresh++ }) { Text("Nuovo codice (scollega tutti)") }
                }
                if (app.link.problem.isNotEmpty()) Small(app.link.problem)
            }
        }
        Commander()
    }
}

@Composable
private fun Commander() {
    val prefs = LocalContext.current.getSharedPreferences("commander", Context.MODE_PRIVATE)
    var address by remember { mutableStateOf(prefs.getString("address", "") ?: "") }
    var code by remember { mutableStateOf(prefs.getString("code", "") ?: "") }
    var servers by remember { mutableStateOf(listOf<JSONObject>()) }
    var log by remember { mutableStateOf("") }
    var watching by remember { mutableStateOf("") }
    var problem by remember { mutableStateOf("") }
    var linked by remember { mutableStateOf(false) }
    var maps by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    suspend fun refresh() = runCatching {
        withContext(Dispatchers.IO) {
            val client = LinkClient(address, code)
            val answer = client.call("list")
            // Only a computer builds worlds, and only from version 0.8.
            maps = answer.optBoolean("maps")
            val array = answer.getJSONArray("servers")
            val lines = if (watching.isEmpty()) "" else client.call("log", watching).getJSONArray("lines")
                .let { a -> (0 until a.length()).joinToString("\n") { a.getString(it) } }
            List(array.length()) { array.getJSONObject(it) } to lines
        }
    }.onSuccess { servers = it.first; log = it.second; problem = "" }.onFailure { problem = it.message ?: "Non raggiungibile" }

    fun order(action: String, id: String) = scope.launch {
        runCatching { withContext(Dispatchers.IO) { LinkClient(address, code).call(action, id) } }
            .onFailure { problem = it.message ?: "Non riuscito" }
        refresh()
    }

    LaunchedEffect(linked, watching) {
        while (linked) {
            refresh()
            delay(3000)
        }
    }

    Block {
        Text("Comanda un altro dispositivo", fontWeight = FontWeight.Bold)
        Small("Sul PC, Mac o tablet accendi il telecomando e copia qui indirizzo e codice.")
        OutlinedTextField(address, { address = it; linked = false }, label = { Text("Indirizzo, es. 192.168.1.20") }, singleLine = true, modifier = Modifier.fillMaxWidth())
        OutlinedTextField(code, { code = it; linked = false }, label = { Text("Codice") }, singleLine = true, modifier = Modifier.fillMaxWidth())
        Button({ prefs.edit().putString("address", address).putString("code", code).apply(); linked = true }) { Text("Collega") }
        if (problem.isNotEmpty()) Text(problem, color = MaterialTheme.colorScheme.error)
    }
    if (linked && maps) MapMaker(address, code)
    servers.forEach { s ->
        val id = s.getString("id")
        val state = s.getString("state")
        Block {
            Text(s.getString("name"), fontWeight = FontWeight.Bold)
            Small("${s.getString("type")} ${s.getString("version")} · " + when (state) {
                "running" -> "acceso, ${s.getInt("players")} giocatori"
                "starting" -> "si sta accendendo"
                "stopping" -> "si sta spegnendo"
                "crashed" -> "bloccato da un errore"
                else -> "spento"
            })
            Row {
                if (state == "stopped" || state == "crashed") Button({ order("start", id) }) { Text("Avvia") }
                else {
                    var sure by remember { mutableStateOf(false) }
                    Button({ if (s.getInt("players") > 0 && !sure) sure = true else order("stop", id) }) {
                        Text(if (sure) "Ci sono giocatori: fermo?" else "Ferma")
                    }
                }
                TextButton({ watching = if (watching == id) "" else id; log = "" }) { Text("Log") }
            }
            if (watching == id) Text(log.ifEmpty { "Niente da mostrare." }, fontSize = 11.sp, fontFamily = FontFamily.Monospace)
        }
    }
}

private data class Place(val name: String, val latitude: Double, val longitude: Double)

/** The computer builds a world from a real place, and keeps it among its own. */
@Composable
private fun MapMaker(address: String, code: String) {
    var words by remember { mutableStateOf("") }
    var places by remember { mutableStateOf(listOf<Place>()) }
    var place by remember { mutableStateOf<Place?>(null) }
    var side by remember { mutableFloatStateOf(1f) }
    var profiles by remember { mutableStateOf(listOf<String>()) }
    var profile by remember { mutableStateOf("") }
    var name by remember { mutableStateOf("") }
    var jobs by remember { mutableStateOf(listOf<JSONObject>()) }
    var problem by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    fun ask(action: String, id: String = "", more: JSONObject? = null, then: (JSONObject) -> Unit = {}) = scope.launch {
        busy = true
        runCatching { withContext(Dispatchers.IO) { LinkClient(address, code).call(action, id, more) } }
            .onSuccess { problem = ""; then(it) }.onFailure { problem = it.message ?: "Non riuscito" }
        busy = false
    }

    LaunchedEffect(address, code) {
        ask("profiles") { answer -> profiles = answer.getJSONArray("profiles").let { a -> List(a.length()) { a.getString(it) } } }
        while (true) {
            runCatching { withContext(Dispatchers.IO) { LinkClient(address, code).call("jobs").getJSONArray("jobs") } }
                .onSuccess { a -> jobs = List(a.length()) { a.getJSONObject(it) }.filter { it.getString("title").startsWith("Mondo dalla mappa") } }
            delay(2000)
        }
    }

    Block {
        Text("Crea un mondo da un posto vero", fontWeight = FontWeight.Bold)
        Small("Lo costruisce il computer con Arnis e lo mette nei suoi mondi. I tuoi server non cambiano.")
        OutlinedTextField(words, { words = it }, label = { Text("Città, via o luogo") }, singleLine = true, modifier = Modifier.fillMaxWidth())
        Button({
            ask("places", more = JSONObject().put("words", words)) { answer ->
                val found = answer.getJSONArray("places")
                places = List(found.length()) { i ->
                    val item = found.getJSONObject(i)
                    val b = item.getJSONArray("bounds")
                    Place(item.getString("name"), (b.getDouble(0) + b.getDouble(2)) / 2, (b.getDouble(1) + b.getDouble(3)) / 2)
                }
                place = null
                if (places.isEmpty()) problem = "Nessun posto trovato."
            }
        }, enabled = !busy && words.trim().length >= 2) { Text("Cerca") }
        places.forEach { p ->
            // The whole line answers to a finger, not only the small circle.
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(place == p, role = Role.RadioButton) {
                place = p
                name = p.name.substringBefore(',')
            }, verticalAlignment = Alignment.CenterVertically) {
                RadioButton(place == p, null, Modifier.padding(end = 10.dp))
                Small(p.name)
            }
        }
        place?.let { chosen ->
            Text("Lato: ${"%.1f".format(side)} km, circa ${(side * 1000).toInt()} blocchi")
            Slider(side, { side = it }, valueRange = 0.2f..5f)
            Small("Stile:")
            FlowRow {
                (listOf("") + profiles).forEach { p ->
                    FilterChip(profile == p, { profile = p }, { Text(p.ifEmpty { "Normale" }) }, Modifier.padding(end = 6.dp))
                }
            }
            OutlinedTextField(name, { name = it }, label = { Text("Nome del mondo") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            Button({
                ask("map", more = JSONObject().put("name", name.trim()).put("side", side.toDouble()).put("profile", profile)
                    .put("center", JSONArray(listOf(chosen.latitude, chosen.longitude))))
            }, enabled = !busy && name.isNotBlank()) { Text("Crea sul computer") }
        }
        jobs.take(3).forEach { job ->
            val running = job.getString("state") == "running"
            Text(job.getString("title"), fontWeight = FontWeight.Bold, fontSize = 13.sp)
            Small(when (job.getString("state")) {
                "running" -> job.getString("stage")
                "done" -> "Fatto: è fra i mondi del computer."
                "cancelled" -> "Annullato."
                else -> job.optString("error")
            })
            if (running) {
                val total = job.optDouble("total", 0.0)
                if (total > 0) LinearProgressIndicator({ (job.getDouble("done") / total).toFloat() }, Modifier.fillMaxWidth())
                if (job.optBoolean("canCancel")) TextButton({ ask("cancel", job.getInt("id").toString()) }) { Text("Annulla") }
            }
        }
        if (problem.isNotEmpty()) Text(problem, color = MaterialTheme.colorScheme.error)
        Small("Mappa © OpenStreetMap contributors. Mondi fatti con Arnis (Apache 2.0); dati degli edifici solo per uso non commerciale.")
    }
}
