import MapKit
import SwiftUI

private struct MapDone: Decodable { let exported: String? }

private struct MapChoice: Codable {
    var area: [Double]?
    var spawn: [Double]?
}

/// "Create from the map": draw a real place and Arnis turns it into this server's world.
struct MapWorldView: View {
    let server: Server

    private enum Tool: String, CaseIterable {
        case move = "Muovi"
        case area = "Disegna la zona"
        case spawn = "Punto di partenza"
    }

    /// Arnis's own limit, in km².
    private static let maxKm2 = 25000.0

    @State private var tool = Tool.move
    /// south, west, north, east
    @State private var area: [Double]?
    @State private var spawn: [Double]?
    @State private var camera = MapCameraPosition.region(MKCoordinateRegion(
        center: CLLocationCoordinate2D(latitude: 41.9, longitude: 12.5),
        span: MKCoordinateSpan(latitudeDelta: 10, longitudeDelta: 10)))
    @State private var query = ""
    @State private var exportZip = false
    @State private var accepted = false
    @State private var job: JobProgress?
    @State private var message = ""
    @State private var problem = ""

    private var size: Double {
        guard let a = area else { return 0 }
        return (a[2] - a[0]) * 111.32 * (a[3] - a[1]) * 111.32 * cos((a[0] + a[2]) / 2 * .pi / 180)
    }

    private var spawnOk: Bool {
        guard let a = area, let s = spawn else { return true }
        return s[0] >= a[0] && s[0] <= a[2] && s[1] >= a[1] && s[1] <= a[3]
    }

    private var warning: String {
        if size > Self.maxKm2 { return "Troppo grande: il limite di Arnis è 25000 km²." }
        if size > 500 { return "Enorme: può richiedere ore, molti GB di memoria e disco, e potrebbe non riuscire." }
        if size > 200 { return "Molto grande: parecchio tempo e più di 6 GB di memoria." }
        if size > 100 { return "Zona estesa: ci vorrà un po'." }
        return ""
    }

    private var blocked: Bool {
        job != nil || area == nil || !spawnOk || size > Self.maxKm2 || (size > 200 && !accepted)
    }

    var body: some View {
        Panel {
            Card(title: "Scegli il posto") {
                HStack {
                    TextField("Cerca una città o una via", text: $query).onSubmit { Task { await search() } }
                    Button("Cerca") { Task { await search() } }
                }
                Picker("Strumento", selection: $tool) {
                    ForEach(Tool.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                }
                .pickerStyle(.segmented)
                map.frame(height: 420).clipShape(RoundedRectangle(cornerRadius: 12))
                if area != nil {
                    Text("Zona: \(size, specifier: size < 10 ? "%.2f" : "%.0f") km². Partenza: \(spawn != nil && spawnOk ? "segnaposto verde" : "al centro della zona").")
                    if !warning.isEmpty { Text(warning).foregroundStyle(.orange) }
                }
                if !spawnOk { Text("Il punto di partenza è fuori dalla zona: rimettilo dentro.").foregroundStyle(.red) }
                if size > 200 && size <= Self.maxKm2 { Toggle("Ho capito, creala lo stesso", isOn: $accepted) }
                Toggle("Copia .zip nei Download, per telefono e tablet", isOn: $exportZip)
                Button("Crea la mappa") { Task { await build() } }
                    .buttonStyle(.glassProminent)
                    .disabled(blocked)
                Text("A server fermo. Puoi rifarla quando vuoi: il mondo attuale viene messo da parte, non cancellato.")
                    .foregroundStyle(.secondary)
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
        .onAppear(perform: load)
        .onChange(of: area) { accepted = false; save() }
        .onChange(of: spawn) { save() }
    }

    private var map: some View {
        MapReader { proxy in
            Map(position: $camera, interactionModes: tool == .area ? [] : .all) {
                if let a = area {
                    MapPolygon(coordinates: [
                        .init(latitude: a[0], longitude: a[1]), .init(latitude: a[0], longitude: a[3]),
                        .init(latitude: a[2], longitude: a[3]), .init(latitude: a[2], longitude: a[1]),
                    ])
                    .foregroundStyle(.orange.opacity(0.15))
                    .stroke(.orange, lineWidth: 2)
                }
                if let s = spawn {
                    Marker("Partenza", coordinate: .init(latitude: s[0], longitude: s[1])).tint(.green)
                }
            }
            // Drag to draw the area; click to put the starting point.
            .highPriorityGesture(
                DragGesture(minimumDistance: 3).onChanged { value in
                    guard let a = proxy.convert(value.startLocation, from: .local),
                          let b = proxy.convert(value.location, from: .local) else { return }
                    area = [min(a.latitude, b.latitude), min(a.longitude, b.longitude),
                            max(a.latitude, b.latitude), max(a.longitude, b.longitude)]
                },
                including: tool == .area ? .gesture : .subviews)
            .onTapGesture { location in
                guard tool == .spawn, let point = proxy.convert(location, from: .local) else { return }
                spawn = [point.latitude, point.longitude]
                tool = .move
            }
        }
    }

    private func search() async {
        guard !query.isEmpty else { return }
        problem = ""
        let request = MKLocalSearch.Request()
        request.naturalLanguageQuery = query
        do {
            let response = try await MKLocalSearch(request: request).start()
            camera = .region(response.boundingRegion)
        } catch {
            problem = "Nessun posto trovato."
        }
    }

    private func load() {
        guard let data = UserDefaults.standard.data(forKey: "map:\(server.id)"),
              let choice = try? JSONDecoder().decode(MapChoice.self, from: data) else { return }
        area = choice.area
        spawn = choice.spawn
        if let a = choice.area {
            camera = .region(MKCoordinateRegion(
                center: .init(latitude: (a[0] + a[2]) / 2, longitude: (a[1] + a[3]) / 2),
                span: .init(latitudeDelta: (a[2] - a[0]) * 1.4, longitudeDelta: (a[3] - a[1]) * 1.4)))
        }
    }

    private func save() {
        let data = try? JSONEncoder().encode(MapChoice(area: area, spawn: spawn))
        UserDefaults.standard.set(data, forKey: "map:\(server.id)")
    }

    private func build() async {
        guard let area else { return }
        message = ""
        problem = ""
        var params: [String: Any] = ["instanceId": server.id, "area": area, "export": exportZip]
        if let spawn { params["spawn"] = spawn }
        defer { job = nil }
        do {
            let done: MapDone = try await Daemon.job("world.fromMap", params) { job = $0 }
            message = "Fatto: avvia il server, comparirai nel punto di partenza."
            if let path = done.exported { message += " Copia per telefono e tablet: \(path)" }
        } catch {
            problem = error.localizedDescription
        }
    }
}
