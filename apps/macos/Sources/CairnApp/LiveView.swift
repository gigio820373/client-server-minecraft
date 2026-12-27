import SwiftUI
import UniformTypeIdentifiers

private struct AdminStatus: Decodable {
    struct Connected: Decodable {
        let minecraft: String?
        let server: String?
        let plugin: String?
        let capabilities: [String]
    }
    struct Permission: Decodable, Identifiable {
        let id: String
        let label: String
        let usual: Bool
        let granted: Bool
    }
    let supported: Bool
    let reason: String?
    let running: Bool
    let installed: Bool
    let upToDate: Bool
    let version: String
    let linked: Bool
    let connected: Connected?
    let problem: String?
    let permissions: [Permission]
}

private struct LiveNumbers: Decodable {
    let uptimeSeconds: Double
    let tps: [Double]
    let mspt: Double
    let memoryUsedMb: Double
    let memoryMaxMb: Double
    let players: Int
    let maxPlayers: Int
}

private struct LoadedWorld: Decodable, Identifiable {
    struct Border: Decodable { let size: Double; let x: Double; let z: Double }
    let name: String
    let time: Int
    let weather: String
    let difficulty: String
    let spawn: [Double]
    let border: Border
    let loadedChunks: Int
    let players: Int
    var id: String { name }
}

private struct LivePlayer: Decodable, Identifiable {
    let id: String
    let name: String
    let world: String
    let position: [Double]
    let gamemode: String
    let health: Double
    let ping: Int
    let `operator`: Bool
}

private struct LiveAccess: Decodable {
    let whitelistOn: Bool
    let whitelist: [String]
    let operators: [String]
}

private struct LiveEdit: Decodable, Identifiable {
    let editId: String
    let at: Double
    let world: String
    let blocks: Int
    let undo: Bool
    var id: String { editId }
}

private struct EditOutcome: Decodable {
    let editId: String?
    let changed: Int
    let same: Int
    let keptContainers: Int
    let missing: Int
}

private struct LogLine: Decodable {
    let at: Double
    let client: String
    let operation: String
    let about: String
    let outcome: String
}

/// Everything that can be done while friends keep playing.
struct LiveView: View {
    let server: Server
    @State private var status: AdminStatus?
    @State private var section = Section.worlds
    @State private var numbers: LiveNumbers?
    @State private var chosen: Set<String>?
    @State private var work = Work()
    /// Why the last look at the plugin failed; gone with the next one that works.
    @State private var trouble = ""

    private enum Section: String, CaseIterable {
        case worlds = "Mondi"
        case players = "Giocatori"
        case blocks = "Blocchi"
        case log = "Registro"
    }

    private var stopped: Bool { !server.isActive }

    var body: some View {
        Panel {
            if !trouble.isEmpty { Text(trouble).foregroundStyle(.red) }
            if let status {
                setup(status)
                WorkView(work: work)
                if let numbers, status.connected != nil { summary(numbers) }
                if status.installed {
                    Picker("Sezione", selection: $section) {
                        ForEach(Section.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                }
                if let connected = status.connected {
                    let link = LiveLink(id: server.id, capabilities: connected.capabilities)
                    switch section {
                    case .worlds: LiveWorldsView(link: link)
                    case .players: LivePlayersView(link: link)
                    case .blocks: LiveBlocksView(link: link)
                    case .log: LiveLogView(id: server.id)
                    }
                } else if status.installed && section == .log {
                    LiveLogView(id: server.id)
                }
            } else {
                WorkView(work: work)
            }
        }
        .polling("live \(server.state)", every: 3) { await load() }
    }

    private func state(_ status: AdminStatus) -> String {
        if let on = status.connected {
            return "Collegato a \(on.server ?? "") \(on.minecraft ?? ""), plugin \(on.plugin ?? "")."
        }
        if !status.installed { return "Il plugin CairnAdmin non è installato." }
        if !status.linked { return "Il plugin è installato ma non collegato." }
        return status.running ? "In attesa del server. \(status.problem ?? "")" : "Collegamento pronto: avvia il server."
    }

    @ViewBuilder
    private func setup(_ status: AdminStatus) -> some View {
        if !status.supported {
            Text("Per questo server l'amministrazione live non c'è: \(status.reason ?? ""). Dalle schede Console e Impostazioni puoi comunque fare molto.")
                .glassCard()
        } else {
            Card(title: "Collegamento") {
                Text(state(status))
                if !status.installed || !status.upToDate {
                    Button(status.installed ? "Aggiorna alla \(status.version)" : "Installa il plugin") { install(true) }
                        .buttonStyle(.glassProminent)
                        .disabled(!stopped || work.running)
                    Text(stopped
                        ? "Aggiunge un file nella cartella plugins, dopo un backup. Risponde solo a Cairn, solo da questo Mac. Chi gioca non deve installare niente."
                        : "Serve il server fermo: il plugin si carica all'avvio.")
                        .font(.caption).foregroundStyle(.secondary)
                }
                if status.installed {
                    DisclosureGroup("Permessi") {
                        ForEach(status.permissions) { permission in
                            Toggle(permission.label, isOn: granted(permission, status))
                                .toggleStyle(.checkbox)
                                .frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                    HStack {
                        Button(status.linked ? "Salva i permessi" : "Collega") { join(status) }
                            .disabled(work.running || (status.linked && chosen == nil))
                        if status.linked {
                            Button("Revoca l'accesso", role: .destructive) {
                                work.act("Accesso revocato.") {
                                    try await Daemon.send("admin.revoke", ["instanceId": server.id])
                                    await load()
                                }
                            }
                            .disabled(work.running)
                        }
                        Button("Togli il plugin") { install(false) }.disabled(!stopped || work.running)
                    }
                    .buttonStyle(.glass)
                }
            }
        }
    }

    private func now(_ status: AdminStatus) -> Set<String> {
        chosen ?? Set(status.permissions.filter { status.linked ? $0.granted : $0.usual }.map(\.id))
    }

    private func granted(_ permission: AdminStatus.Permission, _ status: AdminStatus) -> Binding<Bool> {
        Binding(
            get: { now(status).contains(permission.id) },
            set: { on in
                var next = now(status)
                if on { next.insert(permission.id) } else { next.remove(permission.id) }
                chosen = next
            })
    }

    private func summary(_ now: LiveNumbers) -> some View {
        HStack(spacing: 24) {
            fact("TPS", (now.tps.first ?? 0).formatted(.number.precision(.fractionLength(0...2))))
            fact("Tempo per tick", "\(now.mspt.formatted(.number.precision(.fractionLength(0...2)))) ms")
            fact("Memoria", "\(Int(now.memoryUsedMb)) di \(Int(now.memoryMaxMb)) MB")
            fact("Giocatori", "\(now.players) di \(now.maxPlayers)")
            fact("Acceso da", lasting(now.uptimeSeconds))
        }
        .glassCard()
    }

    private func fact(_ name: String, _ value: String) -> some View {
        VStack(alignment: .leading) {
            Text(name).font(.caption).foregroundStyle(.secondary)
            Text(value).font(.headline)
        }
    }

    private func install(_ enabled: Bool) {
        work.act(enabled ? "Installato. Ora crea il collegamento." : "Plugin tolto.") {
            try await Daemon.send("admin.install", ["instanceId": server.id, "enabled": enabled])
            await load()
        }
    }

    private func join(_ status: AdminStatus) {
        let permissions = Array(now(status))
        work.act("Collegamento pronto.") {
            try await Daemon.send("admin.link", ["instanceId": server.id, "permissions": permissions])
            chosen = nil
            await load()
        }
    }

    private func load() async {
        do {
            let next: AdminStatus = try await Daemon.call("admin.status", ["instanceId": server.id])
            status = next
            trouble = ""
            if next.connected?.capabilities.contains("server.status") == true {
                numbers = try? await LiveLink(id: server.id, capabilities: []).call("server.status")
            } else {
                numbers = nil
            }
        } catch {
            trouble = error.localizedDescription
        }
    }
}

/// The plugin of one server and what it lets us do.
private struct LiveLink {
    let id: String
    let capabilities: [String]

    func can(_ operation: String) -> Bool { capabilities.contains(operation) }

    func call<Output: Decodable>(_ operation: String, _ args: [String: Any] = [:]) async throws -> Output {
        try await Daemon.call("admin.call", ["instanceId": id, "op": operation, "args": args])
    }

    func send(_ operation: String, _ args: [String: Any]) async throws {
        try await Daemon.send("admin.call", ["instanceId": id, "op": operation, "args": args])
    }
}

private struct LiveWorldsView: View {
    let link: LiveLink
    @State private var worlds: [LoadedWorld] = []
    @State private var rules: [String: JSONValue] = [:]
    @State private var rulesOf = ""
    @State private var filter = ""
    @State private var work = Work()

    var body: some View {
        VStack(spacing: 12) {
            WorkView(work: work)
            ForEach(worlds) { world in card(world) }
        }
        .polling("live worlds", every: 3) { await read() }
    }

    private func read() async {
        if let next: [LoadedWorld] = try? await link.call("worlds.list") { worlds = next }
    }

    private func card(_ world: LoadedWorld) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(world.name).font(.headline)
            Text("ora \((world.time / 1000 + 6) % 24):00 · \(world.loadedChunks) chunk caricati · \(world.players) giocatori · spawn \(world.spawn.map { String(Int($0)) }.joined(separator: ", ")) · bordo \(Int(world.border.size))")
                .font(.caption).foregroundStyle(.secondary)
            if link.can("world.set") {
                HStack {
                    Button("Alba") { set(world, ["time": 0], "Ora cambiata.") }
                    Button("Mezzogiorno") { set(world, ["time": 6000], "Ora cambiata.") }
                    Button("Notte") { set(world, ["time": 14000], "Ora cambiata.") }
                    Menu("Meteo") {
                        Button("Sereno") { set(world, ["weather": "clear"], "Meteo cambiato.") }
                        Button("Pioggia") { set(world, ["weather": "rain"], "Meteo cambiato.") }
                        Button("Temporale") { set(world, ["weather": "thunder"], "Meteo cambiato.") }
                    }
                    .fixedSize()
                    Menu("Difficoltà") {
                        ForEach([["peaceful", "Pacifica"], ["easy", "Facile"], ["normal", "Normale"], ["hard", "Difficile"]], id: \.self) { pair in
                            Button(pair[1]) {
                                set(world, ["difficulty": pair[0]], "Difficoltà cambiata, fino al riavvio. Per sempre: scheda Impostazioni.")
                            }
                        }
                    }
                    .fixedSize()
                    Button("Salva") { work.act("Mondo salvato.") { try await link.send("world.save", ["world": world.name]) } }
                    Button("Regole") { showRules(world.name) }
                }
                .disabled(work.running)
                DisclosureGroup("Spawn e bordo") {
                    NumbersRow(names: ["x", "y", "z"], start: world.spawn, button: "Sposta lo spawn") {
                        set(world, ["spawn": $0], "Spawn spostato.")
                    }
                    NumbersRow(
                        names: ["larghezza", "centro x", "centro z"],
                        start: [world.border.size, world.border.x, world.border.z], button: "Cambia il bordo"
                    ) {
                        set(world, ["borderSize": $0[0], "borderX": $0[1], "borderZ": $0[2]], "Bordo cambiato.")
                    }
                }
            }
            if rulesOf == world.name { ruleList(world.name) }
        }
        .buttonStyle(.glass)
        .glassCard()
    }

    private func ruleList(_ world: String) -> some View {
        VStack(alignment: .leading) {
            TextField("Cerca una regola", text: $filter).textFieldStyle(.roundedBorder)
            let names = rules.keys.filter { filter.isEmpty || $0.localizedCaseInsensitiveContains(filter) }.sorted()
            ForEach(names, id: \.self) { name in
                if case .bool(let on)? = rules[name] {
                    Toggle(name, isOn: Binding(get: { on }, set: { change(world, name, $0 ? "true" : "false") }))
                } else {
                    HStack {
                        Text(name)
                        Spacer()
                        RuleNumber(value: Int(rules[name]?.number ?? 0)) { change(world, name, String($0)) }
                    }
                }
            }
        }
        .disabled(!link.can("world.rule") || work.running)
    }

    private func set(_ world: LoadedWorld, _ args: [String: Any], _ text: String) {
        var all = args
        all["world"] = world.name
        work.act(text) {
            try await link.send("world.set", all)
            await read()
        }
    }

    private func showRules(_ world: String) {
        guard rulesOf != world else {
            rulesOf = ""
            return
        }
        work.act {
            rules = try await link.call("world.rules", ["world": world])
            rulesOf = world
        }
    }

    private func change(_ world: String, _ rule: String, _ value: String) {
        work.act("\(rule) cambiata.") {
            rules = try await link.call("world.rule", ["world": world, "rule": rule, "value": value])
        }
    }
}

/// A number sent only when Return is pressed.
private struct RuleNumber: View {
    let value: Int
    let done: (Int) -> Void
    @State private var text = ""

    var body: some View {
        TextField("", text: $text)
            .frame(width: 90)
            .onAppear { text = String(value) }
            .onSubmit { if let number = Int(text), number != value { done(number) } }
    }
}

private struct NumbersRow: View {
    let names: [String]
    let start: [Double]
    let button: String
    let done: ([Int]) -> Void
    @State private var values: [Int] = []

    var body: some View {
        HStack {
            ForEach(values.indices, id: \.self) { index in
                TextField(names[index], value: $values[index], format: .number.grouping(.never)).frame(width: 110)
            }
            Button(button) { done(values) }
        }
        .onAppear { values = start.prefix(names.count).map { Int($0.rounded(.down)) } }
    }
}

private struct LivePlayersView: View {
    let link: LiveLink
    @State private var players: [LivePlayer] = []
    @State private var access: LiveAccess?
    @State private var name = ""
    @State private var kicking: LivePlayer?
    @State private var work = Work()

    private let modes = [["survival", "Sopravvivenza"], ["creative", "Creativa"], ["adventure", "Avventura"], ["spectator", "Spettatore"]]

    var body: some View {
        VStack(spacing: 12) {
            WorkView(work: work)
            if players.isEmpty { Text("Non c'è nessuno in questo momento.").foregroundStyle(.secondary) }
            ForEach(players) { player in card(player) }
            if let access { lists(access) }
        }
        .buttonStyle(.glass)
        .polling("live players", every: 3) { await read() }
        .task { access = try? await link.call("access.list") }
        .confirmationDialog("Far uscire questo giocatore?", isPresented: Binding(
            get: { kicking != nil }, set: { if !$0 { kicking = nil } }
        ), presenting: kicking) { player in
            Button("Fai uscire \(player.name)", role: .destructive) {
                work.act("Fatto uscire.") {
                    try await link.send("player.kick", ["player": player.id])
                    await read()
                }
            }
        }
    }

    private func read() async {
        if let next: [LivePlayer] = try? await link.call("players.list") { players = next }
    }

    private func card(_ player: LivePlayer) -> some View {
        VStack(alignment: .leading) {
            Text(player.operator ? "\(player.name) · operatore" : player.name).font(.headline)
            Text("\(player.world) · \(player.position.map { String(Int($0)) }.joined(separator: ", ")) · vita \(Int(player.health)) · \(player.ping) ms")
                .font(.caption).foregroundStyle(.secondary)
            if link.can("player.teleport") {
                HStack {
                    Menu(modes.first { $0[0] == player.gamemode }?[1] ?? player.gamemode) {
                        ForEach(modes, id: \.self) { mode in
                            Button(mode[1]) {
                                work.act("Modalità cambiata.") {
                                    try await link.send("player.gamemode", ["player": player.id, "mode": mode[0]])
                                    await read()
                                }
                            }
                        }
                    }
                    .fixedSize()
                    Menu("Porta da…") {
                        ForEach(players.filter { $0.id != player.id }) { other in
                            Button(other.name) {
                                work.act("Spostato.") {
                                    try await link.send("player.teleport", ["player": player.id, "to": other.id])
                                }
                            }
                        }
                    }
                    .fixedSize()
                    .disabled(players.count < 2)
                    Button("Fai uscire", role: .destructive) { kicking = player }
                }
                .disabled(work.running)
            }
        }
        .glassCard()
    }

    private func lists(_ access: LiveAccess) -> some View {
        Card(title: "Whitelist e operatori") {
            Text("La whitelist è \(access.whitelistOn ? "attiva" : "spenta: entra chiunque abbia un account"). Gli operatori possono usare tutti i comandi.")
                .font(.caption).foregroundStyle(.secondary)
            if link.can("access.set") {
                HStack {
                    TextField("Nome del giocatore", text: $name)
                    Button("Aggiungi alla whitelist") { allow("whitelist", name, true) }
                    Button("Rendi operatore") { allow("operators", name, true) }
                }
                .disabled(work.running)
            }
            names("Whitelist", "whitelist", access.whitelist)
            names("Operatori", "operators", access.operators)
        }
    }

    private func names(_ title: String, _ list: String, _ all: [String]) -> some View {
        VStack(alignment: .leading) {
            Text(all.isEmpty ? "\(title): nessuno" : title).font(.caption)
            ForEach(all, id: \.self) { who in
                HStack {
                    Text(who)
                    if link.can("access.set") {
                        Button("Togli", systemImage: "xmark") { allow(list, who, false) }
                            .labelStyle(.iconOnly)
                            .disabled(work.running)
                    }
                }
            }
        }
    }

    private func allow(_ list: String, _ who: String, _ on: Bool) {
        let who = who.trimmingCharacters(in: .whitespaces)
        guard !who.isEmpty else { return }
        work.act("Fatto.") {
            access = try await link.call("access.set", ["list": list, "name": who, "on": on])
            name = ""
        }
    }
}

private struct LiveBlocksView: View {
    let link: LiveLink
    @State private var worlds: [LoadedWorld] = []
    @State private var kept: [World] = []
    @State private var edits: [LiveEdit] = []
    @State private var kind = Kind.fill
    @State private var world = ""
    @State private var from = [0, 64, 0]
    @State private var to = [0, 64, 0]
    @State private var at = [0, 64, 0]
    @State private var state = "minecraft:stone"
    @State private var only = "minecraft:dirt"
    @State private var path = ""
    @State private var source = ""
    @State private var withAir = false
    @State private var containers = false
    /// The request the preview was made for: only that one can be applied.
    @State private var seen = ""
    @State private var preview: EditOutcome?
    @State private var choosing = false
    @State private var undoing: LiveEdit?
    @State private var work = Work()

    private enum Kind: String, CaseIterable {
        case fill = "Riempi una zona"
        case replace = "Sostituisci un blocco"
        case file = "Struttura da un file"
        case world = "Pezzo di un altro mondo"
    }

    private var isStructure: Bool { kind == .file || kind == .world }

    private var params: [String: Any] {
        if isStructure {
            let source: [String: Any] = kind == .file ? ["path": path] : ["worldId": self.source, "from": from, "to": to]
            return ["instanceId": link.id, "world": world, "at": at, "source": source, "withAir": withAir, "replaceContainers": containers]
        }
        var args: [String: Any] = ["world": world, "from": from, "to": to, "state": state, "replaceContainers": containers]
        if kind == .replace { args["only"] = only }
        return ["instanceId": link.id, "args": args]
    }

    private var key: String {
        let data = try? JSONSerialization.data(withJSONObject: params, options: [.sortedKeys])
        return kind.rawValue + (data.map { String(decoding: $0, as: UTF8.self) } ?? "")
    }

    var body: some View {
        VStack(spacing: 12) {
            Card(title: "Cambia i blocchi") {
                Picker("Cosa fare", selection: $kind) { ForEach(Kind.allCases, id: \.self) { Text($0.rawValue).tag($0) } }
                Picker("Mondo", selection: $world) { ForEach(worlds) { Text($0.name).tag($0.name) } }
                if kind == .file {
                    HStack {
                        Text(path.isEmpty ? "File .schem o .nbt" : path).lineLimit(1).truncationMode(.head)
                        Button("Scegli…") { choosing = true }
                    }
                }
                if kind == .world {
                    Picker("Mondo di partenza", selection: $source) {
                        Text("Quale mondo…").tag("")
                        ForEach(kept) { Text($0.name).tag($0.id) }
                    }
                }
                if kind != .file {
                    corner(kind == .world ? "Prendi da" : "Da", $from)
                    corner("A", $to)
                }
                if isStructure { corner("Angolo più basso a", $at) }
                if kind == .replace { TextField("Blocco da togliere", text: $only) }
                if isStructure {
                    Toggle("Anche l'aria della struttura, che svuota quello che c'è", isOn: $withAir)
                } else {
                    TextField("Blocco da mettere", text: $state)
                }
                Toggle("Sostituisci anche casse e cartelli: quello che contengono si perde", isOn: $containers)
                HStack {
                    Button("Anteprima") { go(real: false) }.disabled(work.running || world.isEmpty)
                    if link.can("blocks.apply") {
                        Button("Applica") { go(real: true) }
                            .buttonStyle(.glassProminent)
                            .disabled(work.running || seen != key || (preview?.changed ?? 0) == 0)
                            .help(seen == key ? "" : "Prima guarda l'anteprima")
                    }
                }
                if let preview, seen == key {
                    Text(describe(preview))
                }
                WorkView(work: work)
            }
            if !edits.isEmpty { undoList }
        }
        .buttonStyle(.glass)
        .task { await load() }
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.data]) { result in
            if case .success(let url) = result { path = url.path }
        }
        .confirmationDialog("Disfare questa modifica?", isPresented: Binding(
            get: { undoing != nil }, set: { if !$0 { undoing = nil } }
        ), presenting: undoing) { edit in
            Button("Disfa in \(edit.world)") {
                finish("admin.run", ["instanceId": link.id, "op": "blocks.undo", "args": ["editId": edit.editId]])
            }
        } message: { _ in
            Text("Quello che i giocatori hanno cambiato dopo resta com'è.")
        }
    }

    private func describe(_ found: EditOutcome) -> String {
        var text = "Cambierebbero \(found.changed) blocchi; \(found.same) restano uguali"
        if found.keptContainers > 0 { text += ", \(found.keptContainers) contenitori non si toccano" }
        if found.missing > 0 { text += ", \(found.missing) sono in terreno che non esiste ancora" }
        return text + "."
    }

    private func line(_ edit: LiveEdit) -> String {
        var text = "\(Date(timeIntervalSince1970: edit.at).formatted()) · \(edit.world)"
        if edit.blocks > 0 { text += " · \(edit.blocks) blocchi" }
        if edit.undo { text += " · annullamento di una modifica" }
        return text
    }

    private var undoList: some View {
        Card(title: "Modifiche che puoi disfare") {
            ForEach(edits) { edit in
                HStack {
                    Text(line(edit))
                        .font(.caption)
                    Spacer()
                    Button("Disfa") { undoing = edit }.disabled(work.running || !link.can("blocks.undo"))
                }
            }
        }
    }

    private func corner(_ label: String, _ point: Binding<[Int]>) -> some View {
        HStack {
            Text(label).frame(width: 150, alignment: .leading)
            ForEach(0..<3, id: \.self) { axis in
                TextField(["x", "y", "z"][axis], value: point[axis], format: .number.grouping(.never)).frame(width: 90)
            }
        }
    }

    private func load() async {
        if let next: [LoadedWorld] = try? await link.call("worlds.list") {
            worlds = next
            if world.isEmpty { world = next.first?.name ?? "" }
        }
        edits = (try? await link.call("edits.list")) ?? []
        let all: [World] = (try? await Daemon.call("world.list")) ?? []
        kept = all.filter { $0.trashedAt == nil && !$0.running }
    }

    private func go(real: Bool) {
        var all = params
        let method = isStructure ? "admin.paste" : "admin.run"
        if isStructure { all["preview"] = !real } else { all["op"] = real ? "blocks.apply" : "blocks.preview" }
        if real { return finish(method, all) }
        let asked = key
        preview = nil
        work.run(method, all) { (outcome: EditOutcome) in
            preview = outcome
            seen = asked
        }
    }

    private func finish(_ method: String, _ params: [String: Any]) {
        preview = nil
        seen = ""
        work.run(method, params) { (outcome: EditOutcome) in
            work.message = "Cambiati \(outcome.changed) blocchi."
                + (outcome.keptContainers > 0 ? " \(outcome.keptContainers) contenitori lasciati com'erano." : "")
                + (outcome.same > 0 ? " \(outcome.same) non toccati, perché erano già così o cambiati da altri." : "")
            await load()
        } failed: {
            // What was done before it stopped can be undone: the plugin lists it once it has stopped.
            try? await Task.sleep(for: .seconds(1))
            await load()
        }
    }
}

private struct LiveLogView: View {
    let id: String
    @State private var lines: [LogLine] = []

    var body: some View {
        Card(title: "Registro") {
            if lines.isEmpty { Text("Ancora niente.").foregroundStyle(.secondary) }
            ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                Text("\(Date(timeIntervalSince1970: line.at).formatted()) \(line.client.isEmpty ? "sconosciuto" : line.client): \(line.operation) \(line.about) \(line.outcome)")
                    .font(.caption).textSelection(.enabled)
                    .foregroundStyle(line.outcome == "ok" ? Color.primary : Color.red)
            }
        }
        .polling("live log", every: 3) {
            lines = (try? await Daemon.call("admin.log", ["instanceId": id])) ?? lines
        }
    }
}
