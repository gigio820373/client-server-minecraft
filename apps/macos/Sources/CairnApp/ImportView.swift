import SwiftUI

struct ImportView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var path = ""
    @State private var minecraft = ""
    @State private var loader = ""
    @State private var askModrinth = false
    @State private var key = ""
    @State private var review: Review?
    @State private var excluded: [String: Bool] = [:]
    @State private var name = ""
    @State private var port = "25565"
    @State private var lan = false
    @State private var eula = false
    @State private var job: JobProgress?
    @State private var busy = false
    @State private var problem = ""

    var body: some View {
        VStack(spacing: 0) {
            Form {
                Section("1 · Scegli il modpack") {
                    HStack {
                        TextField("File .mrpack o .zip, o cartella", text: $path)
                        Button("Scegli…", action: choose)
                        Button("Analizza", action: inspect)
                            .disabled(path.isEmpty)
                    }
                    Text("Puoi anche trascinarlo qui. Niente viene eseguito.")
                        .font(.caption).foregroundStyle(.secondary)
                    Toggle("Chiedi a Modrinth quali mod vanno sui server (invia le impronte dei file)", isOn: $askModrinth)
                    DisclosureGroup("Server pack senza indicazioni, o pacchetto CurseForge") {
                        TextField("Versione di Minecraft, es. 1.21.1", text: $minecraft)
                        Picker("Loader", selection: $loader) {
                            Text("quello del pacchetto").tag("")
                            ForEach(["fabric", "quilt", "forge", "neoforge"], id: \.self) { Text($0).tag($0) }
                        }
                        HStack {
                            SecureField("Tua chiave API di CurseForge", text: $key)
                            Button("Salva chiave", action: saveKey).disabled(key.isEmpty)
                        }
                    }
                }
                if let review {
                    Section("2 · Controlla le mod — \(review.name), Minecraft \(review.minecraft), \(review.loader)") {
                        ForEach(review.missing, id: \.requiredBy) { missing in
                            Text("Manca «\(missing.id)», richiesta da «\(missing.requiredBy)».").foregroundStyle(.yellow)
                        }
                        ForEach(review.warnings, id: \.self) { Text($0).foregroundStyle(.yellow) }
                        // Doubtful ones first, then those set aside.
                        ForEach(review.mods.sorted { rank($0) < rank($1) }) { mod in
                            Toggle(isOn: Binding(
                                get: { !(excluded[mod.file] ?? mod.quarantined) },
                                set: { excluded[mod.file] = !$0 }
                            )) {
                                Text(mod.name)
                                if !mod.reason.isEmpty { Text((mod.ask ? "Da decidere · " : "") + mod.reason) }
                            }
                        }
                    }
                    Section("3 · Crea il server") {
                        TextField("Nome del server", text: $name)
                        TextField("Porta", text: $port)
                        Toggle("Apri alla rete locale", isOn: $lan)
                        Toggle("Accetto l'EULA di Minecraft", isOn: $eula)
                        Link("Leggi l'EULA", destination: URL(string: "https://aka.ms/MinecraftEULA")!)
                    }
                }
                if !problem.isEmpty { Text(problem).foregroundStyle(.red).textSelection(.enabled) }
            }
            .formStyle(.grouped)
            .disabled(busy)

            HStack {
                if busy, let job {
                    JobBar(progress: job)
                } else {
                    if let review {
                        let out = review.mods.filter { excluded[$0.file] ?? $0.quarantined }.count
                        Text("\(review.mods.count - out) mod sul server, \(out) da parte.")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("Chiudi") { dismiss() }
                        .keyboardShortcut(.cancelAction)
                        .disabled(busy)
                    Button("Crea il server", action: build)
                        .buttonStyle(.glassProminent)
                        .disabled(busy || review == nil || name.isEmpty || !eula)
                }
            }
            .buttonStyle(.glass)
            .padding(16)
        }
        .frame(width: 620, height: 680)
        .interactiveDismissDisabled(busy)
        .dropDestination(for: URL.self) { urls, _ in
            guard !busy, let first = urls.first else { return false }
            path = first.path(percentEncoded: false)
            review = nil
            return true
        }
        .onChange(of: path) { review = nil }
    }

    private func rank(_ mod: ModEntry) -> Int {
        mod.ask ? 0 : mod.quarantined ? 1 : 2
    }

    private func choose() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = true
        panel.allowsMultipleSelection = false
        if panel.runModal() == .OK, let url = panel.url { path = url.path(percentEncoded: false) }
    }

    private func saveKey() {
        Task {
            do {
                try await Daemon.send("modpack.setCurseforgeKey", ["key": key])
                key = ""
                problem = ""
            } catch {
                problem = error.localizedDescription
            }
        }
    }

    private func inspect() {
        var params: [String: Any] = ["path": path, "askModrinth": askModrinth]
        if !minecraft.isEmpty { params["minecraft"] = minecraft }
        if !loader.isEmpty { params["loader"] = loader }
        work {
            let result: Review = try await Daemon.job("modpack.inspect", params) { job = $0 }
            excluded = Dictionary(uniqueKeysWithValues: result.mods.map { ($0.file, $0.quarantined) })
            if name.isEmpty { name = result.name }
            review = result
        }
    }

    private func build() {
        guard let review else { return }
        var decisions: [String: String] = [:]
        for mod in review.mods {
            let out = excluded[mod.file] ?? mod.quarantined
            if mod.ask || out != mod.quarantined { decisions[mod.file] = out ? "exclude" : "keep" }
        }
        let params: [String: Any] = [
            "draftId": review.draftId, "decisions": decisions, "name": name,
            "port": Int(port) ?? 25565, "lan": lan, "acceptEula": eula,
        ]
        work {
            let built: Built = try await Daemon.job("modpack.create", params) { job = $0 }
            await model.refresh()
            model.selection = built.id
            dismiss()
        }
    }

    private func work(_ action: @escaping @MainActor () async throws -> Void) {
        busy = true
        job = nil
        problem = ""
        Task { @MainActor in
            do { try await action() } catch { problem = error.localizedDescription }
            busy = false
        }
    }
}
