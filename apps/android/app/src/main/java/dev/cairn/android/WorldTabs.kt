@file:OptIn(ExperimentalLayoutApi::class)

package dev.cairn.android

import android.text.format.Formatter
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import kotlinx.coroutines.withContext
import java.io.File
import java.text.DateFormat
import java.util.Date

/** The world of this server and the ones kept aside. */
@Composable
fun WorldsTab(engine: Engine, server: Server, tick: Int, stopped: Boolean) {
    val context = LocalContext.current
    val free = stopped && engine.busy == null
    var kept by remember { mutableStateOf<List<Pair<Worlds.Kept, Long>>?>(null) }
    var trash by remember { mutableStateOf(false) }
    var name by remember { mutableStateOf("") }
    var seed by remember { mutableStateOf("") }
    var leaving by remember { mutableStateOf("") }
    LaunchedEffect(tick) {
        // Counting the bytes of every world takes a while.
        kept = withContext(Dispatchers.IO) {
            engine.worlds.list().map { world -> world to world.folder.walkTopDown().filter { it.isFile }.sumOf(File::length) }
        }
    }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) engine.job("Importo il mondo") { engine.worlds.import(name) { context.contentResolver.openInputStream(uri)!! } }
    }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/zip")) { uri ->
        if (uri != null) engine.job("Preparo l'archivio") { engine.worlds.export(leaving, context.contentResolver.openOutputStream(uri)!!) }
    }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Box1 {
            Text("Importa un mondo", fontWeight = FontWeight.Bold)
            Note("Un file .zip, anche creato sul PC con il generatore. Finisce qui sotto, senza toccare il server.")
            OutlinedTextField(name, { name = it }, label = { Text("Nome (facoltativo)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            Button({ pick.launch(arrayOf("*/*")) }, enabled = engine.busy == null) { Text("Scegli il file") }
        }
        Box1 {
            Text("Il mondo di questo server", fontWeight = FontWeight.Bold)
            if (!stopped) Note("Per cambiarlo ferma prima il server.")
            OutlinedTextField(seed, { seed = it }, label = { Text("Seed del prossimo (vuoto: a caso)") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            Confirm("Ricomincia con un mondo nuovo", "Il mondo di adesso non si perde: passa fra quelli messi da parte.", free) {
                engine.freshWorld(server, seed.trim())
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(if (trash) "Cestino" else "Messi da parte", Modifier.weight(1f), fontWeight = FontWeight.Bold)
            TextButton({ trash = !trash }) { Text(if (trash) "Torna ai mondi" else "Cestino (${kept.orEmpty().count { it.first.trashedAt != 0L }})") }
        }
        val shown = kept.orEmpty().filter { (it.first.trashedAt != 0L) == trash }
        if (kept != null && shown.isEmpty()) Note(if (trash) "Il cestino è vuoto." else "Nessuno, per ora.")
        shown.forEach { (world, bytes) ->
            key(world.id) {
                Box1 {
                    Text(world.name, fontWeight = FontWeight.Bold)
                    Note(listOfNotNull(
                        world.level?.version?.let { "Minecraft $it" } ?: "versione sconosciuta",
                        Formatter.formatShortFileSize(context, bytes),
                        "dal ${DateFormat.getDateInstance().format(Date(world.createdAt))}",
                        world.level?.seed?.let { "seed $it" },
                    ).joinToString(" · "))
                    FlowRow {
                        if (trash) {
                            TextButton({ engine.quietly { engine.worlds.trash(world.id, false) } }) { Text("Ripristina") }
                            Confirm("Elimina", "«${world.name}» viene cancellato per sempre. Non si può annullare.", engine.busy == null) {
                                engine.job("Elimino il mondo") { engine.worlds.purge(world.id) }
                            }
                        } else {
                            Confirm("Usa qui", "Il mondo che c'è adesso in ${server.name} passa fra quelli messi da parte.", free) {
                                engine.useWorld(server, world.id)
                            }
                            TextButton({ leaving = world.id; save.launch("${world.name}.zip") }, enabled = engine.busy == null) { Text("Esporta") }
                            TextButton({ engine.quietly { engine.worlds.trash(world.id, true) } }) { Text("Nel cestino") }
                        }
                    }
                }
            }
        }
    }
}

/** `server.properties` in plain words. */
@Composable
fun PropertiesTab(engine: Engine, server: Server, tick: Int, stopped: Boolean) {
    val saved = remember(tick, server.id) {
        Property.all.associate { p -> p.key to (engine.store.property(server.id, p.key)?.let(Property::unescape) ?: p.defaultIn(server.version)) }
    }
    var changes by remember(server.id) { mutableStateOf(mapOf<String, String>()) }
    var all by remember { mutableStateOf(false) }
    var search by remember { mutableStateOf("") }
    val shown = Property.all.filter { p ->
        p.existsIn(server.version) && !p.locked &&
            if (search.isBlank()) all || !p.advanced else "${p.key} ${p.label} ${p.hint}".contains(search.trim(), ignoreCase = true)
    }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        if (!stopped) Note("Ferma il server per cambiare le impostazioni: valgono dall'avvio.")
        OutlinedTextField(search, { search = it }, label = { Text("Cerca un'impostazione") }, singleLine = true, modifier = Modifier.fillMaxWidth())
        Row(verticalAlignment = Alignment.CenterVertically) {
            Checkbox(all, { all = it })
            Note("Mostra anche quelle avanzate")
        }
        Button({
            engine.job("Salvo le impostazioni") {
                engine.changeProperties(server, changes)
                changes = mapOf()
            }
        }, enabled = stopped && changes.isNotEmpty() && engine.busy == null) {
            Text(if (changes.isEmpty()) "Salva" else "Salva ${changes.size} ${if (changes.size == 1) "modifica" else "modifiche"}")
        }
        shown.groupBy { it.group }.forEach { (group, items) ->
            Box1 {
                Text(group, fontWeight = FontWeight.Bold)
                items.forEach { p ->
                    val before = saved.getValue(p.key)
                    PropertyRow(p, changes[p.key] ?: before, p.key in changes, stopped) { value ->
                        changes = if (value == before) changes - p.key else changes + (p.key to value)
                    }
                }
            }
        }
    }
}

@Composable
private fun PropertyRow(p: Property, value: String, changed: Boolean, enabled: Boolean, onChange: (String) -> Unit) {
    val label = if (changed) "${p.label} ●" else p.label
    when (p.type) {
        "bool" -> Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(vertical = 6.dp)) {
                Text(label)
                if (p.hint.isNotEmpty()) Note(p.hint)
            }
            Switch(value == "true", { onChange(it.toString()) }, enabled = enabled)
        }
        "choice" -> Column(Modifier.padding(vertical = 6.dp)) {
            Text(label)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                p.choices.forEach { (v, name) -> FilterChip(v == value, { onChange(v) }, { Text(name) }, enabled = enabled) }
            }
        }
        else -> OutlinedTextField(value, onChange, Modifier.fillMaxWidth().padding(vertical = 4.dp), enabled = enabled, singleLine = true,
            label = { Text(label) }, supportingText = if (p.hint.isEmpty()) null else { { Text(p.hint) } })
    }
}
