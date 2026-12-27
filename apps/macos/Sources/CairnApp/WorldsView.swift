import SwiftUI
import UniformTypeIdentifiers

struct World: Decodable, Identifiable, Equatable {
    struct Area: Decodable, Equatable, Identifiable {
        let id: Int
        /// south, west, north, east
        let area: [Double]
    }
    struct Info: Decodable, Equatable {
        let version: String?
        let seed: String?
        let spawn: [Int]?
        let hardcore: Bool
    }
    let id: String
    let name: String
    let origin: String
    let createdAt: Double
    let trashedAt: Double?
    let instanceId: String?
    let instanceName: String?
    let running: Bool
    let current: Bool
    let sizeBytes: Double?
    let icon: String?
    let hasMap: Bool
    let areas: [Area]?
    let problem: String?
    let info: Info?
}

struct WorldDone: Decodable {
    let path: String?
    let damaged: [String]?
}

/// Every world, in use or kept aside.
struct WorldsView: View {
    @Environment(AppModel.self) private var model
    @State private var worlds: [World]?
    @State private var work = Work()
    @State private var choosing = false
    @State private var trash = false
    @State private var search = ""
    @State private var backupServer = ""
    @State private var backup = ""
    @State private var backupName = ""
    @State private var backups: [BackupList.Item] = []
    /// What to do again if the user accepts an unknown version.
    @State private var doubt: (world: String, server: String)?

    private var minecraft: [Server] { model.servers.filter { $0.server != nil } }

    private var shown: [World] {
        (worlds ?? []).filter { world in
            (world.trashedAt != nil) == trash
                && (search.isEmpty || world.name.localizedCaseInsensitiveContains(search)
                    || (world.instanceName ?? "").localizedCaseInsensitiveContains(search))
        }
    }

    var body: some View {
        Panel {
            Card(title: "Importa un mondo") {
                Text("Una cartella o un .zip. L'originale non viene toccato: Cairn ne fa una copia e la controlla.")
                    .foregroundStyle(.secondary)
                Button("Scegli…") { choosing = true }
                    .buttonStyle(.glassProminent)
                    .disabled(work.running)
            }
            fromBackup
            WorkView(work: work)
            if let doubt, work.problem.hasPrefix("versione da confermare") {
                Button("Usalo lo stesso (prima Cairn fa un backup)") { attach(doubt.world, doubt.server, sure: true) }
                    .buttonStyle(.glass)
            }
            HStack {
                TextField("Cerca fra i mondi", text: $search).textFieldStyle(.roundedBorder)
                Toggle("Cestino", isOn: $trash).toggleStyle(.button)
            }
            if worlds != nil && shown.isEmpty {
                Text(trash ? "Il cestino è vuoto." : "Nessun mondo: avvia un server, importane uno o creane uno dalla mappa.")
                    .foregroundStyle(.secondary)
            }
            ForEach(shown) { world in
                WorldCard(world: world, servers: minecraft, work: work, attach: { attach(world.id, $0, sure: false) }, reload: load)
            }
        }
        .navigationTitle("I miei mondi")
        .navigationSubtitle("")
        // Which worlds are in use changes with the servers.
        .task(id: model.servers) { await load() }
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.folder, .zip]) { result in
            guard case .success(let url) = result else { return }
            work.run("world.import", ["source": url.path]) { (done: WorldDone) in await finish(done) }
        }
    }

    private var fromBackup: some View {
        DisclosureGroup("Prendi un mondo da un backup") {
            VStack(alignment: .leading) {
                Picker("Server", selection: $backupServer) {
                    Text("Quale server…").tag("")
                    ForEach(minecraft) { Text($0.name).tag($0.id) }
                }
                Picker("Backup", selection: $backup) {
                    Text(backups.isEmpty ? "Nessun backup" : "Quale backup…").tag("")
                    ForEach(backups) { item in
                        Text("\(Date(timeIntervalSince1970: item.createdAt).formatted()) \(item.note)").tag(item.id)
                    }
                }
                TextField("Nome del nuovo mondo", text: $backupName)
                HStack {
                    Button("Crea il mondo") {
                        let params = ["instanceId": backupServer, "backupId": backup, "name": backupName]
                        work.run("world.fromBackup", params) { (done: WorldDone) in await finish(done) }
                    }
                    .disabled(backup.isEmpty || backupName.isEmpty || work.running)
                    Button("Controlla il backup") {
                        work.run("backup.verify", ["instanceId": backupServer, "backupId": backup]) { (done: WorldDone) in
                            await finish(done)
                        }
                    }
                    .disabled(backup.isEmpty || work.running)
                }
                Text("Diventa un mondo nuovo: il server resta com'è.").font(.caption).foregroundStyle(.secondary)
            }
            .buttonStyle(.glass)
        }
        .glassCard()
        .task(id: backupServer) {
            backup = ""
            backups = []
            guard !backupServer.isEmpty else { return }
            let list: BackupList? = try? await Daemon.call("backup.list", ["instanceId": backupServer])
            guard !Task.isCancelled else { return }
            backups = list?.backups ?? []
        }
    }

    private func load() async {
        do {
            worlds = try await Daemon.call("world.list")
        } catch {
            work.problem = error.localizedDescription
        }
    }

    private func finish(_ done: WorldDone) async {
        if let path = done.path {
            work.message = "Archivio pronto: \(path)"
        } else if let damaged = done.damaged {
            work.message = damaged.isEmpty
                ? "Fatto. Controllato: è integro."
                : "Fatto, ma \(damaged.count) file sono rovinati: \(damaged.prefix(5).joined(separator: ", "))"
        } else {
            work.message = "Fatto."
        }
        await load()
    }

    private func attach(_ world: String, _ server: String, sure: Bool) {
        doubt = sure ? nil : (world: world, server: server)
        let params: [String: Any] = ["worldId": world, "instanceId": server, "unknownVersion": sure]
        work.run("world.attach", params) { (done: WorldDone) in await finish(done) }
    }
}

private struct WorldCard: View {
    let world: World
    let servers: [Server]
    let work: Work
    let attach: (String) -> Void
    let reload: () async -> Void
    @State private var name = ""
    @State private var seed = ""
    @State private var picture = ""
    @State private var purging = false
    @State private var typed = ""

    private var id: [String: Any] { ["worldId": world.id] }
    private var locked: Bool { work.running || world.running }

    private var facts: String {
        let origins = ["import": "Importato", "copy": "Copia", "backup": "Da un backup", "arnis": "Dalla mappa", "server": "Del server"]
        var all = [String]()
        if let version = world.info?.version { all.append("Minecraft \(version)") }
        if let bytes = world.sizeBytes { all.append(Int64(bytes).formatted(.byteCount(style: .file))) }
        all.append(origins[world.origin] ?? "Nuovo")
        if world.info?.hardcore == true { all.append("hardcore") }
        if let areas = world.areas { all.append("One World, \(areas.count) zone") }
        return all.joined(separator: " · ")
    }

    private var place: String {
        if let server = world.instanceName {
            return (world.current ? "In uso in " : "Nella cartella di ") + server + (world.running ? ", acceso" : "")
        }
        if let trashed = world.trashedAt {
            return "Nel cestino dal \(Date(timeIntervalSince1970: trashed).formatted())"
        }
        return "Messo da parte"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top) {
                if let icon = world.icon { DataImage(address: icon).frame(width: 48, height: 48) }
                VStack(alignment: .leading) {
                    Text(world.name).font(.headline)
                    Text(facts).font(.caption).foregroundStyle(.secondary)
                    Text(place).font(.caption).foregroundStyle(world.running ? Color.green : Color.secondary)
                    if let problem = world.problem { Text(problem).font(.caption).foregroundStyle(.red) }
                }
                Spacer()
                mainAction
            }
            DisclosureGroup("Altro") { more.padding(.top, 6) }
        }
        .buttonStyle(.glass)
        .glassCard()
        .onAppear { name = world.name }
        .alert("Eliminare per sempre «\(world.name)»?", isPresented: $purging) {
            TextField("Scrivi il nome per confermare", text: $typed)
            Button("Elimina per sempre", role: .destructive) {
                act("world.purge", ["worldId": world.id, "name": typed], "Eliminato per sempre.")
                typed = ""
            }
            Button("Annulla", role: .cancel) { typed = "" }
        } message: {
            Text("Non si può annullare. Se il nome non è identico, Cairn non elimina niente.")
        }
    }

    @ViewBuilder
    private var mainAction: some View {
        if world.trashedAt != nil {
            Button("Ripristina") { act("world.untrash", id, "Ripristinato.") }.disabled(work.running)
        } else if world.instanceId != nil {
            Button("Togli dal server") { run("world.detach", id) }.disabled(locked)
        } else {
            Menu("Usa in…") {
                ForEach(servers) { server in
                    Button(server.isActive ? "\(server.name) (acceso)" : server.name) { attach(server.id) }
                        .disabled(server.isActive)
                }
            }
            .fixedSize()
            .disabled(work.running || servers.isEmpty)
        }
    }

    @ViewBuilder
    private var more: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let seed = world.info?.seed { Copyable(label: "Seed", value: seed) }
            if world.trashedAt != nil {
                Button("Elimina per sempre…", role: .destructive) { purging = true }.disabled(work.running)
            } else {
                HStack {
                    TextField("Nome", text: $name)
                    Button("Rinomina") { act("world.rename", ["worldId": world.id, "name": name], "Rinominato.") }
                        .disabled(name.isEmpty || name == world.name || work.running)
                    Button("Duplica") {
                        run("world.duplicate", ["worldId": world.id, "name": name == world.name ? "\(name) (copia)" : name])
                    }
                    .disabled(locked)
                }
                HStack {
                    Button("Esporta nei Download") { run("world.export", id) }.disabled(locked)
                    Button("Controlla") { run("world.check", id) }.disabled(locked)
                    Button("Apri la cartella") { act("world.open", id, "") }.disabled(work.running)
                    if world.instanceId == nil {
                        Button("Sposta nel cestino", role: .destructive) { act("world.trash", id, "Spostato nel cestino.") }
                            .disabled(work.running)
                    }
                }
                if world.current, let instance = world.instanceId, servers.contains(where: { $0.id == instance }) {
                    HStack {
                        TextField("Seed (vuoto: a caso)", text: $seed)
                        Button("Ricomincia con un mondo nuovo") { run("world.fresh", ["instanceId": instance, "seed": seed]) }
                            .disabled(locked)
                    }
                }
            }
            HStack {
                if world.hasMap { Button("Mostra la mappa") { showMap(nil) } }
                ForEach(world.areas ?? []) { area in
                    Button("Zona \(area.id)") { showMap(area.id) }
                }
            }
            .disabled(work.running)
            if !picture.isEmpty { DataImage(address: picture).frame(maxHeight: 380) }
        }
    }

    private func run(_ method: String, _ params: [String: Any]) {
        work.run(method, params) { (done: WorldDone) in
            if let path = done.path {
                work.message = "Archivio pronto: \(path)"
            } else if let damaged = done.damaged, !damaged.isEmpty {
                work.message = "Fatto, ma \(damaged.count) file sono rovinati: \(damaged.prefix(5).joined(separator: ", "))"
            } else {
                work.message = done.damaged == nil ? "Fatto." : "Fatto. Controllato: è integro."
            }
            await reload()
        }
    }

    private func act(_ method: String, _ params: [String: Any], _ text: String) {
        work.act(text) {
            try await Daemon.send(method, params)
            await reload()
        }
    }

    private func showMap(_ area: Int?) {
        struct Picture: Decodable { let image: String }
        var params = id
        if let area { params["area"] = area }
        work.act {
            let found: Picture = try await Daemon.call("world.map", params)
            picture = found.image
        }
    }
}
