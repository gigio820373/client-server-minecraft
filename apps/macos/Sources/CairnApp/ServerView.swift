import SwiftUI

enum Page: String, CaseIterable, Identifiable {
    case console = "Console"
    case stats = "Prestazioni"
    case friends = "Amici"
    case tuner = "Auto-Tuner"
    case backups = "Backup"
    case helper = "Aiutante"
    case mods = "Mod"
    case bots = "Bot di prova"
    case properties = "Impostazioni"
    case live = "Live"
    case files = "File"
    var id: String { rawValue }
}

struct ServerView: View {
    @Environment(AppModel.self) private var model
    let server: Server
    @State private var tab = Page.console
    @State private var problem = ""
    @State private var busy = false
    @State private var deleting = false
    @State private var killing = false

    var body: some View {
        VStack(spacing: 0) {
            Picker("Scheda", selection: $tab) {
                ForEach(pages) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .padding(.horizontal, 20)
            .padding(.vertical, 10)

            if !problem.isEmpty {
                Text(problem).foregroundStyle(.red).textSelection(.enabled).padding(.horizontal)
            }
            HealthView(server: server) { tab = $0 }

            switch tab {
            case .console: ConsoleView(server: server)
            case .stats: StatsView(server: server)
            case .friends: FriendsView(server: server)
            case .tuner: TunerView(server: server)
            case .backups: BackupsView(server: server)
            case .helper: HelperView(server: server)
            case .mods: ModsView(server: server)
            case .bots: BotsView(server: server)
            case .properties: PropertiesView(server: server)
            case .live: LiveView(server: server)
            case .files: FilesView(server: server)
            }
        }
        .navigationTitle(server.name)
        .navigationSubtitle(subtitle)
        .toolbar {
            if let info = server.server {
                Button("Copia indirizzo", systemImage: "doc.on.doc") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString("localhost:\(info.port)", forType: .string)
                }
                .help("Copia localhost:\(info.port), per entrare da questo Mac. Per gli amici vai in Amici.")
            }
            if server.isActive {
                Button("Ferma", systemImage: "stop.fill") { act("instance.stop") }
                    .disabled(busy || server.state == "stopping")
                Button("Termina", systemImage: "xmark.octagon") { killing = true }
                    .disabled(busy)
            } else {
                Button("Elimina", systemImage: "trash") { deleting = true }
                    .disabled(busy)
                Button("Avvia", systemImage: "play.fill") { act("instance.start") }
                    .buttonStyle(.glassProminent)
                    .disabled(busy)
            }
        }
        .confirmationDialog("Eliminare «\(server.name)»?", isPresented: $deleting) {
            Button("Elimina server e mondo", role: .destructive) { act("instance.delete") }
        } message: {
            Text("Si cancella anche il mondo. Non si può annullare.")
        }
        .confirmationDialog("Terminare «\(server.name)» di colpo?", isPresented: $killing) {
            Button("Termina senza salvare", role: .destructive) { act("instance.kill") }
        } message: {
            Text("Usalo solo se il server è bloccato: quello che non è salvato si perde.")
        }
    }

    private var pages: [Page] {
        guard let info = server.server else { return server.live == nil ? [.console, .backups, .files] : [.console, .backups] }
        let modded = ["fabric", "quilt", "forge", "neoforge"].contains(info.provider)
        return Page.allCases.filter { $0 != .mods || modded }
    }

    private var subtitle: String {
        if let live = server.live {
            return "\(server.stateLabel) · Live One World \(live.version) · localhost:\(live.port)" + (live.lan ? " · aperto alla rete di casa" : "")
        }
        guard let info = server.server else { return server.stateLabel }
        let host = info.lan ? "rete locale" : "127.0.0.1"
        return "\(server.stateLabel) · \(info.provider) \(info.version) · \(info.memoryMb) MB · \(host):\(info.port)"
    }

    private func act(_ method: String) {
        busy = true
        problem = ""
        Task {
            do {
                try await Daemon.send(method, ["instanceId": server.id])
            } catch {
                problem = error.localizedDescription
            }
            await model.refresh()
            busy = false
        }
    }
}

/// Warnings about changes made outside Cairn, and what went wrong after a crash.
struct HealthView: View {
    @Environment(AppModel.self) private var model
    let server: Server
    let show: (Page) -> Void
    @State private var drift: Drift?
    @State private var findings: [Finding] = []
    @State private var note = ""
    @State private var failed = false

    var body: some View {
        VStack(spacing: 8) {
            if drift?.offline == true {
                Text("online-mode è disattivato: chiunque può entrare con qualsiasi nome. Il server resta solo su questo Mac.")
                    .foregroundStyle(.yellow)
                    .glassCard()
            }
            ForEach(drift?.changes ?? [], id: \.key) { change in
                HStack {
                    Text("\(change.key) modificato fuori da Cairn: ora «\(change.found)», prima «\(change.expected)».")
                    Spacer()
                    if change.canKeep {
                        Button("Tieni la mia modifica") { resolve(change.key, keep: true) }
                    }
                    Button("Ripristina") { resolve(change.key, keep: false) }
                }
                .buttonStyle(.glass)
                .disabled(server.isActive)
                .glassCard()
            }
            if server.state == "crashed" && findings.isEmpty {
                Text("Il server si è chiuso male, ma non riconosco la causa: guarda la console.")
                    .foregroundStyle(.secondary)
            }
            ForEach(findings) { finding in
                VStack(alignment: .leading, spacing: 4) {
                    Text(finding.title).font(.headline).foregroundStyle(.yellow)
                    Text(finding.advice)
                    Text(finding.line).font(.caption.monospaced()).lineLimit(2).textSelection(.enabled)
                    fixButton(finding)
                }
                .glassCard()
            }
            if !note.isEmpty { Text(note).foregroundStyle(failed ? .red : .green) }
        }
        .padding(.horizontal, 20)
        .task(id: "\(server.state) \(server.server?.port ?? 0) \(server.server?.lan ?? false)") { await load() }
        // Files get edited in other programs: look again when Cairn comes back.
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            Task { await load() }
        }
    }

    @ViewBuilder
    private func fixButton(_ finding: Finding) -> some View {
        if finding.fix == "backups" {
            Button("Apri i backup") { show(.backups) }.buttonStyle(.glass)
        }
        if finding.fix == "mods", ["fabric", "quilt", "forge", "neoforge"].contains(server.server?.provider ?? "") {
            Button("Apri le mod") { show(.mods) }.buttonStyle(.glass)
        }
        if let info = server.server, finding.fix == "memory" {
            Button("Porta la memoria a \(info.memoryMb + 1024) MB") {
                apply("instance.setMemory", ["memoryMb": info.memoryMb + 1024])
            }
            .buttonStyle(.glass)
        }
        if let info = server.server, finding.fix == "port" {
            Button("Usa la porta \(info.port + 1)") {
                apply("instance.setPort", ["port": info.port + 1])
            }
            .buttonStyle(.glass)
        }
    }

    private func load() async {
        if server.server != nil {
            drift = try? await Daemon.call("instance.drift", ["instanceId": server.id])
        }
        if server.state == "crashed" {
            findings = (try? await Daemon.call("instance.diagnose", ["instanceId": server.id])) ?? []
        } else {
            findings = []
        }
    }

    private func resolve(_ key: String, keep: Bool) {
        apply("instance.resolveDrift", ["key": key, "keep": keep])
    }

    private func apply(_ method: String, _ extra: [String: Any]) {
        var params = extra
        params["instanceId"] = server.id
        Task {
            do {
                try await Daemon.send(method, params)
                note = "Fatto."
                failed = false
            } catch {
                note = error.localizedDescription
                failed = true
            }
            await model.refresh()
            await load()
        }
    }
}
