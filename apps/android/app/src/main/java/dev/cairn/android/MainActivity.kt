package dev.cairn.android

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File

private val Accent = Color(0xFFE8A35A)
private val Green = Color(0xFF93C782)
private val Yellow = Color(0xFFDDC67C)
private val Red = Color(0xFFE87766)
private val Colors = darkColorScheme(
    primary = Accent, onPrimary = Color(0xFF181411), background = Color(0xFF181411), surface = Color(0xFF221D19),
    onBackground = Color(0xFFF4EEE6), onSurface = Color(0xFFF4EEE6), secondaryContainer = Color(0xFF3A3029),
    surfaceVariant = Color(0xFF2A241F), onSurfaceVariant = Color(0xFFAA9C8C),
)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
        val app = application as App
        setContent {
            MaterialTheme(colorScheme = Colors) {
                Surface(Modifier.fillMaxSize(), color = Colors.background) {
                    // On tablets the page stays a readable width, in the middle.
                    Box(Modifier.systemBarsPadding().imePadding(), contentAlignment = Alignment.TopCenter) {
                        Box(Modifier.widthIn(max = 840.dp)) { Root(app) }
                    }
                }
            }
        }
    }
}

/** Redraws whenever the engine reports a change. */
@Composable
private fun watch(engine: Engine): Int {
    var tick by remember { mutableIntStateOf(0) }
    DisposableEffect(engine) {
        val listener: () -> Unit = { tick++ }
        engine.listeners.add(listener)
        onDispose { engine.listeners.remove(listener) }
    }
    return tick
}

@Composable
private fun Root(app: App) {
    val engine = app.engine
    var page by remember { mutableStateOf("home") }
    var selected by remember { mutableStateOf("") }
    watch(engine).let { tick ->
        key(page) {
            BackHandler(page != "home") { page = "home" }
            Column(Modifier.fillMaxSize().padding(horizontal = 14.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
                    if (page != "home") TextButton({ page = "home" }) { Text("‹ Indietro") }
                    Text("Cairn", color = Accent, fontSize = 22.sp, fontWeight = FontWeight.Bold)
                }
                engine.busy?.let { Note(it) ; LinearProgressIndicator(Modifier.fillMaxWidth()) }
                engine.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.clickable { engine.error = null }) }
                when (page) {
                    "home" -> Home(app, tick, { selected = it; page = "server" }, { page = it })
                    "new" -> NewServer(engine) { page = "home" }
                    "remote" -> Remote(app)
                    "link" -> LinkScreen(app)
                    "server" -> ServerPage(engine, selected, tick) { page = "home" }
                }
            }
        }
    }
}

@Composable
private fun Note(text: String) = Text(text, color = MaterialTheme.colorScheme.onSurfaceVariant, fontSize = 13.sp)

@Composable
private fun Box1(content: @Composable ColumnScope.() -> Unit) =
    Card(Modifier.fillMaxWidth().padding(vertical = 4.dp)) { Column(Modifier.padding(12.dp), content = content) }

/** A button that asks before doing what cannot be undone. */
@Composable
private fun Confirm(label: String, question: String, enabled: Boolean = true, onYes: () -> Unit) {
    var ask by remember { mutableStateOf(false) }
    TextButton({ ask = true }, enabled = enabled) { Text(label) }
    if (ask) AlertDialog(
        onDismissRequest = { ask = false },
        title = { Text("Sei sicuro?") },
        text = { Text(question) },
        confirmButton = { TextButton({ ask = false; onYes() }) { Text("Sì", color = Red) } },
        dismissButton = { TextButton({ ask = false }) { Text("Annulla") } },
    )
}

/** An address with a button that puts it on the clipboard. */
@Composable
private fun CopyRow(label: String, value: String) {
    val clipboard = LocalClipboardManager.current
    var copied by remember(value) { mutableStateOf(false) }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Note(label)
            Text(value, fontFamily = FontFamily.Monospace, color = Accent)
        }
        TextButton({ clipboard.setText(AnnotatedString(value)); copied = true }) { Text(if (copied) "Copiato ✓" else "Copia") }
    }
}

private fun stateName(state: Engine.State) = when (state) {
    Engine.State.STOPPED -> "Spento"
    Engine.State.STARTING -> "Si sta accendendo"
    Engine.State.RUNNING -> "Acceso"
    Engine.State.STOPPING -> "Si sta spegnendo"
}

/** A coloured dot and the state in words. */
@Composable
private fun Status(state: Engine.State, more: String = "") {
    val colour = when (state) {
        Engine.State.RUNNING -> Green
        Engine.State.STOPPED -> Color(0xFF6B6056)
        else -> Yellow
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(10.dp).clip(CircleShape).background(colour))
        Text("  " + stateName(state) + more, color = MaterialTheme.colorScheme.onSurfaceVariant, fontSize = 13.sp)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Chips(options: List<String>, chosen: String, onPick: (String) -> Unit) = FlowRow {
    options.forEach { FilterChip(it == chosen, { onPick(it) }, { Text(it) }, Modifier.padding(end = 6.dp)) }
}

@Composable
private fun Home(app: App, tick: Int, open: (String) -> Unit, go: (String) -> Unit) {
    val engine = app.engine
    val context = LocalContext.current
    val servers = remember(tick) { engine.store.list() }
    var importing by remember { mutableStateOf<Pair<File, Addons.Pack>?>(null) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        runCatching {
            val file = File(context.cacheDir, "pack.mrpack")
            context.contentResolver.openInputStream(uri)!!.use { i -> file.outputStream().use { i.copyTo(it) } }
            importing = file to Addons.read(file)
        }.onFailure { engine.error = it.message }
    }
    importing?.let { (file, pack) ->
        AlertDialog(
            onDismissRequest = { importing = null },
            title = { Text(pack.name) },
            text = { Text("${pack.type} ${pack.version}. Continuando accetti l'EULA di Minecraft (aka.ms/MinecraftEULA).") },
            confirmButton = { TextButton({ engine.create(pack.name, pack.type, pack.version, engine.suggestedMemoryMb(), true, file); importing = null }) { Text("Accetto e creo") } },
            dismissButton = { TextButton({ importing = null }) { Text("Annulla") } },
        )
    }
    LazyColumn {
        items(servers) { s ->
            Card(Modifier.fillMaxWidth().padding(vertical = 4.dp).clickable { open(s.id) }) {
                Column(Modifier.padding(14.dp)) {
                    Text(s.name, fontWeight = FontWeight.Bold, fontSize = 17.sp)
                    Note("${s.type.replaceFirstChar { it.uppercase() }} ${s.version}")
                    Status(if (engine.active?.id == s.id) engine.state else Engine.State.STOPPED)
                }
            }
        }
        item {
            if (servers.isEmpty()) Note("Non hai ancora un server.")
            Button({ go("new") }, Modifier.fillMaxWidth().padding(top = 10.dp)) { Text("Nuovo server") }
            OutlinedButton({ pick.launch(arrayOf("*/*")) }, Modifier.fillMaxWidth()) { Text("Importa modpack (.mrpack)") }
            OutlinedButton({ go("link") }, Modifier.fillMaxWidth()) { Text("Telecomando") }
            OutlinedButton({ go("remote") }, Modifier.fillMaxWidth()) { Text("Telegram e Discord") }
            DeviceCard(engine)
            TextButton({ context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://ko-fi.com/gigiogi820373"))) }) { Text("☕ Offrimi un caffè") }
            Note("Cairn non è un prodotto ufficiale Minecraft. Non è approvato né associato a Mojang o Microsoft.")
        }
    }
}

@Composable
private fun NewServer(engine: Engine, done: () -> Unit) {
    var name by remember { mutableStateOf("Il mio server") }
    var type by remember { mutableStateOf("paper") }
    var version by remember { mutableStateOf("") }
    var versions by remember { mutableStateOf(listOf<String>()) }
    var problem by remember { mutableStateOf("") }
    var memory by remember { mutableIntStateOf(engine.suggestedMemoryMb()) }
    var eula by remember { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    val context = LocalContext.current
    LaunchedEffect(type) {
        versions = listOf(); version = ""; problem = ""
        kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { Providers.versions(type) } }
            .onSuccess { versions = it; version = it.firstOrNull() ?: "" }
            .onFailure { problem = "Non riesco a leggere le versioni: ${it.message}" }
    }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        OutlinedTextField(name, { name = it }, label = { Text("Nome") }, modifier = Modifier.fillMaxWidth(), singleLine = true)
        Note("Tipo (Paper è il consigliato)")
        Chips(Providers.types, type) { type = it }
        Box {
            OutlinedButton({ menu = true }) { Text(if (version.isEmpty()) "Carico le versioni…" else "Versione $version") }
            DropdownMenu(menu, { menu = false }) {
                versions.forEach { v -> DropdownMenuItem({ Text(v) }, { version = v; menu = false }) }
            }
        }
        if (problem.isNotEmpty()) Note(problem)
        Note("Memoria: $memory MB (consigliata ${engine.suggestedMemoryMb()})")
        Slider(memory.toFloat(), { memory = (it.toInt() / 128) * 128 }, valueRange = 512f..maxOf(1024f, engine.totalMemoryMb() * 0.6f))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Checkbox(eula, { eula = it })
            Text("Accetto l'EULA di Minecraft")
        }
        TextButton({ context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://aka.ms/MinecraftEULA"))) }) { Text("Leggi l'EULA") }
        Button({ engine.create(name, type, version, memory, eula); done() }, Modifier.fillMaxWidth(), enabled = eula && version.isNotEmpty() && engine.busy == null) { Text("Crea") }
    }
}

@Composable
private fun ServerPage(engine: Engine, id: String, tick: Int, gone: () -> Unit) {
    val server = remember(id, tick) { runCatching { engine.store.get(id) }.getOrNull() } ?: return
    var tab by remember { mutableStateOf("console") }
    val mine = engine.active?.id == id
    val running = mine && engine.state == Engine.State.RUNNING
    val stopped = !mine
    Text(server.name, fontWeight = FontWeight.Bold, fontSize = 20.sp)
    Note("${server.type.replaceFirstChar { it.uppercase() }} ${server.version} · ${server.memoryMb} MB")
    Status(if (mine) engine.state else Engine.State.STOPPED, if (mine) " · giocatori: ${engine.players.size}" else "")
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 4.dp)) {
        if (stopped) Button({ engine.start(id) }, Modifier.weight(1f), enabled = engine.busy == null && engine.active == null) { Text("▶  Avvia") }
        else {
            Button({ engine.stop() }, Modifier.weight(1f), enabled = engine.state != Engine.State.STOPPING) { Text("■  Ferma") }
            Confirm("Termina", "Chiude il server di colpo, senza salvare. Usalo solo se è bloccato.") { engine.kill() }
        }
    }
    if (stopped && engine.active != null) Note("C'è già un altro server acceso: fermalo prima.")
    val tabs = listOf("console" to "Console", "amici" to "Amici", "backup" to "Backup", "mod" to "Mod", "file" to "File", "opzioni" to "Opzioni")
    ScrollableTabRow(selectedTabIndex = tabs.indexOfFirst { it.first == tab }, edgePadding = 0.dp) {
        tabs.forEach { (value, label) -> Tab(selected = tab == value, onClick = { tab = value }, text = { Text(label) }) }
    }
    when (tab) {
        "console" -> ConsoleTab(engine, mine, tick)
        "amici" -> Friends(engine, server, tick, mine, running, stopped)
        "backup" -> BackupTab(engine, server, tick, stopped)
        "mod" -> Mods(engine, server, tick, stopped)
        "file" -> Files(engine, server, stopped)
        "opzioni" -> Options(engine, server, tick, stopped, running, gone)
    }
}

private val QUICK = listOf("Chi c'è" to "list", "Salva il mondo" to "save-all", "Fai giorno" to "time set day", "Togli la pioggia" to "weather clear")

private fun lineColour(line: String) = when {
    "ERROR]" in line || "FATAL]" in line || "Exception" in line || line.startsWith("Errore") -> Red
    "WARN]" in line -> Yellow
    "Done (" in line -> Green
    else -> Color.Unspecified
}

@Composable
private fun ConsoleTab(engine: Engine, mine: Boolean, tick: Int) {
    val lines = remember(tick) { engine.console() }
    val state = rememberLazyListState()
    var command by remember { mutableStateOf("") }
    // Stays at the bottom until the user scrolls up to read.
    var follow by remember { mutableStateOf(true) }
    LaunchedEffect(state.isScrollInProgress) { if (!state.isScrollInProgress) follow = !state.canScrollForward }
    LaunchedEffect(lines.size, lines.lastOrNull(), follow) { if (follow && lines.isNotEmpty()) state.scrollToItem(lines.lastIndex) }
    Column(Modifier.fillMaxSize()) {
        if (lines.isEmpty()) Note("La console è vuota. Premi Avvia: qui vedrai cosa fa il server.")
        SelectionContainer(Modifier.weight(1f)) {
            LazyColumn(state = state, modifier = Modifier.fillMaxSize()) {
                items(lines) { Text(it, color = lineColour(it), fontFamily = FontFamily.Monospace, fontSize = 11.sp, lineHeight = 14.sp) }
            }
        }
        if (!follow) TextButton({ follow = true }, Modifier.align(Alignment.CenterHorizontally)) { Text("↓ Ultime righe") }
        Row(Modifier.horizontalScroll(rememberScrollState())) {
            QUICK.forEach { (label, line) ->
                AssistChip(onClick = { engine.command(line) }, label = { Text(label) }, enabled = mine, modifier = Modifier.padding(end = 6.dp))
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(command, { command = it }, Modifier.weight(1f), placeholder = { Text(if (mine) "comando" else "il server è fermo") }, singleLine = true, enabled = mine)
            TextButton({ engine.command(command); command = ""; follow = true }, enabled = mine && command.isNotBlank()) { Text("Invia") }
        }
    }
}

@Composable
private fun Friends(engine: Engine, server: Server, tick: Int, mine: Boolean, running: Boolean, stopped: Boolean) {
    var name by remember { mutableStateOf("") }
    var admitted by remember { mutableStateOf("") }
    val context = LocalContext.current
    var changed by remember { mutableIntStateOf(0) }
    // The tick redraws this page when a download ends.
    val port = remember(changed, tick) { engine.store.property(server.id, "server-port") ?: "25565" }
    val open = remember(changed, tick) { engine.store.property(server.id, "server-ip").isNullOrEmpty() }
    val plugins = File(engine.store.game(server.id), "plugins")
    val playit = remember(changed, tick) { File(plugins, "playit.jar").exists() }
    val geyser = remember(changed, tick) { File(plugins, "Geyser-Spigot.jar").exists() }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Box1 {
            Text("1 · Solo i tuoi amici", fontWeight = FontWeight.Bold)
            Note("A server acceso scrivi il nome Minecraft esatto, anche il tuo.")
            OutlinedTextField(name, { name = it }, label = { Text("Nome Minecraft") }, singleLine = true)
            Button({
                engine.command("whitelist on"); engine.command("whitelist add $name"); admitted = name; name = ""
            }, enabled = running && name.matches(Regex("\\.?\\w{2,16}"))) { Text("Ammetti") }
            if (!running) Note("Avvia il server per ammettere qualcuno.")
            if (admitted.isNotEmpty()) Note("Ho chiesto al server di ammettere $admitted: l'esito è nella console.")
        }
        Box1 {
            Text("2 · Stessa rete Wi-Fi o hotspot", fontWeight = FontWeight.Bold)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Switch(open, {
                    engine.store.setProperties(server.id, mapOf("server-ip" to if (it) "" else "127.0.0.1", "white-list" to if (it) "true" else "false", "online-mode" to "true"))
                    changed++
                }, enabled = stopped)
                Text("  Apri alla rete")
            }
            if (open) CopyRow("Indirizzo per gli amici", engine.address(port))
            else Note("Ora entra solo questo telefono. Aprendo si attiva la whitelist.")
            CopyRow("Per giocare da questo telefono", "localhost:$port")
            if (!stopped) Note("Per aprire o chiudere la rete, prima ferma il server.")
        }
        if (Providers.plugins(server.type)) {
            Box1 {
                Text("3 · Amici lontani (playit.gg)", fontWeight = FontWeight.Bold)
                Note("Installa il plugin ufficiale di playit.gg. Al primo avvio la console mostra un link: aprilo e crea tu l'account. Il traffico passa dai loro server.")
                if (!stopped) Note("Per installare o togliere, prima ferma il server.")
                if (playit) {
                    Note("Installato ✓ Avvia il server e cerca il link nella console.")
                    TextButton({ File(plugins, "playit.jar").delete(); changed++ }, enabled = stopped) { Text("Rimuovi") }
                } else Button({ engine.job("Installo playit") { Addons.playit(plugins, context.assets.open("playit.jar")) } }, enabled = stopped) { Text("Installa") }
            }
            Box1 {
                Text("Telefono e console (Bedrock)", fontWeight = FontWeight.Bold)
                Note("Geyser, Floodgate e ViaVersion. Porta UDP 19132.")
                if (geyser) Note("Installato ✓")
                else Button({
                    engine.job("Scarico Geyser") {
                        Addons.bedrock(plugins)
                        engine.store.setProperties(server.id, mapOf("enforce-secure-profile" to "false"))
                    }
                }, enabled = stopped) { Text("Attiva") }
            }
        }
        if (mine) Note("Giocatori: " + engine.players.joinToString().ifEmpty { "nessuno" })
    }
}

@Composable
private fun BackupTab(engine: Engine, server: Server, tick: Int, stopped: Boolean) {
    val context = LocalContext.current
    val files = remember(tick) { Backups.list(engine.store.backups(server.id)) }
    var chosen by remember { mutableStateOf<File?>(null) }
    val save = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/zip")) { uri ->
        val file = chosen
        if (uri != null && file != null) engine.job("Copio il backup") { Backups.export(file, context.contentResolver.openOutputStream(uri)!!) }
    }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Button({ engine.job("Backup in corso") { engine.backup(server.id) } }, enabled = engine.busy == null) { Text("Fai un backup") }
        Note("Automatico a server acceso (ne tengo 10):")
        Chips(listOf("mai", "30 min", "60 min"), if (server.backupMinutes == 0) "mai" else "${server.backupMinutes} min") {
            engine.store.save(server.copy(backupMinutes = it.substringBefore(' ').toIntOrNull() ?: 0))
            engine.refresh()
        }
        if (!stopped) Note("Per ripristinare un backup ferma prima il server.")
        if (files.isEmpty()) Note("Ancora nessun backup.")
        files.forEach { f ->
            Box1 {
                Text(f.nameWithoutExtension)
                Note("${f.length() / 1_000_000} MB")
                Row {
                    Confirm("Ripristina", "Il mondo di adesso viene sostituito da questo backup. Prima ne salvo una copia.", stopped) {
                        engine.job("Ripristino") { Backups.restore(f, engine.store.game(server.id), engine.store.backups(server.id)) }
                    }
                    TextButton({ chosen = f; save.launch("${server.name}-${f.name}") }) { Text("Salva fuori") }
                    Confirm("Elimina", "Il backup ${f.nameWithoutExtension} viene cancellato per sempre.") { f.delete(); engine.refresh() }
                }
            }
        }
    }
}

@Composable
private fun Mods(engine: Engine, server: Server, tick: Int, stopped: Boolean) {
    val context = LocalContext.current
    val dir = Addons.folder(server, engine.store.game(server.id))
    var changed by remember { mutableIntStateOf(0) }
    val files = remember(tick, changed) { Addons.list(dir) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        runCatching {
            val shown = context.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)
                ?.use { if (it.moveToFirst()) it.getString(0) else null } ?: "aggiunta.jar"
            val safe = File(shown).name
            require(safe.endsWith(".jar")) { "Scegli un file .jar" }
            dir.mkdirs()
            context.contentResolver.openInputStream(uri)!!.use { i -> File(dir, safe).outputStream().use { i.copyTo(it) } }
            changed++
        }.onFailure { engine.error = it.message; engine.refresh() }
    }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Note(if (Providers.plugins(server.type)) "Plugin" else "Mod")
        if (!stopped) Note("Per cambiare qualcosa ferma prima il server.")
        OutlinedButton({ pick.launch(arrayOf("*/*")) }, enabled = stopped) { Text("Aggiungi un .jar") }
        files.forEach { f ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Switch(!f.name.endsWith(".disabled"), { Addons.toggle(f); changed++ }, enabled = stopped)
                Text("  " + f.name.removeSuffix(".disabled"), Modifier.weight(1f), fontSize = 13.sp)
                Confirm("✕", "Cancello ${f.name.removeSuffix(".disabled")}. Per spegnerlo e basta usa l'interruttore.", stopped) { f.delete(); changed++ }
            }
        }
    }
}

@Composable
private fun Files(engine: Engine, server: Server, stopped: Boolean) {
    val game = engine.store.game(server.id)
    var open by remember { mutableStateOf<File?>(null) }
    var text by remember { mutableStateOf("") }
    val names = remember {
        game.walkTopDown().maxDepth(3).onEnter { it.name !in setOf("libraries", "world", "cache", "logs", "versions") }
            .filter { it.isFile && it.extension in setOf("properties", "yml", "yaml", "toml", "json", "txt") && it.length() < 100_000 && it.name != "eula.txt" }
            .toList()
    }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        val file = open
        if (file == null) {
            if (!stopped) Note("Si modificano a server spento.")
            names.forEach { f -> TextButton({ open = f; text = f.readText() }, enabled = stopped) { Text(f.relativeTo(game).path) } }
        } else {
            Note(file.name)
            OutlinedTextField(text, { text = it }, Modifier.fillMaxWidth(), textStyle = LocalTextStyle.current.copy(fontFamily = FontFamily.Monospace, fontSize = 12.sp))
            Row {
                Button({
                    // Offline mode lets anyone use any name: only allowed on this phone alone.
                    val risky = file.name == "server.properties" && Regex("(?m)^online-mode=false").containsMatchIn(text) &&
                        !Regex("(?m)^server-ip=127\\.0\\.0\\.1").containsMatchIn(text)
                    if (risky) { engine.error = "online-mode=false solo con server-ip=127.0.0.1"; engine.refresh() }
                    else { file.copyTo(File(file.path + ".bak"), overwrite = true); file.writeText(text); open = null }
                }, enabled = stopped) { Text("Salva") }
                TextButton({ open = null }) { Text("Annulla") }
            }
        }
    }
}

@Composable
private fun Options(engine: Engine, server: Server, tick: Int, stopped: Boolean, running: Boolean, gone: () -> Unit) {
    var memory by remember(server.memoryMb) { mutableIntStateOf(server.memoryMb) }
    val folder = Addons.folder(server, engine.store.game(server.id))
    val chunky = remember(tick) { File(folder, "Chunky.jar").exists() }
    var sure by remember { mutableStateOf(false) }
    var applied by remember { mutableStateOf("") }
    val context = LocalContext.current
    val pickWorld = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) engine.importWorld(server.id) { context.contentResolver.openInputStream(uri)!! }
    }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Box1 {
            Text("Mondo da mappa vera", fontWeight = FontWeight.Bold)
            Note("Crea la zona sul PC o Mac (\"Mappa vera\"), copia qui il file .zip e importalo. Il mondo attuale viene messo da parte. Mondi Arnis: crediti Arnis e © OpenStreetMap contributors.")
            Button({ pickWorld.launch(arrayOf("*/*")) }, enabled = stopped && engine.busy == null) { Text("Importa mondo (.zip)") }
        }
        Note("Memoria: $memory MB (consigliata ${engine.suggestedMemoryMb()})")
        Slider(memory.toFloat(), { memory = (it.toInt() / 128) * 128 }, valueRange = 512f..maxOf(1024f, engine.totalMemoryMb() * 0.6f),
            enabled = stopped, onValueChangeFinished = { engine.store.save(server.copy(memoryMb = memory)) })
        Box1 {
            Text("Ottimizza", fontWeight = FontWeight.Bold)
            Note("Cambia distanze, giocatori, animali e memoria. Consigliato: ${engine.tier().label}. A server spento.")
            Chips(Tune.Tier.entries.map { it.label }, "") { label ->
                if (stopped) {
                    engine.optimize(server, Tune.Tier.entries.first { it.label == label })
                    applied = label
                } else applied = ""
            }
            if (!stopped) Note("Prima ferma il server: ora non cambio nulla.")
            else if (applied.isNotEmpty()) Note("Fatto ✓ Applicato il profilo $applied.")
        }
        if (server.type != "vanilla") Box1 {
            Text("Pre-genera il mondo", fontWeight = FontWeight.Bold)
            Note("È la cosa che toglie più scatti: il mondo viene creato prima, per 1000 blocchi attorno all'inizio. Fallo una volta, in carica.")
            if (!chunky) Button({ engine.job("Scarico Chunky") { Addons.chunky(folder, server.type, server.version) } }, enabled = stopped) { Text("Installa") }
            else if (!running) Note("Installato ✓ Avvia il server, poi torna qui.")
            else Row {
                TextButton({ engine.command("chunky radius 1000"); engine.command("chunky start") }) { Text("Comincia") }
                TextButton({ engine.command("chunky pause") }) { Text("Pausa") }
                TextButton({ engine.command("chunky continue") }) { Text("Riprendi") }
            }
        }
        if (Providers.plugins(server.type)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Switch(server.helper, { engine.store.save(server.copy(helper = it)); engine.refresh() }, enabled = stopped)
                Text("  Aiutante in gioco (/bot)")
            }
        }
        if (!sure) TextButton({ sure = true }, enabled = stopped) { Text("Elimina server") }
        else {
            Note("Cancella mondo e backup di questo server. Non si può annullare.")
            Button({ engine.delete(server.id); gone() }, enabled = stopped) { Text("Sì, elimina") }
        }
    }
}

@Composable
private fun Remote(app: App) {
    var refresh by remember { mutableIntStateOf(0) }
    var code by remember { mutableStateOf("") }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Note("Con un bot tuo comandi questo telefono da un altro. Funziona finché Cairn è aperta o il server è acceso.")
        if (app.remote.problem.isNotEmpty()) Note(app.remote.problem)
        key(refresh) {
            listOf("telegram" to "Telegram: apri @BotFather, scrivi /newbot, copia il token.",
                "discord" to "Discord: discord.com/developers, New Application, scheda Bot, Reset Token. Invita il bot in un tuo server e scrivigli in privato.").forEach { (service, help) ->
                var token by remember { mutableStateOf("") }
                var problem by remember { mutableStateOf("") }
                Box1 {
                    Text(service.replaceFirstChar { it.uppercase() }, fontWeight = FontWeight.Bold)
                    Note(help)
                    if (!app.remote.connected(service)) {
                        OutlinedTextField(token, { token = it }, label = { Text("Token (non darlo a nessuno)") }, singleLine = true,
                            visualTransformation = androidx.compose.ui.text.input.PasswordVisualTransformation())
                        Button({
                            // On failure the card stays, so the message can be read.
                            runCatching { app.remote.connect(service, token) }
                                .onSuccess { refresh++ }
                                .onFailure { problem = it.message ?: "Non riuscito" }
                        }, enabled = token.isNotBlank()) { Text("Collega") }
                        if (problem.isNotEmpty()) Text(problem, color = MaterialTheme.colorScheme.error)
                    } else {
                        Note(if (app.remote.paired(service)) "Collegato a te." else "Ora genera il codice e invialo al bot.")
                        Row {
                            TextButton({ code = app.remote.pairingCode() }) { Text("Codice") }
                            TextButton({ app.remote.disconnect(service); refresh++ }) { Text("Scollega") }
                            TextButton({ refresh++ }) { Text("Aggiorna") }
                        }
                    }
                }
            }
        }
        if (code.isNotEmpty()) Text("Codice (vale 10 minuti): $code", fontSize = 20.sp, color = Accent)
    }
}

/** What this device is, and what its maker does to apps that work in the background. */
@Composable
private fun DeviceCard(engine: Engine) {
    val context = LocalContext.current
    val tier = engine.tier()
    val maker = Build.MANUFACTURER.lowercase()
    fun open(intent: Intent) = runCatching { context.startActivity(intent) }
    val app = Uri.parse("package:" + context.packageName)
    Box1 {
        Text("${Build.MANUFACTURER} ${Build.MODEL}", fontWeight = FontWeight.Bold)
        Note("${engine.totalMemoryMb()} MB di memoria · profilo ${tier.label} · server con ${engine.suggestedMemoryMb()} MB")
        if (engine.hot()) Note("Il dispositivo è molto caldo e sta rallentando: toglilo dal sole o dalla custodia.")
        Note("Perché il server non si spenga: tienilo in carica e fai questo.")
        Note(
            when {
                maker == "xiaomi" -> "Xiaomi, POCO, Redmi: nelle impostazioni dell'app attiva Avvio automatico, metti Risparmio batteria su Nessuna restrizione e blocca Cairn nelle app recenti (lucchetto)."
                maker == "samsung" -> "Samsung: Batteria > Limiti utilizzo in background: togli Cairn dalle app in sospensione e metti la batteria dell'app su Senza restrizioni."
                maker == "google" -> "Pixel: Batteria dell'app su Senza restrizioni. Se il server si chiude da solo, attiva nelle Opzioni sviluppatore la voce che disattiva i limiti dei processi secondari."
                else -> "Nelle impostazioni dell'app, batteria: Senza restrizioni."
            }
        )
        TextButton({ open(Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, app)) }) { Text("Togli il risparmio batteria") }
        TextButton({ open(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, app)) }) { Text("Impostazioni dell'app") }
    }
}
