import SwiftUI

private struct MapDone: Decodable { let exported: String? }

/// "Create from the map": Arnis turns a real place into this server's world.
struct MapWorldView: View {
    let server: Server
    @State private var point = ""
    @State private var side = 500
    @State private var job: JobProgress?
    @State private var message = ""
    @State private var problem = ""

    var body: some View {
        Panel {
            Card(title: "Crea il mondo da un posto vero") {
                Text("In Google Maps fai clic destro sul punto, clicca le coordinate per copiarle e incollale qui. A server fermo; il mondo attuale viene messo da parte, non cancellato.")
                    .foregroundStyle(.secondary)
                TextField("45.4642, 9.1900", text: $point)
                Picker("Grandezza", selection: $side) {
                    Text("isolato (250 m)").tag(250)
                    Text("quartiere (500 m)").tag(500)
                    Text("zona (1 km)").tag(1000)
                    Text("grande (2 km, lento)").tag(2000)
                }
                Button("Crea la mappa") { Task { await build() } }
                    .buttonStyle(.glassProminent)
                    .disabled(job != nil || point.isEmpty)
                if let job { JobBar(progress: job) }
                if !message.isEmpty { Text(message).textSelection(.enabled) }
                if !problem.isEmpty { Text(problem).foregroundStyle(.red).textSelection(.enabled) }
            }
            Card(title: "Crediti") {
                Text("Mondo generato con Arnis di Louis Erbkamm (louis-e) e collaboratori (Apache 2.0). Dati © OpenStreetMap contributors. Building data by the Arnis project: solo uso non commerciale.")
                Link("Progetto Arnis", destination: URL(string: "https://github.com/louis-e/arnis")!)
                Link("OpenStreetMap", destination: URL(string: "https://www.openstreetmap.org/copyright")!)
            }
        }
    }

    private func build() async {
        message = ""
        problem = ""
        defer { job = nil }
        do {
            let done: MapDone = try await Daemon.job(
                "world.fromMap", ["instanceId": server.id, "point": point, "side": side]
            ) { job = $0 }
            message = "Fatto: avvia il server per esplorare la tua zona."
            if let path = done.exported { message += " Copia per telefono e tablet: \(path)" }
        } catch {
            problem = error.localizedDescription
        }
    }
}
