package dev.cairn.android

import android.content.Context
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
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
    val scope = rememberCoroutineScope()

    suspend fun refresh() = runCatching {
        withContext(Dispatchers.IO) {
            val client = LinkClient(address, code)
            val array = client.call("list").getJSONArray("servers")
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
