package dev.cairn.android

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File

private val Accent = Color(0xFFE8A35A)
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
                    Box(Modifier.systemBarsPadding().imePadding()) { Root(app) }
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
                    Text(s.name, fontWeight = FontWeight.Bold)
                    Note("${s.type} ${s.version} · " + if (engine.active?.id == s.id) "ACCESO" else "spento")
                }
            }
        }
        item {
            if (servers.isEmpty()) Note("Non hai ancora un server.")
            Button({ go("new") }, Modifier.fillMaxWidth().padding(top = 10.dp)) { Text("Nuovo server") }
            OutlinedButton({ pick.launch(arrayOf("*/*")) }, Modifier.fillMaxWidth()) { Text("Importa modpack (.mrpack)") }
            OutlinedButton({ go("remote") }, Modifier.fillMaxWidth()) { Text("Telegram e Discord") }
            Box1 {
                Text("Perché il server non si spenga", fontWeight = FontWeight.Bold)
                Note("Tieni il telefono in carica e togli il risparmio batteria a Cairn. Questo telefono ha ${engine.totalMemoryMb()} MB di memoria.")
                TextButton({
                    runCatching { context.startActivity(Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:" + context.packageName))) }
                }) { Text("Togli il risparmio batteria") }
            }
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
    Text("${server.name} · ${server.type} ${server.version}", fontWeight = FontWeight.Bold)
    Note(if (mine) "${engine.state.name.lowercase()} · giocatori: ${engine.players.size}" else "spento")
    Row {
        if (stopped) Button({ engine.start(id) }, enabled = engine.busy == null && engine.active == null) { Text("Avvia") }
        else {
            Button({ engine.stop() }, enabled = engine.state != Engine.State.STOPPING) { Text("Ferma") }
            TextButton({ engine.kill() }) { Text("Termina") }
        }
    }
    Chips(listOf("console", "amici", "backup", "mod", "file", "opzioni"), tab) { tab = it }
    when (tab) {
        "console" -> ConsoleTab(engine, mine, tick)
        "amici" -> Friends(engine, server, tick, mine, running, stopped)
        "backup" -> BackupTab(engine, server, tick, stopped)
        "mod" -> Mods(engine, server, tick, stopped)
        "file" -> Files(engine, server, stopped)
        "opzioni" -> Options(engine, server, stopped, gone)
    }
}

@Composable
private fun ConsoleTab(engine: Engine, mine: Boolean, tick: Int) {
    val lines = remember(tick) { engine.console() }
    val state = rememberLazyListState()
    var command by remember { mutableStateOf("") }
    LaunchedEffect(lines.size, lines.lastOrNull()) { if (lines.isNotEmpty()) state.scrollToItem(lines.lastIndex) }
    Column(Modifier.fillMaxSize()) {
        SelectionContainer(Modifier.weight(1f)) {
            LazyColumn(state = state, modifier = Modifier.fillMaxSize()) {
                items(lines) { Text(it, fontFamily = FontFamily.Monospace, fontSize = 11.sp, lineHeight = 14.sp) }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(command, { command = it }, Modifier.weight(1f), placeholder = { Text("comando") }, singleLine = true, enabled = mine)
            TextButton({ engine.command(command); command = "" }, enabled = mine) { Text("Invia") }
        }
    }
}

@Composable
private fun Friends(engine: Engine, server: Server, tick: Int, mine: Boolean, running: Boolean, stopped: Boolean) {
    var name by remember { mutableStateOf("") }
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
                engine.command("whitelist on"); engine.command("whitelist add $name"); name = ""
            }, enabled = running && name.matches(Regex("\\.?\\w{2,16}"))) { Text("Ammetti") }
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
            Note(if (open) "Indirizzo per gli amici: ${engine.address(port)}" else "Ora entra solo questo telefono (localhost:$port). Aprendo si attiva la whitelist. Si cambia a server spento.")
        }
        if (Providers.plugins(server.type)) {
            Box1 {
                Text("3 · Amici lontani (playit.gg)", fontWeight = FontWeight.Bold)
                Note("Installa il plugin ufficiale di playit.gg. Al primo avvio la console mostra un link: aprilo e crea tu l'account. Il traffico passa dai loro server.")
                if (!stopped) Note("Per installare o togliere, prima ferma il server.")
                if (playit) {
                    Note("Installato ✓ Avvia il server e cerca il link nella console.")
                    TextButton({ File(plugins, "playit.jar").delete(); changed++ }, enabled = stopped) { Text("Rimuovi") }
                } else Button({ engine.job("Scarico playit") { Addons.playit(plugins) } }, enabled = stopped) { Text("Installa") }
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
        files.forEach { f ->
            Box1 {
                Text(f.nameWithoutExtension)
                Note("${f.length() / 1_000_000} MB")
                Row {
                    TextButton({ engine.job("Ripristino") { Backups.restore(f, engine.store.game(server.id), engine.store.backups(server.id)) } }, enabled = stopped) { Text("Ripristina") }
                    TextButton({ chosen = f; save.launch("${server.name}-${f.name}") }) { Text("Salva fuori") }
                    TextButton({ f.delete(); engine.refresh() }) { Text("Elimina") }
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
        OutlinedButton({ pick.launch(arrayOf("*/*")) }, enabled = stopped) { Text("Aggiungi un .jar") }
        files.forEach { f ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Switch(!f.name.endsWith(".disabled"), { Addons.toggle(f); changed++ }, enabled = stopped)
                Text("  " + f.name.removeSuffix(".disabled"), Modifier.weight(1f), fontSize = 13.sp)
                TextButton({ f.delete(); changed++ }, enabled = stopped) { Text("✕") }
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
private fun Options(engine: Engine, server: Server, stopped: Boolean, gone: () -> Unit) {
    var memory by remember { mutableIntStateOf(server.memoryMb) }
    var sure by remember { mutableStateOf(false) }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Note("Memoria: $memory MB (consigliata ${engine.suggestedMemoryMb()})")
        Slider(memory.toFloat(), { memory = (it.toInt() / 128) * 128 }, valueRange = 512f..maxOf(1024f, engine.totalMemoryMb() * 0.6f),
            enabled = stopped, onValueChangeFinished = { engine.store.save(server.copy(memoryMb = memory)) })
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
                Box1 {
                    Text(service.replaceFirstChar { it.uppercase() }, fontWeight = FontWeight.Bold)
                    Note(help)
                    if (!app.remote.connected(service)) {
                        OutlinedTextField(token, { token = it }, label = { Text("Token (non darlo a nessuno)") }, singleLine = true,
                            visualTransformation = androidx.compose.ui.text.input.PasswordVisualTransformation())
                        Button({ runCatching { app.remote.connect(service, token) }; refresh++ }) { Text("Collega") }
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
