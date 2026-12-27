import SwiftUI

struct MapSetting: Decodable, Identifiable {
    struct Kind: Decodable {
        let type: String
        let `default`: JSONValue?
        let min: Double?
        let max: Double?
        let step: Double?
        /// Pairs of value and Italian name.
        let values: [[String]]?
        let names: [[String]]?
    }
    let key: String
    let group: String
    let label: String
    let hint: String
    let kind: Kind
    let advanced: Bool
    let inProject: String
    var id: String { key }

    /// What it is worth when nobody touched it.
    var initial: JSONValue {
        switch kind.type {
        case "switch", "int", "number": return kind.default ?? .null
        case "without": return .bool(true)
        case "flag": return .bool(false)
        case "choice": return .text(key == "christmas" ? "off" : kind.values?.first?.first ?? "")
        case "shares": return .object([:])
        default: return .text("")
        }
    }
}

private struct MapProfile: Decodable, Identifiable {
    let id: String?
    let name: String
    let about: String?
    let settings: [String: JSONValue]
    var key: String { id ?? name }
}

private struct MapOptions: Decodable {
    let version: String
    let settings: [MapSetting]
    let profiles: [MapProfile]
    let credits: String
    let hasMapillaryToken: Bool
}

private struct SavedDrawing: Decodable, Identifiable {
    struct Request: Decodable {
        let area: [Double]?
        let shapes: [[[Double]]]?
        let spawn: [Double]?
        let settings: [String: JSONValue]
        let project: Bool
        let worldId: String?
    }
    let id: String
    let name: String
    let request: Request
}

private struct MapCheck: Decodable {
    let km2: Double
    let blocks: [Double]
    let warnings: [String]
    let sources: [String]
}

private struct MapDone: Decodable {
    let exported: String?
    let problem: String?
    let kept: String?
}

private struct Saved: Decodable { let id: String }

/// A real place, chosen on a map, becomes a Minecraft world.
struct GeneratorView: View {
    @Environment(AppModel.self) private var model
    let open: (String) -> Void
    @State private var options: MapOptions?
    @State private var drawing = Drawing()
    @State private var values: [String: JSONValue] = [:]
    @State private var name = ""
    @State private var project = false
    @State private var growing = ""
    @State private var target = ""
    @State private var exportZip = false
    @AppStorage("map:advanced") private var advanced = false
    @State private var relief = false
    @State private var accepted = false
    @State private var check: MapCheck?
    @State private var problem = ""
    @State private var saved: [SavedDrawing] = []
    @State private var opened = ""
    @State private var projects: [World] = []
    @State private var token = ""
    /// The request that would change existing land: consent is for that one only.
    @State private var asked = ""
    @State private var work = Work()

    private var ready: Bool { (drawing.shape?.count ?? 0) > 2 || (drawing.shape == nil && drawing.area != nil) }
    private var current: World? { projects.first { $0.id == growing } }

    private var heavy: Bool {
        guard let blocks = check?.blocks, blocks.count == 2 else { return false }
        return blocks[0] * blocks[1] > 200e6
    }

    private var request: [String: Any] {
        var all: [String: Any] = [
            "settings": values.mapValues(\.plain), "name": name, "project": project && growing.isEmpty,
        ]
        if let shape = drawing.shape {
            all["shapes"] = [shape]
        } else if let area = drawing.area {
            all["area"] = area
        }
        if let spawn = drawing.spawn { all["spawn"] = spawn }
        if !growing.isEmpty { all["worldId"] = growing }
        return all
    }

    /// Changes whenever the request does.
    private var fingerprint: String {
        let data = try? JSONSerialization.data(withJSONObject: request, options: [.sortedKeys])
        return data.map { String(decoding: $0, as: UTF8.self) } ?? ""
    }

    var body: some View {
        Panel {
            if let options {
                place
                Card(title: "Come lo vuoi") { settings(options) }
                make
                LiveWorldCard(drawing: drawing, values: values, projects: projects, open: open)
                credits(options)
            } else {
                WorkView(work: work)
            }
        }
        .navigationTitle("Generatore mondi")
        .navigationSubtitle("")
        .task { await load() }
        .task(id: fingerprint) { await estimate() }
        // Consent is for this size, not for the next one.
        .onChange(of: check?.blocks) { accepted = false }
    }

    private var place: some View {
        Card(title: "Scegli il posto") {
            if !saved.isEmpty {
                HStack {
                    Picker("Zone salvate", selection: Binding<String>(get: { opened }, set: { opened = $0; restore($0) })) {
                        Text("Scegli…").tag("")
                        ForEach(saved) { Text($0.name).tag($0.id) }
                    }
                    if !opened.isEmpty {
                        Button("Dimentica questa zona") {
                            work.act {
                                try await Daemon.send("map.delete", ["id": opened])
                                opened = ""
                                await load()
                            }
                        }
                        .disabled(work.running)
                    }
                }
            }
            MapPicker(drawing: $drawing, built: current?.areas?.map(\.area) ?? [], shapes: !project && growing.isEmpty)
            if advanced && drawing.shape == nil { coordinates }
            if let check {
                Text("Zona di \(check.km2.formatted(.number.precision(.fractionLength(check.km2 < 10 ? 2 : 0)))) km²: circa \(Int(check.blocks.first ?? 0)) × \(Int(check.blocks.last ?? 0)) blocchi. È una stima.")
                ForEach(check.warnings, id: \.self) { Text($0).foregroundStyle(.yellow) }
            }
            if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
            if let bounds = drawing.bounds {
                Toggle("Mostra il rilievo 3D del terreno", isOn: $relief)
                if relief { ReliefView(area: bounds, multiplier: values["height-multiplier"]?.number ?? 1) }
            }
        }
        .buttonStyle(.glass)
    }

    /// The same area, in numbers.
    private var coordinates: some View {
        HStack {
            ForEach(Array(["Sud", "Ovest", "Nord", "Est"].enumerated()), id: \.offset) { index, label in
                TextField(label, value: Binding<Double>(
                    get: { drawing.area?[index] ?? 0 },
                    set: { value in
                        var area = drawing.area ?? [0, 0, 0, 0]
                        area[index] = value
                        drawing.area = area
                    }
                ), format: .number.precision(.fractionLength(0...6)))
            }
        }
        .textFieldStyle(.roundedBorder)
    }

    @ViewBuilder
    private func settings(_ options: MapOptions) -> some View {
        Toggle("Opzioni avanzate", isOn: $advanced)
        ScrollView(.horizontal, showsIndicators: false) {
            HStack {
                Button("Normale") { values = [:] }
                ForEach(options.profiles, id: \.key) { profile in
                    Button(profile.name) { values = profile.settings }
                        .help(profile.about ?? "")
                        .contextMenu {
                            if let id = profile.id {
                                Button("Elimina", role: .destructive) {
                                    work.act {
                                        try await Daemon.send("map.deleteProfile", ["id": id])
                                        await load()
                                    }
                                }
                                .disabled(work.running)
                            }
                        }
                }
            }
            .buttonStyle(.glass)
        }
        let shown = options.settings.filter {
            (advanced || !$0.advanced) && !((project || !growing.isEmpty) && $0.inProject == "no")
        }
        ForEach(groups(shown), id: \.self) { group in
            DisclosureGroup(group) {
                VStack(alignment: .leading, spacing: 10) {
                    ForEach(shown.filter { $0.group == group }) { setting in
                        SettingRow(
                            setting: setting, value: value(setting),
                            locked: !growing.isEmpty && setting.inProject == "fixed")
                    }
                }
                .padding(.top, 6)
            }
        }
        if values["mapillary-facades"] == .bool(true) && !options.hasMapillaryToken {
            HStack {
                SecureField("Il tuo token di Mapillary", text: $token)
                Button("Salva il token") {
                    work.act {
                        try await Daemon.send("map.setToken", ["key": token])
                        token = ""
                        await load()
                    }
                }
            }
        }
        Button("Salva come profilo") {
            work.act("Profilo salvato.") {
                try await Daemon.send("map.saveProfile", ["name": name, "settings": values.mapValues(\.plain)])
                await load()
            }
        }
        .buttonStyle(.glass)
        .disabled(name.isEmpty || work.running)
        .help("Usa il nome scritto qui sotto")
    }

    private func groups(_ settings: [MapSetting]) -> [String] {
        var names = [String]()
        for setting in settings where !names.contains(setting.group) { names.append(setting.group) }
        return names
    }

    /// Only what differs is kept, so a profile says what it is about.
    private func value(_ setting: MapSetting) -> Binding<JSONValue> {
        Binding(
            get: { values[setting.key] ?? setting.initial },
            set: { values[setting.key] = $0 == setting.initial || $0 == .text("") ? nil : $0 })
    }

    private var make: some View {
        Card(title: growing.isEmpty ? "Crea il mondo" : "Aggiungi la zona") {
            TextField("Come si chiama questo mondo", text: $name).textFieldStyle(.roundedBorder)
            Picker("Che mondo è", selection: Binding(
                get: { growing.isEmpty ? (project ? "new" : "") : growing },
                set: { choice in
                    project = choice == "new"
                    growing = choice == "new" ? "" : choice
                    if !choice.isEmpty, let bounds = drawing.bounds {
                        drawing.shape = nil
                        drawing.area = bounds
                    }
                }
            )) {
                Text("Un mondo solo").tag("")
                Text("Nuovo progetto One World, da ampliare quando vuoi").tag("new")
                ForEach(projects) { Text("Aggiungi a: \($0.name)").tag($0.id) }
            }
            if growing.isEmpty {
                Picker("Mettilo in", selection: $target) {
                    Text("I miei mondi, per ora").tag("")
                    ForEach(model.servers.filter { $0.server != nil }) { server in
                        Text("\(server.name) (\(server.server?.version ?? ""))").tag(server.id)
                    }
                }
            }
            Toggle("Anche una copia .zip nei Download, per telefono e tablet", isOn: $exportZip)
            if heavy { Toggle("Ho capito che è molto grande, crealo lo stesso", isOn: $accepted) }
            HStack {
                Button(growing.isEmpty ? "Crea il mondo" : "Aggiungi la zona") { generate(overwrite: false) }
                    .buttonStyle(.glassProminent)
                    .disabled(check == nil || work.running || (heavy && !accepted))
                Button("Salva la zona") { saveDrawing() }
                    .buttonStyle(.glass)
                    .disabled(name.isEmpty || work.running)
            }
            Text(growing.isEmpty
                ? "Cambiare un'opzione non modifica i mondi già creati. Se scegli un server, alla fine deve essere fermo: il mondo che ha adesso va in «I miei mondi»."
                : "Si lavora su una copia: se la zona nuova cambiasse terreno già esistente, Cairn te lo chiede prima.")
                .font(.caption).foregroundStyle(.secondary)
            WorkView(work: work)
            if !asked.isEmpty && asked == fingerprint && !work.running {
                Button("Sostituisci quel terreno in \(current?.name ?? ""), costruzioni comprese", role: .destructive) {
                    generate(overwrite: true)
                }
                .disabled(heavy && !accepted)
            }
        }
    }

    private func credits(_ options: MapOptions) -> some View {
        Card(title: "Crediti e licenze") {
            Text(options.credits).font(.caption).textSelection(.enabled)
            if let check { Text("Fonti di questa zona: \(check.sources.joined(separator: ", ")).").font(.caption) }
            HStack {
                Link("Arnis \(options.version)", destination: URL(string: "https://github.com/louis-e/arnis")!)
                Link("OpenStreetMap", destination: URL(string: "https://www.openstreetmap.org/copyright")!)
                Link("Condizioni dei dati sugli edifici", destination: URL(string: "https://tiles.arnisproject.com/entries/v1/TERMS.txt")!)
            }
            .font(.caption)
        }
    }

    private func load() async {
        do {
            options = try await Daemon.call("map.options")
            saved = try await Daemon.call("map.drawings")
            let worlds: [World] = try await Daemon.call("world.list")
            projects = worlds.filter { $0.areas != nil && $0.trashedAt == nil }
        } catch {
            work.problem = error.localizedDescription
        }
    }

    private func estimate() async {
        guard ready else {
            check = nil
            problem = ""
            return
        }
        try? await Task.sleep(for: .milliseconds(300))
        guard !Task.isCancelled else { return }
        do {
            let next: MapCheck = try await Daemon.call("map.check", request)
            guard !Task.isCancelled else { return }
            check = next
            problem = ""
        } catch {
            guard !Task.isCancelled else { return }
            check = nil
            problem = error.localizedDescription
        }
    }

    private func generate(overwrite: Bool) {
        var params = request
        params["export"] = exportZip
        params["overwrite"] = overwrite
        if growing.isEmpty && !target.isEmpty { params["instanceId"] = target }
        let sent = fingerprint
        asked = ""
        work.run("map.generate", params) { (done: MapDone) in
            var parts = ["Fatto: il mondo è in «I miei mondi»."]
            if let kept = done.kept { parts.append("La versione di prima è nel cestino: \(kept).") }
            if let path = done.exported { parts.append("Copia .zip: \(path)") }
            work.message = parts.joined(separator: " ")
            if let problem = done.problem { work.problem = "Il mondo è pronto, ma: \(problem)" }
            await load()
        } failed: {
            // The engine asks before touching land that already exists.
            if work.problem.contains("chunk già esistenti") { asked = sent }
        }
    }

    private func saveDrawing() {
        // Another name is another zone: the one opened before stays as it was.
        let same = saved.first(where: { $0.id == opened })?.name == name.trimmingCharacters(in: .whitespaces)
        let params: [String: Any] = ["id": same ? opened : "", "name": name, "request": request]
        work.act("Zona salvata.") {
            let done: Saved = try await Daemon.call("map.save", params)
            await load()
            opened = done.id
        }
    }

    private func restore(_ id: String) {
        guard let item = saved.first(where: { $0.id == id }) else { return }
        name = item.name
        drawing = Drawing(area: item.request.area, shape: item.request.shapes?.first, spawn: item.request.spawn)
        values = item.request.settings
        project = item.request.project
        growing = projects.contains { $0.id == item.request.worldId } ? item.request.worldId ?? "" : ""
    }
}

/// One setting, drawn after the engine's description of it.
private struct SettingRow: View {
    let setting: MapSetting
    @Binding var value: JSONValue
    let locked: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            control.disabled(locked)
            let hint = locked ? "Decisa dalla prima zona del progetto." : setting.hint
            if !hint.isEmpty { Text(hint).font(.caption).foregroundStyle(.secondary) }
        }
    }

    @ViewBuilder
    private var control: some View {
        switch setting.kind.type {
        case "switch", "flag", "without":
            Toggle(setting.label, isOn: Binding(get: { value.bool }, set: { value = .bool($0) }))
        case "choice":
            Picker(setting.label, selection: Binding(get: { value.text }, set: { value = .text($0) })) {
                ForEach(setting.kind.values ?? [], id: \.self) { pair in Text(pair.last ?? "").tag(pair.first ?? "") }
            }
        case "int", "number":
            HStack {
                Text(setting.label)
                Spacer()
                // Limits are the engine's: correcting them here would fight whoever is typing.
                TextField("", value: Binding<Double>(
                    get: { value.number ?? 0 },
                    set: { value = .number(setting.kind.type == "int" ? $0.rounded() : $0) }
                ), format: .number)
                .frame(width: 110)
            }
        case "shares":
            Text(setting.label)
            ForEach(setting.kind.names ?? [], id: \.self) { pair in share(pair) }
        default:
            TextField(setting.label, text: Binding(get: { value.text }, set: { value = .text($0) }))
        }
    }

    private func share(_ pair: [String]) -> some View {
        let key = pair.first ?? ""
        let shares: [String: JSONValue]
        if case .object(let known) = value { shares = known } else { shares = [:] }
        let percent = Binding<Double>(
            get: { shares[key]?.number ?? 100 },
            set: { new in
                var next = shares
                next[key] = new == 100 ? nil : .number(new)
                value = .object(next)
            })
        return HStack {
            Text("\(pair.last ?? ""): \(Int(percent.wrappedValue))%").frame(width: 170, alignment: .leading)
            Slider(value: percent, in: 0...200, step: 10)
        }
        .font(.caption)
    }
}

/// Arnis builds the land while you walk on it, on a Vanilla server of its own.
private struct LiveWorldCard: View {
    let drawing: Drawing
    let values: [String: JSONValue]
    let projects: [World]
    let open: (String) -> Void
    @State private var name = ""
    @State private var project = ""
    @State private var versions: [String] = []
    @State private var version = ""
    @State private var distance = 12
    @State private var port = 25565
    @State private var lan = false
    @State private var eula = false
    @State private var work = Work()

    private var placed: Bool { drawing.bounds != nil || drawing.spawn != nil }

    var body: some View {
        DisclosureGroup("Gioca dal vivo: il mondo nasce mentre cammini") {
            VStack(alignment: .leading, spacing: 10) {
                Text("Arnis avvia un server Vanilla e costruisce il terreno attorno ai giocatori, dal punto scelto sulla mappa e con le opzioni qui sopra, tranne alcune avanzate: se ne hai scelta una, te lo dice. Con questo server il plugin CairnAdmin e gli aiutanti non funzionano.")
                    .font(.caption).foregroundStyle(.secondary)
                TextField("Nome del server", text: $name).textFieldStyle(.roundedBorder)
                Picker("Mondo", selection: $project) {
                    Text("Nuovo, da questo punto").tag("")
                    ForEach(projects.filter { $0.instanceId == nil }) { Text("Continua: \($0.name)").tag($0.id) }
                }
                Picker("Versione di Minecraft", selection: $version) {
                    ForEach(versions, id: \.self) { Text($0).tag($0) }
                }
                Stepper("Distanza visiva: \(distance)", value: $distance, in: 4...32)
                TextField("Porta", value: $port, format: .number.grouping(.never)).frame(width: 160)
                Toggle("Fai entrare anche chi è nella stessa rete Wi-Fi", isOn: $lan)
                HStack {
                    Toggle("Accetto le condizioni di Minecraft (EULA)", isOn: $eula)
                    Link("Leggile", destination: URL(string: "https://aka.ms/MinecraftEULA")!)
                }
                Button("Crea il server dal vivo") { create() }
                    .buttonStyle(.glassProminent)
                    .disabled(work.running || !eula || name.isEmpty || version.isEmpty || (project.isEmpty && !placed))
                WorkView(work: work, cancellable: false)
            }
            .padding(.top, 6)
        }
        .glassCard()
        .task {
            let all: [String] = (try? await Daemon.call("catalog.versions", ["provider": "vanilla"])) ?? []
            versions = all.filter { $0.range(of: #"^\d+(\.\d+)+$"#, options: .regularExpression) != nil }
            if version.isEmpty { version = versions.first ?? "" }
        }
    }

    private func create() {
        var map: [String: Any] = ["settings": values.mapValues(\.plain)]
        if let bounds = drawing.bounds { map["area"] = bounds }
        if let spawn = drawing.spawn { map["spawn"] = spawn }
        var params: [String: Any] = [
            "name": name, "map": map, "version": version, "viewDistance": distance, "port": port, "lan": lan,
            "acceptEula": eula,
        ]
        if !project.isEmpty { params["worldId"] = project }
        work.run("live.create", params) { (built: Built) in
            if let id = built.id { open(id) }
        }
    }
}
