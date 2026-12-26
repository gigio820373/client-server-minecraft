import AppKit
import SwiftUI

struct RemoteStatus: Decodable, Equatable {
    struct Account: Decodable, Equatable {
        struct Person: Decodable, Equatable, Identifiable {
            let id: String
            let name: String
        }
        let configured: Bool
        let name: String?
        let online: Bool?
        let error: String?
        let people: [Person]?
    }
    let telegram: Account
    let discord: Account
    let console: Bool
    let notices: Bool
}

private struct Pairing: Decodable {
    let code: String
    let url: String
    let invite: String?
    let seconds: Int
}

/// Guided set-up of the Telegram and Discord bots.
struct RemoteView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var status: RemoteStatus?
    @State private var problem = ""

    var body: some View {
        VStack(spacing: 0) {
            Form {
                Section {
                    Text("Con un bot tuo, gratuito. Risponde solo a chi scrive il codice mostrato qui, e non apre porte. Funziona finché questo Mac è acceso.")
                        .foregroundStyle(.secondary)
                }
                PhoneLinkSection()
                if let status {
                    BotSection(service: "telegram", account: status.telegram, reload: load)
                    BotSection(service: "discord", account: status.discord, reload: load)
                    Section("Opzioni") {
                        Toggle("Avvisami quando un server si accende, si spegne o si blocca", isOn: Binding(
                            get: { status.notices },
                            set: { options(console: status.console, notices: $0) }
                        ))
                        Toggle("Permetti qualsiasi comando di console", isOn: Binding(
                            get: { status.console },
                            set: { options(console: $0, notices: status.notices) }
                        ))
                        if status.console {
                            Text("Chi è collegato può fare tutto, anche darsi i permessi di amministratore. Attivalo solo per te.")
                                .font(.caption).foregroundStyle(.red)
                        }
                    }
                }
                if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
            }
            .formStyle(.grouped)

            HStack {
                Spacer()
                Button("Chiudi") { dismiss() }
                    .buttonStyle(.glassProminent)
                    .keyboardShortcut(.cancelAction)
            }
            .padding(16)
        }
        .frame(width: 600, height: 700)
        .polling("remote", every: 2) { await load() }
    }

    private func load() async {
        do {
            let next: RemoteStatus = try await Daemon.call("remote.get")
            if next != status { status = next }
        } catch {
            problem = error.localizedDescription
        }
    }

    private func options(console: Bool, notices: Bool) {
        Task {
            do {
                try await Daemon.send("remote.options", ["console": console, "notices": notices])
            } catch {
                problem = error.localizedDescription
            }
            await load()
        }
    }
}

private struct LinkStatus: Decodable, Equatable {
    let enabled: Bool
    let code: String
    let address: String?
    let error: String?
}

/// The Cairn app on a phone or tablet, on the same network. Off until asked.
private struct PhoneLinkSection: View {
    @State private var link: LinkStatus?
    @State private var problem = ""

    var body: some View {
        Section("App Cairn su iPhone, iPad o Android") {
            Toggle("Permetti il telecomando dalla stessa rete", isOn: Binding(
                get: { link?.enabled ?? false },
                set: { on in call("link.set", ["enabled": on]) }
            ))
            if let link, link.enabled {
                LabeledContent("Indirizzo", value: link.address ?? "nessuna rete")
                Text(link.code).font(.title2.monospaced()).textSelection(.enabled)
                Text("Solo stato, log, avvia e ferma.").font(.caption).foregroundStyle(.secondary)
                Button("Nuovo codice (scollega tutti)") { call("link.newCode") }
            }
            if let error = link?.error { Text(error).foregroundStyle(.red) }
            if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
        }
        .task { await load("link.get") }
    }

    private func call(_ method: String, _ params: [String: Any] = [:]) {
        Task { await load(method, params) }
    }

    private func load(_ method: String, _ params: [String: Any] = [:]) async {
        do {
            link = try await Daemon.call(method, params)
        } catch {
            problem = error.localizedDescription
        }
    }
}

private struct BotSection: View {
    let service: String
    let account: RemoteStatus.Account
    let reload: () async -> Void

    @State private var token = ""
    @State private var pairing: Pairing?
    @State private var until = Date.distantPast
    @State private var busy = false
    @State private var problem = ""

    private var telegram: Bool { service == "telegram" }
    private var title: String { telegram ? "Telegram" : "Discord" }
    private var people: [RemoteStatus.Account.Person] { account.people ?? [] }

    var body: some View {
        Section(title) {
            if account.configured {
                LabeledContent("@\(account.name ?? "")", value: account.online == true ? "collegato" : "in attesa di collegamento")
            }
            if let error = account.error { Text(error).foregroundStyle(.red) }
            if account.configured { pair } else { create }
            if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
        }
        // The code goes away as soon as somebody used it.
        .onChange(of: people.count) { before, after in
            if after > before { pairing = nil }
        }
    }

    @ViewBuilder private var create: some View {
        Text(telegram
            ? "1 · Apri BotFather, scrivi /newbot, scegli un nome e un nome utente che finisce per “bot”."
            : "1 · Premi “New Application”, dai un nome, poi nella scheda “Bot” premi “Reset Token”.")
        Link(telegram ? "Apri BotFather" : "Apri il sito sviluppatori",
             destination: URL(string: telegram ? "https://t.me/BotFather" : "https://discord.com/developers/applications")!)
        Text("2 · Incolla qui il token. È la chiave del bot: non darla a nessuno.")
        HStack {
            SecureField("Token", text: $token)
            Button("Controlla e salva") {
                run {
                    try await Daemon.send("remote.connect", ["service": service, "token": token])
                    token = ""
                }
            }
            .buttonStyle(.glass)
            .disabled(busy || token.isEmpty)
        }
    }

    @ViewBuilder private var pair: some View {
        if let pairing, until > .now {
            if let invite = pairing.invite, let url = URL(string: invite), people.isEmpty {
                Text("3 · Metti il bot in un tuo server Discord (se non ne hai uno, crealo con il “+”).")
                Link("Invita il bot", destination: url)
            }
            Text(telegram
                ? "3 · Apri la chat e premi “Avvia”, oppure scrivi il codice al bot."
                : "4 · Clicca il bot nella lista dei membri e scrivigli il codice in privato.")
            Text(pairing.code)
                .font(.title.monospaced())
                .textSelection(.enabled)
            HStack {
                if let url = URL(string: pairing.url) { Link("Apri \(title)", destination: url) }
                Button("Copia") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(telegram ? pairing.url : pairing.code, forType: .string)
                }
                .buttonStyle(.glass)
            }
            Text("Vale 10 minuti e per una persona sola.").font(.caption).foregroundStyle(.secondary)
        } else {
            Button(people.isEmpty ? "Collega il mio account" : "Collega un'altra persona") {
                run {
                    let next: Pairing = try await Daemon.call("remote.pair", ["service": service])
                    until = .now.addingTimeInterval(Double(next.seconds))
                    pairing = next
                }
            }
            .buttonStyle(.glassProminent)
            .disabled(busy)
        }
        ForEach(people) { person in
            LabeledContent(person.name) {
                Button("Scollega") {
                    run { try await Daemon.send("remote.unlink", ["service": service, "id": person.id]) }
                }
            }
        }
        if !people.isEmpty {
            Text("Scrivi “aiuto” al bot per vedere i comandi.").font(.caption).foregroundStyle(.secondary)
        }
        Button("Rimuovi il bot da Cairn", role: .destructive) {
            run { try await Daemon.send("remote.disconnect", ["service": service]) }
        }
        .disabled(busy)
    }

    private func run(_ action: @escaping @MainActor () async throws -> Void) {
        busy = true
        problem = ""
        Task { @MainActor in
            do { try await action() } catch { problem = error.localizedDescription }
            await reload()
            busy = false
        }
    }
}
