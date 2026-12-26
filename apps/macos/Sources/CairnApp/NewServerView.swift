import SwiftUI

/// What each kind of server is for, in one line.
private let about = [
    "vanilla": "Il gioco originale, senza aggiunte", "paper": "Veloce, con i plugin. Il consigliato",
    "purpur": "Come Paper, con più opzioni", "folia": "Per tantissimi giocatori", "fabric": "Mod leggere",
    "quilt": "Mod, derivato da Fabric", "forge": "Mod classiche", "neoforge": "Mod, il nuovo Forge",
]

struct NewServerView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var providers: [String] = []
    @State private var versions: [String] = []
    @State private var provider = ""
    @State private var version = ""
    @State private var name = ""
    @State private var memory = ""
    @State private var port = "25565"
    @State private var lan = false
    @State private var eula = false
    @State private var experimental = false
    @State private var check: Validation?
    @State private var job: JobProgress?
    @State private var building = false
    @State private var problem = ""

    private var params: [String: Any] {
        var params: [String: Any] = [
            "name": name, "port": Int(port) ?? 0, "lan": lan,
            "acceptEula": eula, "experimental": experimental,
        ]
        if !provider.isEmpty { params["provider"] = provider }
        if !version.isEmpty { params["version"] = version }
        if let amount = Int(memory) { params["memoryMb"] = amount }
        return params
    }

    private var planLine: String {
        guard let plan = check?.plan, let java = plan.javaMajor else {
            return "Niente viene scaricato finché non premi Crea il server."
        }
        var line = "Piano: Java \(java) \(plan.javaInstalled ? "già installato" : "da scaricare")"
        if let bytes = plan.serverBytes, bytes > 0 { line += " · server \(Int((bytes / 1e6).rounded())) MB" }
        if let memory = plan.memoryMb { line += " · \(memory) MB di memoria" }
        return line + " · TCP \(port)"
    }

    /// Changes whenever something worth checking again changes.
    private var fingerprint: String {
        "\(name)|\(provider)|\(version)|\(memory)|\(port)|\(lan)|\(eula)|\(experimental)"
    }

    var body: some View {
        VStack(spacing: 0) {
            Form {
                Picker("Core", selection: $provider) {
                    Text("Scegli…").tag("")
                    ForEach(providers, id: \.self) { Text($0.capitalized).tag($0) }
                }
                Text(about[provider] ?? "Se non sai cosa scegliere, prendi Paper e l'ultima versione.")
                    .font(.callout).foregroundStyle(.secondary)
                Picker("Versione", selection: $version) {
                    Text(versions.isEmpty && !provider.isEmpty ? "Carico…" : "Scegli…").tag("")
                    ForEach(versions, id: \.self) { Text($0).tag($0) }
                }
                TextField("Nome del server", text: $name)
                TextField("Memoria in MB (vuoto = automatica)", text: $memory)
                Picker("Scelta rapida", selection: $memory) {
                    Text("Automatica").tag("")
                    Text("2 GB").tag("2048")
                    Text("4 GB").tag("4096")
                    Text("8 GB").tag("8192")
                }
                .pickerStyle(.segmented)
                TextField("Porta", text: $port)
                Toggle("Apri alla rete locale", isOn: $lan)
                if provider == "paper" || provider == "folia" { Toggle("Accetta build sperimentali", isOn: $experimental) }
                Toggle("Accetto l'EULA di Minecraft", isOn: $eula)
                Link("Leggi l'EULA", destination: URL(string: "https://aka.ms/MinecraftEULA")!)
                ForEach(check?.slots ?? [], id: \.slot) { slot in
                    if slot.level != "ok" {
                        Text(slot.message).foregroundStyle(slot.level == "error" ? .red : .yellow)
                    }
                }
                Text(planLine).font(.caption).foregroundStyle(.secondary)
                if !problem.isEmpty { Text(problem).foregroundStyle(.red).textSelection(.enabled) }
            }
            .formStyle(.grouped)
            .disabled(building)

            HStack {
                if building {
                    if let job {
                        JobBar(progress: job)
                    } else {
                        ProgressView().controlSize(.small)
                    }
                } else {
                    Spacer()
                    Button("Chiudi") { dismiss() }.keyboardShortcut(.cancelAction)
                    Button("Crea il server", action: build)
                        .buttonStyle(.glassProminent)
                        .disabled(check?.ready != true)
                }
            }
            .buttonStyle(.glass)
            .padding(16)
        }
        .frame(width: 520, height: 600)
        .interactiveDismissDisabled(building)
        .task {
            do { providers = try await Daemon.call("catalog.providers") } catch { problem = error.localizedDescription }
        }
        .task(id: provider) {
            versions = []
            version = ""
            guard !provider.isEmpty else { return }
            do {
                versions = try await Daemon.call("catalog.versions", ["provider": provider])
            } catch {
                problem = error.localizedDescription
            }
        }
        .task(id: fingerprint) {
            check = nil
            // A newer change cancels this wait.
            do { try await Task.sleep(for: .milliseconds(300)) } catch { return }
            check = try? await Daemon.call("compose.validate", params)
        }
    }

    private func build() {
        building = true
        problem = ""
        let request = params
        Task {
            do {
                let built: Built = try await Daemon.job("server.create", request) { job = $0 }
                await model.refresh()
                model.selection = built.id
                dismiss()
                return
            } catch {
                problem = error.localizedDescription
            }
            job = nil
            building = false
        }
    }
}
