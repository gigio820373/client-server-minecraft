import SwiftUI

struct FriendsView: View {
    @Environment(AppModel.self) private var model
    let server: Server
    @State private var status: ShareStatus?
    @State private var router: RouterCheck?
    @State private var friend = ""
    @State private var address = ""
    @State private var busy = false
    @State private var message = ""

    private var running: Bool { server.state == "running" }

    var body: some View {
        Panel {
            if !message.isEmpty { Text(message).foregroundStyle(.yellow).textSelection(.enabled) }
            if let status {
                whitelist
                bedrock(status)
                playit(status)
                home(status)
                routerCard(status)
            } else {
                ProgressView("Controllo la rete…")
            }
        }
        .buttonStyle(.glass)
        .disabled(busy)
        .task(id: server.state) { await load() }
    }

    private var whitelist: some View {
        Card(title: "Ammetti solo i tuoi amici") {
            HStack {
                TextField("Nome Minecraft esatto", text: $friend)
                Button("Ammetti") {
                    let name = friend.filter { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "_") }
                    run {
                        try await command("whitelist on")
                        try await command("whitelist add \(name.prefix(16))")
                        message = "Richiesta inviata: l'esito è nella console."
                        friend = ""
                    }
                }
                .disabled(!running || friend.count < 3)
            }
        }
    }

    private func bedrock(_ status: ShareStatus) -> some View {
        Card(title: "Telefono e console (Bedrock)") {
            if !status.crossplay.available && !status.crossplay.enabled {
                Text("Serve un server Paper 1.20.5 o più recente.").foregroundStyle(.secondary)
            } else {
                Text("Aggiunge Geyser, Floodgate e ViaVersion dai siti ufficiali e disattiva la firma della chat.")
                    .font(.caption).foregroundStyle(.secondary)
                Button(status.crossplay.enabled ? "Disattiva" : "Attiva") {
                    set("share.setCrossplay", !status.crossplay.enabled)
                }
                .disabled(server.isActive)
                if status.crossplay.enabled {
                    Button("Aggiorna i plugin") { set("share.setCrossplay", true) }
                        .disabled(server.isActive)
                }
                if server.isActive { Text("Per cambiare i plugin ferma il server.").font(.caption) }
                if status.crossplay.enabled {
                    Toggle("Lascia entrare i giocatori Bedrock (vale subito)", isOn: Binding(
                        get: { status.crossplay.open },
                        set: { set("share.setBedrock", $0) }
                    ))
                    if !status.crossplay.open {
                        Text("Chiuso: chi è dentro da Bedrock viene fatto uscire.")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    if let port = status.crossplay.port {
                        Copyable(label: "Porta UDP", value: String(port))
                    }
                    if status.lan, let network = status.network {
                        Copyable(label: "Indirizzo per Bedrock", value: network.localIp)
                    }
                    Text("La porta è UDP: accetta la richiesta del firewall. Da fuori casa serve un tunnel o una porta UDP separata.")
                        .font(.caption).foregroundStyle(.secondary)
                    if !status.lan {
                        Text("Apri il server alla rete (qui sotto) per far entrare gli altri.").foregroundStyle(.yellow)
                    }
                }
            }
        }
    }

    private func playit(_ status: ShareStatus) -> some View {
        Card(title: "Da fuori casa: tunnel playit.gg (gratis)") {
            if status.plugin.available {
                Text("Modo facile: 1. Attiva (a server fermo). 2. Avvia il server. 3. Premi Collega a playit. 4. L'indirizzo compare qui.")
                    .font(.callout)
                Button(status.plugin.enabled ? "Disattiva il plugin playit" : "Attiva") {
                    run { try await Daemon.send("share.setPlayit", ["instanceId": server.id, "enabled": !status.plugin.enabled]) }
                }
                .disabled(server.isActive)
                if let claim = status.plugin.claim, let url = URL(string: claim) {
                    Link("Collega a playit", destination: url)
                }
                if status.plugin.enabled, let found = status.plugin.address {
                    Copyable(label: "Da dare agli amici", value: found)
                } else if status.plugin.enabled && server.isActive {
                    Text("Riapri questa scheda tra qualche secondo per vedere link e indirizzo.").font(.caption)
                }
                Divider()
                Text("Oppure con il programma playit:").font(.caption)
            }
            Text("Servizio di terzi: il traffico passa dai suoi server. Programma e account li crei tu.")
                .font(.caption).foregroundStyle(.secondary)
            Text(status.playit.running ? "playit è attivo" : status.playit.installed ? "playit è installato ma fermo" : "playit non è installato")
            if !status.playit.installed {
                Link("Scarica playit (.pkg)", destination: URL(string: "https://playit.gg/download")!)
            }
            Text("1. Installa playit. 2. Aprilo e premi il link per collegare questo Mac al tuo account. 3. Sul sito, in Tunnels, scegli questo Mac e Minecraft Java, poi Create tunnel. 4. Premi Copy address e incolla qui: finisce di solito con .joinmc.link o .playit.gg. Un codice senza punti non è l'indirizzo e non va dato a nessuno.")
                .font(.callout)
            Link("Apri la pagina dei tunnel", destination: URL(string: "https://playit.gg/account/tunnels")!)
            Copyable(label: "Indirizzo locale del tunnel", value: "localhost:\(status.port)")
            HStack {
                TextField("nome-nome.gl.joinmc.link", text: $address)
                Button("Salva") {
                    run { try await Daemon.send("share.saveAddress", ["instanceId": server.id, "address": address]) }
                }
            }
            if let saved = status.address { Copyable(label: "Da dare agli amici", value: saved) }
        }
    }

    private func home(_ status: ShareStatus) -> some View {
        Card(title: "Stessa rete o Tailscale") {
            if !status.lan {
                Text("Ora il server ascolta solo su questo Mac.")
                Button("Apri alla rete") {
                    run {
                        try await Daemon.send("instance.setNetwork", ["instanceId": server.id, "lan": true])
                        await model.refresh()
                    }
                }
                .disabled(server.isActive)
            } else {
                if let network = status.network {
                    Copyable(label: "In casa", value: "\(network.localIp):\(status.port)")
                }
                if let ip = status.tailscale.ip {
                    Text("Dalla pagina Machines di Tailscale usa Share su questo Mac e manda il link di invito.")
                        .font(.callout)
                    Copyable(label: "Tailscale", value: "\(ip):\(status.port)")
                } else {
                    Text(status.tailscale.installed
                        ? "Tailscale è installato ma non connesso: accedi e riapri questa scheda."
                        : "Tailscale non è installato.")
                        .foregroundStyle(.secondary)
                }
            }
        }
    }

    private func routerCard(_ status: ShareStatus) -> some View {
        Card(title: "Porta sul router") {
            Text("Espone il server a tutta Internet: tieni attiva la whitelist. L'indirizzo pubblico è chiesto ad api.ipify.org.")
                .font(.caption).foregroundStyle(.secondary)
            if !status.lan {
                Text("Prima apri il server alla rete.")
            } else {
                Button("Controlla il mio router") {
                    run {
                        router = try await Daemon.call("share.checkRouter", ["instanceId": server.id, "askPublicIp": true])
                    }
                }
                if let router {
                    Text(reach(router.reachability))
                    if let error = router.upnpError, !router.upnp { Text(error).font(.caption) }
                    if let ip = router.publicIp { Copyable(label: "Indirizzo", value: "\(ip):\(status.port)") }
                }
                if let port = status.routerPortOpen {
                    Button("Chiudi la porta \(port)") {
                        run { try await Daemon.send("share.closeRouter", ["instanceId": server.id]) }
                    }
                } else if let router, router.upnp, router.reachability != "carrier_nat" {
                    Button("Apri la porta \(status.port) (UPnP)") {
                        run { try await Daemon.send("share.openRouter", ["instanceId": server.id]) }
                    }
                    .disabled(!running)
                }
                if let network = status.network { manual(network, status.port) }
            }
        }
    }

    @ViewBuilder
    private func manual(_ network: ShareStatus.Network, _ port: Int) -> some View {
        Text("A mano, se l'automatico non va").font(.headline)
        if let page = URL(string: "http://\(network.gateway)") {
            Link("Apri la pagina del router (\(network.gateway))", destination: page)
        }
        Text("Cerca \"Port forwarding\", \"Virtual server\" o \"Inoltro porte\" e crea una regola:")
        Copyable(label: "Protocollo", value: "TCP")
        Copyable(label: "Porta esterna (WAN)", value: String(port))
        Copyable(label: "Indirizzo IP interno", value: network.localIp)
        Copyable(label: "Porta interna (LAN)", value: String(port))
        Text("Nel router riserva l'indirizzo \(network.localIp) a questo Mac (prenotazione DHCP), o la regola smetterà di funzionare quando cambia.")
            .font(.caption).foregroundStyle(.secondary)
    }

    private func reach(_ value: String) -> String {
        switch value {
        case "direct": "Il router ha l'indirizzo pubblico: aprire la porta può funzionare."
        case "carrier_nat": "Sei dietro il CGNAT del provider: la porta non funzionerà. Usa un tunnel."
        case "double_nat": "Il router è dietro un altro router: più semplice un tunnel."
        default: "Non posso stabilire se la porta sarà raggiungibile da fuori."
        }
    }

    private func command(_ line: String) async throws {
        try await Daemon.send("instance.command", ["instanceId": server.id, "line": line])
    }

    private func set(_ method: String, _ enabled: Bool) {
        run { try await Daemon.send(method, ["instanceId": server.id, "enabled": enabled]) }
    }

    private func run(_ action: @escaping @MainActor () async throws -> Void) {
        busy = true
        message = ""
        Task { @MainActor in
            do { try await action() } catch { message = error.localizedDescription }
            await load()
            busy = false
        }
    }

    private func load() async {
        do {
            let next: ShareStatus = try await Daemon.call("share.status", ["instanceId": server.id])
            status = next
            if address.isEmpty { address = next.address ?? "" }
        } catch {
            message = error.localizedDescription
        }
    }
}
