import CryptoKit
import SwiftUI
import UIKit

/// Experimental: a vanilla server inside this iPhone or iPad. Needs JIT.
@MainActor
final class LocalServer: ObservableObject {
    struct Manifest: Decodable {
        struct Version: Decodable { let id: String; let type: String; let url: URL }
        let versions: [Version]
    }
    struct Detail: Decodable {
        struct Download: Decodable { let url: URL; let sha1: String }
        struct Downloads: Decodable { let server: Download }
        let downloads: Downloads
    }

    @Published var versions: [Manifest.Version] = []
    @Published var chosen = ""
    @Published var installed = UserDefaults.standard.string(forKey: "installed") ?? ""
    @Published var memory = 1024
    @Published var eula = false
    @Published var open = false
    @Published var console: [String] = []
    @Published var running = false
    @Published var busy = false
    @Published var problem = ""
    private var input: FileHandle?

    let folder = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    var game: URL { folder.appendingPathComponent("server", isDirectory: true) }

    func load() async {
        // The script StikDebug needs on recent devices: where the Files app can reach it.
        if let script = Bundle.main.url(forResource: "UniversalJIT26", withExtension: "js") {
            try? FileManager.default.copyItem(at: script, to: folder.appendingPathComponent("UniversalJIT26.js"))
        }
        guard versions.isEmpty else { return }
        do {
            let url = URL(string: "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")!
            let all = try JSONDecoder().decode(Manifest.self, from: try await URLSession.shared.data(from: url).0)
            var list: [Manifest.Version] = []
            for version in all.versions where version.type == "release" {
                list.append(version)
                if version.id == "1.20.5" { break }
            }
            versions = list
            if chosen.isEmpty { chosen = list.first?.id ?? "" }
        } catch {
            problem = error.localizedDescription
        }
    }

    func download() async {
        guard let version = versions.first(where: { $0.id == chosen }) else { return }
        busy = true
        defer { busy = false }
        do {
            let detail = try JSONDecoder().decode(Detail.self, from: try await URLSession.shared.data(from: version.url).0)
            let jar = try await URLSession.shared.data(from: detail.downloads.server.url).0
            let sum = Insecure.SHA1.hash(data: jar).map { String(format: "%02x", $0) }.joined()
            guard sum == detail.downloads.server.sha1 else { throw LinkProblem("File scaricato non integro") }
            try FileManager.default.createDirectory(at: game, withIntermediateDirectories: true)
            try jar.write(to: game.appendingPathComponent("server.jar"), options: .atomic)
            installed = version.id
            UserDefaults.standard.set(installed, forKey: "installed")
            problem = ""
        } catch {
            problem = error.localizedDescription
        }
    }

    /// Only these lines of server.properties are Cairn's; the rest stays.
    private func configure() throws {
        let file = game.appendingPathComponent("server.properties")
        let ours = [
            "server-ip": open ? "" : "127.0.0.1", "white-list": open ? "true" : "false", "online-mode": "true",
            "view-distance": "5", "simulation-distance": "4", "max-players": "4", "max-tick-time": "-1",
            "sync-chunk-writes": "false",
        ]
        let old = (try? String(contentsOf: file, encoding: .utf8)) ?? ""
        var lines = old.split(separator: "\n").map(String.init).filter { line in
            !ours.keys.contains(String(line.prefix { $0 != "=" }))
        }
        lines += ours.map { "\($0.key)=\($0.value)" }.sorted()
        try (lines.joined(separator: "\n") + "\n").write(to: file, atomically: true, encoding: .utf8)
        try "eula=true\n".write(to: game.appendingPathComponent("eula.txt"), atomically: true, encoding: .utf8)
    }

    func start() {
        guard eula else { return }
        do { try configure() } catch { problem = error.localizedDescription; return }
        let java = Bundle.main.bundlePath + "/java_runtimes/java-25-openjdk"
        var output: Int32 = -1
        var commands: Int32 = -1
        if let why = cairn_start(java, game.path, Bundle.main.bundlePath, Int32(memory), &output, &commands) {
            problem = String(cString: why)
            return
        }
        problem = ""
        running = true
        input = FileHandle(fileDescriptor: commands)
        UIApplication.shared.isIdleTimerDisabled = true
        let reader = FileHandle(fileDescriptor: output)
        reader.readabilityHandler = { [weak self] handle in
            let text = String(decoding: handle.availableData, as: UTF8.self)
            Task { @MainActor in self?.append(text) }
        }
    }

    private func append(_ text: String) {
        console += text.split(separator: "\n").map(String.init)
        if console.count > 300 { console.removeFirst(console.count - 300) }
        // Kept for reporting what went wrong: the app closes when Java does.
        try? console.joined(separator: "\n").write(to: folder.appendingPathComponent("console.txt"), atomically: true, encoding: .utf8)
    }

    func send(_ command: String) {
        input?.write(Data((command + "\n").utf8))
    }
}

struct LocalScreen: View {
    @StateObject private var server = LocalServer()
    @State private var command = ""

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Text("Sperimentale. Server Vanilla dentro questo dispositivo: richiede il JIT (StikDebug o SideStore) e può chiudersi all'improvviso. Tieni l'app aperta e in carica.")
                    LabeledContent("JIT", value: cairn_jit_enabled() ? "attivo" : "non attivo")
                }
                if !server.running {
                    Section("Server") {
                        Picker("Versione", selection: $server.chosen) {
                            ForEach(server.versions, id: \.id) { Text($0.id).tag($0.id) }
                        }
                        Button(server.busy ? "Scarico..." : "Scarica") { Task { await server.download() } }
                            .disabled(server.busy || server.chosen.isEmpty)
                        if !server.installed.isEmpty {
                            LabeledContent("Installato", value: server.installed)
                        }
                        Picker("Memoria", selection: $server.memory) {
                            ForEach([768, 1024, 1536, 2048], id: \.self) { Text("\($0) MB").tag($0) }
                        }
                        Toggle("Apri alla rete (con whitelist)", isOn: $server.open)
                        Toggle("Accetto l'EULA di Minecraft", isOn: $server.eula)
                        Link("Leggi l'EULA", destination: URL(string: "https://aka.ms/MinecraftEULA")!)
                        Button("Avvia") { server.start() }
                            .disabled(!server.eula || server.installed.isEmpty)
                    }
                }
                if !server.problem.isEmpty {
                    Section { Text(server.problem).foregroundStyle(.red) }
                }
                if server.running {
                    Section("Console") {
                        Text(server.console.suffix(80).joined(separator: "\n")).font(.caption2.monospaced())
                        TextField("comando (es. whitelist add Nome, stop)", text: $command)
                            .autocorrectionDisabled()
                            .textInputAutocapitalization(.never)
                            .onSubmit { server.send(command); command = "" }
                    }
                }
            }
            .navigationTitle("Server")
            .task { await server.load() }
        }
    }
}
