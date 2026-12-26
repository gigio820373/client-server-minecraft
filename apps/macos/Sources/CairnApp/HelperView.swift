import SwiftUI

struct HelperView: View {
    let server: Server
    @State private var status: HelperStatus?
    @State private var problem = ""

    var body: some View {
        Panel {
            Card(title: "Aiutante in gioco") {
                if let status, status.available {
                    Toggle("Permetti l'aiutante su questo server", isOn: Binding(
                        get: { status.enabled },
                        set: { set($0) }
                    ))
                    .toggleStyle(.switch)
                } else if status != nil {
                    Text("Serve un server Paper o Purpur.").foregroundStyle(.secondary)
                }
                Text("In gioco ogni giocatore scrive /bot per chiamare il suo aiutante e aprire il menu. Coltiva, alleva, raccoglie materiali, scava e costruisce con anteprima e conferma, usa fornaci e casse, crea oggetti, difende e consiglia cosa fare. Rispetta i permessi del proprietario. La prima volta riavvia il server.")
                    .font(.callout).foregroundStyle(.secondary)
                if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
            }
            if status?.enabled == true { HelperSettings(server: server) }
        }
        .task { await load() }
    }

    private func load() async {
        do {
            status = try await Daemon.call("helper.get", ["instanceId": server.id])
        } catch {
            problem = error.localizedDescription
        }
    }

    private func set(_ enabled: Bool) {
        Task {
            do {
                try await Daemon.send("helper.set", ["instanceId": server.id, "enabled": enabled])
                problem = ""
            } catch {
                problem = error.localizedDescription
            }
            await load()
        }
    }
}

private struct HelperField: Identifiable {
    let key: String
    let label: String
    var id: String { key }
}

private struct ConfigText: Decodable {
    let text: String
    let hash: String
}

/// The helper's limits, kept by the plugin in its own file.
private struct HelperSettings: View {
    let server: Server
    @State private var file: ConfigText?
    @State private var text = ""
    @State private var note = ""
    @State private var busy = false

    private let path = "plugins/CairnBridge/config.yml"
    private let numbers = [
        HelperField(key: "max-aiutanti", label: "Aiutanti insieme (0-100)"),
        HelperField(key: "raggio", label: "Distanza di lavoro, blocchi (8-48)"),
        HelperField(key: "blocchi-massimi", label: "Blocchi per scavo o costruzione (1-4096)"),
        HelperField(key: "animali-massimi", label: "Animali per specie (2-64)"),
    ]
    private let switches = [
        HelperField(key: "combattimento", label: "Combattono i mostri"),
        HelperField(key: "scavo-e-costruzione", label: "Possono scavare e costruire"),
    ]

    var body: some View {
        Card(title: "Impostazioni dell'aiutante") {
            if let file {
                ForEach(numbers) { item in
                    HStack {
                        Text(item.label)
                        Spacer()
                        TextField("", text: Binding(
                            get: { value(item.key) },
                            set: { change(item.key, $0.filter(\.isNumber)) }
                        ))
                        .textFieldStyle(.roundedBorder)
                        .frame(width: 90)
                    }
                }
                ForEach(switches) { item in
                    Toggle(item.label, isOn: Binding(
                        get: { value(item.key) != "false" },
                        set: { change(item.key, $0 ? "true" : "false") }
                    ))
                }
                Button("Salva impostazioni") { save(file.hash) }
                    .buttonStyle(.glassProminent)
                    .disabled(server.isActive || busy || text == file.text)
                if server.isActive {
                    Text("Per salvare ferma prima il server.").font(.callout).foregroundStyle(.secondary)
                }
                if !note.isEmpty { Text(note).foregroundStyle(.secondary) }
            } else {
                Text("Compaiono dopo il primo avvio con l'aiutante permesso.").foregroundStyle(.secondary)
            }
        }
        .task(id: server.state) { await load() }
    }

    private func pattern(_ key: String) -> NSRegularExpression? {
        try? NSRegularExpression(pattern: "^\(key):[ \\t]*([^#\\r\\n]*)", options: .anchorsMatchLines)
    }

    private func value(_ key: String) -> String {
        guard let match = pattern(key)?.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)),
              let found = Range(match.range(at: 1), in: text) else { return "" }
        return text[found].trimmingCharacters(in: .whitespaces)
    }

    private func change(_ key: String, _ next: String) {
        guard let expression = pattern(key) else { return }
        text = expression.stringByReplacingMatches(
            in: text, range: NSRange(text.startIndex..., in: text), withTemplate: "\(key): \(next)")
        note = ""
    }

    private func load() async {
        file = try? await Daemon.call("files.read", ["instanceId": server.id, "path": path])
        text = file?.text ?? ""
    }

    private func save(_ hash: String) {
        busy = true
        Task {
            do {
                try await Daemon.send("files.write", ["instanceId": server.id, "path": path, "text": text, "hash": hash])
                await load()
                note = "Salvato."
            } catch {
                note = error.localizedDescription
            }
            busy = false
        }
    }
}
