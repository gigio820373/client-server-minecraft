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
                Text("In gioco ogni giocatore scrive /bot per chiamare il suo aiutante e aprire il menu. Coltiva, alleva, raccoglie materiali, scava e costruisce con anteprima e conferma, usa fornaci e casse, crea oggetti, difende e consiglia cosa fare. Le impostazioni sono in plugins/CairnBridge/config.yml, nella scheda dei file. Rispetta i permessi del proprietario. La prima volta riavvia il server.")
                    .font(.callout).foregroundStyle(.secondary)
                if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
            }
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
