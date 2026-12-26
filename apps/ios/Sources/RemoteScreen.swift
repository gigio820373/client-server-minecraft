import SwiftUI

@MainActor
final class Commander: ObservableObject {
    @Published var address = UserDefaults.standard.string(forKey: "address") ?? ""
    @Published var code = UserDefaults.standard.string(forKey: "code") ?? ""
    @Published var servers: [RemoteServer] = []
    @Published var log: [String] = []
    @Published var watching = ""
    @Published var problem = ""
    @Published var linked = false

    private var client: LinkClient { LinkClient(address: address, code: code) }

    func connect() {
        UserDefaults.standard.set(address, forKey: "address")
        UserDefaults.standard.set(code, forKey: "code")
        linked = true
    }

    func refresh() async {
        do {
            servers = try await client.call("list").servers ?? []
            log = watching.isEmpty ? [] : try await client.call("log", watching).lines ?? []
            problem = ""
        } catch {
            if !Task.isCancelled { problem = error.localizedDescription }
        }
    }

    func order(_ action: String, _ id: String) {
        Task {
            do { _ = try await client.call(action, id) } catch { problem = error.localizedDescription }
            await refresh()
        }
    }
}

struct RemoteScreen: View {
    @StateObject private var model = Commander()
    @State private var confirming: RemoteServer?
    @Environment(\.scenePhase) private var phase

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Indirizzo, es. 192.168.1.20", text: $model.address)
                        .keyboardType(.numbersAndPunctuation)
                    TextField("Codice", text: $model.code)
                        .textInputAutocapitalization(.characters)
                        .font(.body.monospaced())
                    Button("Collega") { model.connect() }
                        .disabled(model.address.isEmpty || model.code.isEmpty)
                } header: {
                    Text("Comanda un altro dispositivo")
                } footer: {
                    Text("Sul PC, Mac o tablet Android accendi il telecomando di Cairn e copia qui indirizzo e codice. Stessa rete Wi-Fi.")
                }
                .autocorrectionDisabled()

                if !model.problem.isEmpty {
                    Section { Text(model.problem).foregroundStyle(.red) }
                }
                ForEach(model.servers) { server in
                    Section(server.name) { row(server) }
                }
                Section {
                    Link("☕ Offrimi un caffè", destination: URL(string: "https://ko-fi.com/gigiogi820373")!)
                }
            }
            .navigationTitle("Cairn")
            .task(id: "\(model.linked)\(model.watching)\(phase == .active)") {
                while model.linked, phase == .active, !Task.isCancelled {
                    await model.refresh()
                    try? await Task.sleep(for: .seconds(3))
                }
            }
            .alert("Ci sono giocatori collegati. Fermo?", isPresented: Binding(
                get: { confirming != nil }, set: { if !$0 { confirming = nil } }
            )) {
                Button("Ferma", role: .destructive) {
                    if let server = confirming { model.order("stop", server.id) }
                }
                Button("Annulla", role: .cancel) {}
            }
        }
    }

    @ViewBuilder
    private func row(_ server: RemoteServer) -> some View {
        LabeledContent("\(server.type) \(server.version)", value: words(server))
        if server.state == "stopped" || server.state == "crashed" {
            Button("Avvia") { model.order("start", server.id) }
        } else {
            Button("Ferma", role: .destructive) {
                if server.players > 0 { confirming = server } else { model.order("stop", server.id) }
            }
        }
        Button(model.watching == server.id ? "Nascondi log" : "Log") {
            model.watching = model.watching == server.id ? "" : server.id
            model.log = []
        }
        if model.watching == server.id {
            Text(model.log.isEmpty ? "Niente da mostrare." : model.log.joined(separator: "\n"))
                .font(.caption2.monospaced())
                .textSelection(.enabled)
        }
    }

    private func words(_ server: RemoteServer) -> String {
        switch server.state {
        case "running": "acceso, \(server.players) giocatori"
        case "starting": "si sta accendendo"
        case "stopping": "si sta spegnendo"
        case "crashed": "bloccato da un errore"
        default: "spento"
        }
    }
}
