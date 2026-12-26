import SwiftUI

/// Walking bots that load a test server.
struct BotsView: View {
    let server: Server
    @State private var status: BotsStatus?
    @State private var count = 3
    @State private var problem = ""
    @State private var busy = false

    private var stopped: Bool { !server.isActive }

    var body: some View {
        Panel {
            Card(title: "Bot che camminano (prova di carico)") {
                Text("Giocatori finti che camminano a caso, per vedere come regge il server. Entrano solo in un server di prova: chiuso alla rete e senza controllo degli account.")
                    .foregroundStyle(.secondary)
                if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
                if let status {
                    controls(status)
                } else {
                    ProgressView()
                }
            }
            if let log = status?.log, !log.isEmpty {
                Card(title: "Cosa fanno") {
                    Text(log.joined(separator: "\n")).font(.caption.monospaced()).textSelection(.enabled)
                }
            }
        }
        .buttonStyle(.glass)
        .polling("bots \(server.id) \(server.state)", every: 2) { await load() }
    }

    @ViewBuilder
    private func controls(_ status: BotsStatus) -> some View {
        if !status.node {
            Text("Serve Node.js 22 o più recente (nodejs.org).").foregroundStyle(.red)
        } else if !status.installed {
            Button(status.installing ? "Scarico la libreria…" : "Scarica la libreria dei bot (circa 550 MB, da npm)") {
                run("bots.install", [:])
            }
            .disabled(busy || status.installing)
            if let error = status.installError { Text(error).foregroundStyle(.red) }
        }
        if status.blocker == "lan" {
            Text("Il server è aperto alla rete: usa un server di prova.").foregroundStyle(.yellow)
        } else if status.blocker == "online" {
            Button("Attiva la modalità prova") { setMode(true) }
                .disabled(busy || !stopped)
            Text("Il server non controllerà più gli account: meglio un server apposito.")
                .font(.caption).foregroundStyle(.secondary)
        } else {
            Stepper("Quanti: \(count)", value: $count, in: 1...max(status.most, 1))
            HStack {
                Button("Fai entrare i bot") { run("bots.start", ["instanceId": server.id, "count": count]) }
                    .disabled(busy || server.state != "running" || !status.installed)
                if status.count > 0 {
                    Button("Falli uscire") { run("bots.stop", ["instanceId": server.id]) }
                }
                Button("Chiudi la modalità prova") { setMode(false) }
                    .disabled(busy || !stopped)
            }
        }
    }

    private func setMode(_ enabled: Bool) {
        run("bots.setMode", ["instanceId": server.id, "enabled": enabled])
    }

    private func run(_ method: String, _ params: [String: Any]) {
        busy = true
        problem = ""
        Task {
            do {
                try await Daemon.send(method, params)
            } catch {
                problem = error.localizedDescription
            }
            await load()
            busy = false
        }
    }

    private func load() async {
        do {
            status = try await Daemon.call("bots.status", ["instanceId": server.id])
        } catch {
            problem = error.localizedDescription
        }
    }
}
