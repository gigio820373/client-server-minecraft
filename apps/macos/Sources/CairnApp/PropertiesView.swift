import SwiftUI

private struct Property: Decodable, Identifiable {
    struct Kind: Decodable {
        let type: String
        let min: Double?
        let max: Double?
        /// Pairs of value and Italian name.
        let values: [[String]]?
    }
    let key: String
    let group: String
    let label: String
    let hint: String
    let kind: Kind
    let `default`: String?
    let advanced: Bool
    let locked: String?
    let live: Bool
    let canBeLive: Bool
    let saved: String?
    let active: String?
    let pending: String?
    var id: String { key }

    /// The value the next start will use.
    var planned: String { pending ?? saved ?? `default` ?? "" }

    func shown(_ value: String) -> String {
        switch kind.type {
        case "bool": return value == "true" ? "sì" : "no"
        case "choice": return kind.values?.first { $0.first == value }?.last ?? value
        default: return value.isEmpty ? "vuoto" : value
        }
    }
}

private struct PropertyList: Decodable {
    struct Management: Decodable { let available: Bool; let enabled: Bool; let connected: Bool }
    let properties: [Property]
    let running: Bool
    let fileMissing: Bool
    let management: Management
}

private struct AccessFinding: Decodable, Identifiable {
    let level: String
    let title: String
    let detail: String
    var id: String { title }
}

private struct SetOutcome: Decodable {
    let state: String
    let problem: String?
}

/// `server.properties` as a form: what is in use, what is saved, what waits.
struct PropertiesView: View {
    let server: Server
    @State private var view: PropertyList?
    @State private var access: [AccessFinding] = []
    @State private var changes: [String: String] = [:]
    @State private var identities = false
    @State private var advanced = false
    @State private var search = ""
    @State private var work = Work()

    private var groups: [(name: String, items: [Property])] {
        let all = (view?.properties ?? []).filter { property in
            search.isEmpty
                ? advanced || !property.advanced || property.pending != nil
                : "\(property.key) \(property.label) \(property.hint)".localizedCaseInsensitiveContains(search)
        }
        var names = [String]()
        for property in all where !names.contains(property.group) { names.append(property.group) }
        return names.map { name in (name, all.filter { $0.group == name }) }
    }

    /// Players get another identity when this one changes.
    private var newIdentities: Bool {
        guard let wanted = changes["online-mode"],
              let property = view?.properties.first(where: { $0.key == "online-mode" }) else { return false }
        return wanted != property.planned
    }

    var body: some View {
        VStack(spacing: 0) {
            Panel {
                if let view {
                    if view.fileMissing {
                        Text("Avvia il server almeno una volta: crea lui le impostazioni.").foregroundStyle(.secondary)
                    } else {
                        content(view)
                    }
                } else {
                    WorkView(work: work)
                }
            }
            if view != nil { bar }
        }
        .task(id: server.state) { await load() }
        // Consent is for the change on the screen, not for the next one.
        .onChange(of: newIdentities) { if !newIdentities { identities = false } }
    }

    @ViewBuilder
    private func content(_ view: PropertyList) -> some View {
        Card(title: "Chi può entrare") {
            ForEach(access) { finding in
                VStack(alignment: .leading) {
                    Text(finding.title).foregroundStyle(colour(finding.level))
                    Text(finding.detail).font(.caption).foregroundStyle(.secondary)
                }
            }
        }
        if view.management.available {
            Card(title: "Modifiche in diretta") {
                Toggle("Attive dal prossimo avvio", isOn: Binding(
                    get: { view.management.enabled },
                    set: { enabled in
                        work.act {
                            try await Daemon.send("properties.setLive", ["instanceId": server.id, "enabled": enabled])
                            await load()
                        }
                    }
                ))
                .disabled(work.running)
                Text("Usa il canale di gestione di Minecraft, solo su questo Mac e con una chiave nuova a ogni avvio."
                    + (view.running && view.management.enabled ? (view.management.connected ? " Collegato." : " Non ancora collegato.") : ""))
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
        HStack {
            TextField("Cerca un'impostazione", text: $search).textFieldStyle(.roundedBorder)
            Toggle("Tutte", isOn: $advanced).toggleStyle(.checkbox)
        }
        ForEach(groups, id: \.name) { group in
            Card(title: group.name) {
                ForEach(group.items) { property in row(property, running: view.running) }
            }
        }
    }

    private var bar: some View {
        VStack(alignment: .leading, spacing: 8) {
            if newIdentities {
                Toggle("Ho capito: i giocatori cambiano identità, quindi inventari e progressi di prima non si vedranno più. Restano nei file e nel backup che Cairn fa adesso.", isOn: $identities)
                    .toggleStyle(.checkbox)
                    .foregroundStyle(.yellow)
            }
            HStack {
                Button(changes.isEmpty ? "Salva" : "Salva \(changes.count) \(changes.count == 1 ? "modifica" : "modifiche")") { save() }
                    .buttonStyle(.glassProminent)
                    .disabled(changes.isEmpty || work.running || (newIdentities && !identities))
                Button("Annulla") { changes = [:] }
                    .buttonStyle(.glass)
                    .disabled(changes.isEmpty || work.running)
                WorkView(work: work)
                Spacer()
            }
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 10)
    }

    private func row(_ property: Property, running: Bool) -> some View {
        let value = Binding<String>(
            get: { changes[property.key] ?? property.planned },
            set: { changes[property.key] = $0 == property.planned ? nil : $0 })
        return VStack(alignment: .leading, spacing: 2) {
            HStack {
                Text(property.label)
                if changes[property.key] != nil { Text("●").foregroundStyle(Theme.ember) }
                Spacer()
                control(property, value)
            }
            .disabled(property.locked != nil || work.running)
            Text(note(property, running: running)).font(.caption).foregroundStyle(.secondary)
            if property.pending != nil || (running && property.active != nil && property.active != property.planned) {
                HStack {
                    Text("Adesso: \(property.shown(property.active ?? property.saved ?? "")). Dal prossimo avvio: \(property.shown(property.planned)).")
                        .font(.caption).foregroundStyle(.yellow)
                    if property.pending != nil {
                        Button("Lascia com'è") {
                            work.act {
                                try await Daemon.send("properties.forget", ["instanceId": server.id, "key": property.key])
                                await load()
                            }
                        }
                        .buttonStyle(.link)
                        .disabled(work.running)
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func control(_ property: Property, _ value: Binding<String>) -> some View {
        switch property.kind.type {
        case "bool":
            Toggle("", isOn: Binding(get: { value.wrappedValue == "true" }, set: { value.wrappedValue = $0 ? "true" : "false" }))
                .labelsHidden()
        case "choice":
            Picker("", selection: value) {
                let known = property.kind.values ?? []
                if !known.contains(where: { $0.first == value.wrappedValue }) { Text(value.wrappedValue).tag(value.wrappedValue) }
                ForEach(known, id: \.self) { pair in Text(pair.last ?? "").tag(pair.first ?? "") }
            }
            .labelsHidden()
            .frame(width: 220)
        default:
            TextField(property.default ?? "", text: value).frame(width: 220)
        }
    }

    private func note(_ property: Property, running: Bool) -> String {
        var text = [property.locked ?? property.hint, property.key].filter { !$0.isEmpty }.joined(separator: " ")
        if running && property.locked == nil {
            text += property.live ? " · subito" : property.canBeLive ? " · subito, con le modifiche in diretta" : " · dal riavvio"
        }
        return text
    }

    private func colour(_ level: String) -> Color {
        switch level {
        case "danger": .red
        case "warning": .yellow
        default: .green
        }
    }

    private func load() async {
        do {
            view = try await Daemon.call("properties.get", ["instanceId": server.id])
            access = try await Daemon.call("access.check", ["instanceId": server.id])
        } catch {
            work.problem = error.localizedDescription
        }
    }

    private func save() {
        let params: [String: Any] = ["instanceId": server.id, "changes": changes, "identities": identities]
        work.act {
            let outcome: [String: SetOutcome] = try await Daemon.call("properties.set", params)
            changes = [:]
            let count = { (state: String) in outcome.values.filter { $0.state == state }.count }
            var parts = [String]()
            if count("live") > 0 { parts.append("\(count("live")) già attive.") }
            if count("restart") > 0 { parts.append("\(count("restart")) dal prossimo avvio.") }
            if count("saved") > 0 { parts.append("\(count("saved")) salvate.") }
            parts += outcome.compactMap { key, one in one.problem.map { "\(key): \($0)." } }
            work.message = parts.joined(separator: " ")
            await load()
        }
    }
}
