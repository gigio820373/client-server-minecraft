import SwiftUI

struct ModsView: View {
    let server: Server
    @State private var mods: [ModEntry] = []
    @State private var problem = ""

    var body: some View {
        Panel {
            if server.isActive { Text("Ferma il server per spostare le mod.").foregroundStyle(.yellow) }
            if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
            if mods.isEmpty { Text("Nessuna mod registrata per questo server.").foregroundStyle(.secondary) }
            ForEach(mods.sorted { $0.quarantined && !$1.quarantined }) { mod in
                HStack {
                    Circle().fill(mod.quarantined ? .red : .green).frame(width: 8, height: 8)
                    VStack(alignment: .leading) {
                        Text(mod.name).lineLimit(1).help(mod.file)
                        Text((mod.quarantined ? "in quarantena" : "attiva") + (mod.reason.isEmpty ? "" : " · \(mod.reason)"))
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button(mod.quarantined ? "Ripristina" : "Metti da parte") { toggle(mod) }
                        .buttonStyle(.glass)
                        .disabled(server.isActive)
                }
                .glassCard()
            }
        }
        .task {
            do {
                mods = try await Daemon.call("instance.mods", ["instanceId": server.id])
            } catch {
                problem = error.localizedDescription
            }
        }
    }

    private func toggle(_ mod: ModEntry) {
        Task {
            do {
                mods = try await Daemon.call(
                    "instance.setMod", ["instanceId": server.id, "file": mod.file, "enabled": mod.quarantined])
                problem = ""
            } catch {
                problem = error.localizedDescription
            }
        }
    }
}
