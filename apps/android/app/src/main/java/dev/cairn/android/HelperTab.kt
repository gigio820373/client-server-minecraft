package dev.cairn.android

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import java.io.File

private val NUMBERS = listOf(
    "max-aiutanti" to "Aiutanti insieme (0-100)",
    "raggio" to "Distanza di lavoro, blocchi (8-48)",
    "blocchi-massimi" to "Blocchi per scavo o costruzione (1-4096)",
    "animali-massimi" to "Animali per specie (2-64)",
)
private val SWITCHES = listOf("combattimento" to "Combattono i mostri", "scavo-e-costruzione" to "Possono scavare e costruire")

private fun line(key: String) = Regex("(?m)^$key:[ \\t]*([^#\\r\\n]*)")

@Composable
fun HelperTab(engine: Engine, server: Server, stopped: Boolean) {
    // Written by the plugin the first time the server runs with the helper on.
    val file = File(engine.store.game(server.id), "plugins/CairnBridge/config.yml")
    var saved by remember(stopped) { mutableStateOf(if (file.exists()) file.readText() else "") }
    var text by remember(stopped) { mutableStateOf(saved) }
    var done by remember { mutableStateOf(false) }

    fun value(key: String) = line(key).find(text)?.groupValues?.get(1)?.trim() ?: ""
    fun change(key: String, next: String) {
        text = line(key).replace(text) { "$key: $next" }
        done = false
    }

    Column(Modifier.verticalScroll(rememberScrollState())) {
        Box1 {
            Text("Aiutante in gioco", fontWeight = FontWeight.Bold)
            Note("Ogni giocatore ha il suo: in gioco scrive /bot e si apre il menu. Raccoglie, coltiva, alleva, costruisce e difende, senza creare risorse dal nulla.")
            Row(verticalAlignment = Alignment.CenterVertically) {
                Switch(server.helper, { engine.store.save(server.copy(helper = it)); engine.refresh() }, enabled = stopped)
                Text(if (server.helper) "  Permesso" else "  Spento")
            }
            if (!stopped) Note("Per cambiarlo ferma prima il server.")
        }
        if (server.helper && saved.isEmpty()) Note("Le impostazioni compaiono dopo il primo avvio con l'aiutante permesso.")
        if (server.helper && saved.isNotEmpty()) Box1 {
            Text("Impostazioni", fontWeight = FontWeight.Bold)
            NUMBERS.forEach { (key, label) ->
                OutlinedTextField(
                    value(key), { change(key, it.filter(Char::isDigit).take(4)) }, Modifier.fillMaxWidth(),
                    label = { Text(label) }, singleLine = true, enabled = stopped,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                )
            }
            SWITCHES.forEach { (key, label) ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Switch(value(key) != "false", { change(key, it.toString()) }, enabled = stopped)
                    Text("  $label")
                }
            }
            Button({ file.writeText(text); saved = text; done = true }, Modifier.padding(top = 6.dp), enabled = stopped && text != saved) {
                Text("Salva impostazioni")
            }
            if (done) Note("Salvato ✓")
        }
    }
}
