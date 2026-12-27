import MapKit
import SwiftUI

/// Where the world is taken from. Points are latitude and longitude.
struct Drawing: Equatable {
    /// south, west, north, east
    var area: [Double]?
    /// An outline used instead of the rectangle.
    var shape: [[Double]]?
    var spawn: [Double]?

    /// The rectangle around whatever is drawn.
    var bounds: [Double]? {
        guard let shape, shape.count > 2 else { return area }
        let latitudes = shape.map { $0[0] }
        let longitudes = shape.map { $0[1] }
        guard let south = latitudes.min(), let north = latitudes.max(),
              let west = longitudes.min(), let east = longitudes.max() else { return nil }
        return [south, west, north, east]
    }
}

/// A map on which to choose a real place.
struct MapPicker: View {
    @Binding var drawing: Drawing
    /// Areas a project already has.
    var built: [[Double]] = []
    var shapes = true

    private enum Tool: String, CaseIterable {
        case move = "Muovi"
        case rectangle = "Rettangolo"
        case shape = "Forma libera"
        case spawn = "Punto di partenza"
    }

    @State private var tool = Tool.move
    @State private var query = ""
    @State private var problem = ""
    @State private var camera = MapCameraPosition.region(MKCoordinateRegion(
        center: CLLocationCoordinate2D(latitude: 41.9, longitude: 12.5),
        span: MKCoordinateSpan(latitudeDelta: 10, longitudeDelta: 10)))

    private var help: String {
        switch tool {
        case .move: ""
        case .rectangle: "Tieni premuto e trascina."
        case .shape: "Un clic per ogni angolo."
        case .spawn: "Clicca dove vuoi comparire."
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                TextField("Cerca una città, una via o un luogo", text: $query).onSubmit { search() }
                Button("Cerca") { search() }
            }
            HStack {
                Picker("Strumento", selection: $tool) {
                    ForEach(Tool.allCases.filter { shapes || $0 != .shape }, id: \.self) { Text($0.rawValue).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                if tool == .shape, let shape = drawing.shape, !shape.isEmpty {
                    Button("Togli l'ultimo punto") { drawing.shape = Array(shape.dropLast()) }
                }
            }
            map.frame(height: 420).clipShape(RoundedRectangle(cornerRadius: 12))
            if !help.isEmpty { Text(help).font(.caption).foregroundStyle(.secondary) }
            if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
        }
        .onChange(of: tool) {
            if tool == .shape {
                drawing.area = nil
                drawing.shape = drawing.shape ?? []
            }
        }
        // One World projects take rectangles only.
        .onChange(of: shapes) { _, allowed in
            guard !allowed else { return }
            if tool == .shape { tool = .move }
            drawing.shape = nil
        }
        .onAppear {
            if let bounds = drawing.bounds { look(at: bounds) }
        }
    }

    private static func corners(_ a: [Double]) -> [CLLocationCoordinate2D] {
        [
            .init(latitude: a[0], longitude: a[1]), .init(latitude: a[0], longitude: a[3]),
            .init(latitude: a[2], longitude: a[3]), .init(latitude: a[2], longitude: a[1]),
        ]
    }

    private var map: some View {
        MapReader { proxy in
            Map(position: $camera, interactionModes: tool == .rectangle ? [] : .all) {
                ForEach(Array(built.enumerated()), id: \.offset) { _, area in
                    MapPolygon(coordinates: Self.corners(area))
                        .foregroundStyle(.green.opacity(0.1))
                        .stroke(.green, lineWidth: 1)
                }
                if let shape = drawing.shape {
                    let points = shape.map { CLLocationCoordinate2D(latitude: $0[0], longitude: $0[1]) }
                    if points.count > 2 {
                        MapPolygon(coordinates: points)
                            .foregroundStyle(.orange.opacity(0.15))
                            .stroke(.orange, lineWidth: 2)
                    }
                    ForEach(Array(points.enumerated()), id: \.offset) { index, point in
                        Marker("\(index + 1)", coordinate: point).tint(.orange)
                    }
                } else if let area = drawing.area {
                    MapPolygon(coordinates: Self.corners(area))
                        .foregroundStyle(.orange.opacity(0.15))
                        .stroke(.orange, lineWidth: 2)
                }
                if let spawn = drawing.spawn {
                    Marker("Partenza", coordinate: .init(latitude: spawn[0], longitude: spawn[1])).tint(.green)
                }
            }
            // Drag to draw the area; click for the points.
            .highPriorityGesture(
                DragGesture(minimumDistance: 3).onChanged { value in
                    guard let a = proxy.convert(value.startLocation, from: .local),
                          let b = proxy.convert(value.location, from: .local) else { return }
                    drawing.shape = nil
                    drawing.area = [min(a.latitude, b.latitude), min(a.longitude, b.longitude),
                                    max(a.latitude, b.latitude), max(a.longitude, b.longitude)]
                },
                including: tool == .rectangle ? .gesture : .subviews)
            .onTapGesture { location in
                guard let point = proxy.convert(location, from: .local) else { return }
                if tool == .spawn {
                    drawing.spawn = [point.latitude, point.longitude]
                    tool = .move
                } else if tool == .shape {
                    drawing.shape = (drawing.shape ?? []) + [[point.latitude, point.longitude]]
                }
            }
        }
    }

    private func look(at a: [Double]) {
        camera = .region(MKCoordinateRegion(
            center: .init(latitude: (a[0] + a[2]) / 2, longitude: (a[1] + a[3]) / 2),
            span: .init(latitudeDelta: max((a[2] - a[0]) * 1.4, 0.002), longitudeDelta: max((a[3] - a[1]) * 1.4, 0.002))))
    }

    private func search() {
        guard !query.isEmpty else { return }
        problem = ""
        let request = MKLocalSearch.Request()
        request.naturalLanguageQuery = query
        Task {
            do {
                let response = try await MKLocalSearch(request: request).start()
                camera = .region(response.boundingRegion)
            } catch {
                problem = "Nessun posto trovato."
            }
        }
    }
}

struct Heights: Decodable {
    /// North to south, each west to east, in metres.
    let rows: [[Double]]
    let low: Double
    let high: Double
    let credit: String
}

/// The land seen from above at an angle, drawn from back to front. The same
/// drawing as `Relief.tsx` on Windows.
struct ReliefView: View {
    let area: [Double]
    let multiplier: Double
    @State private var heights: Heights?
    @State private var problem = ""
    @State private var turn = 0.6

    var body: some View {
        VStack(alignment: .leading) {
            if let heights {
                Canvas { context, size in draw(heights, &context, size) }
                    .frame(height: 300)
                    .accessibilityLabel("Rilievo 3D della zona")
                HStack {
                    Text("Gira")
                    Slider(value: $turn, in: 0...(2 * .pi))
                }
                Text("Stima del terreno, senza edifici: da \(Int(heights.low)) a \(Int(heights.high)) m. Il mondo vero sarà diverso. \(heights.credit).")
                    .font(.caption).foregroundStyle(.secondary)
            } else {
                Text(problem.isEmpty ? "Preparo il rilievo…" : "Rilievo non disponibile: \(problem)")
                    .foregroundStyle(.secondary)
            }
        }
        .task(id: area) {
            // Asked again only once the drawing rests.
            try? await Task.sleep(for: .milliseconds(700))
            guard !Task.isCancelled else { return }
            do {
                let next: Heights = try await Daemon.call("map.relief", ["area": area])
                // Another area was drawn while this one was being fetched.
                guard !Task.isCancelled else { return }
                heights = next
                problem = ""
            } catch {
                guard !Task.isCancelled else { return }
                heights = nil
                problem = error.localizedDescription
            }
        }
    }

    private func draw(_ heights: Heights, _ context: inout GraphicsContext, _ size: CGSize) {
        let rows = heights.rows
        let count = rows.count
        guard count > 1 else { return }
        let range = max(heights.high - heights.low, 1)
        let metres = (area[2] - area[0]) * 111_320
        let side = Double(count)
        // Small steps with their types: together they are too much for the compiler.
        let width = Double(size.width)
        let height = Double(size.height)
        let across: Double = width / (side * 1.45)
        let down: Double = height * 0.95 / (side * 0.75)
        let scale: Double = min(across, down)
        let natural: Double = range / metres * side * scale * multiplier
        let lift: Double = min(height * 0.45, natural)
        let (c, s) = (cos(turn), sin(turn))

        func place(_ row: Int, _ column: Int) -> (point: CGPoint, depth: Double) {
            let x = Double(column) - side / 2
            let y = Double(row) - side / 2
            let depth: Double = x * s + y * c
            let up: Double = (rows[row][column] - heights.low) / range * lift
            let left: Double = width / 2 + (x * c - y * s) * scale
            let middle: Double = height * 0.5 + lift / 2
            let top: Double = middle + depth * scale * 0.5 - up
            return (CGPoint(x: left, y: top), depth)
        }

        var cells = [(row: Int, column: Int, depth: Double)]()
        for row in 0..<(count - 1) {
            for column in 0..<(count - 1) { cells.append((row, column, place(row, column).depth)) }
        }
        cells.sort { $0.depth < $1.depth }
        for cell in cells {
            var path = Path()
            path.move(to: place(cell.row, cell.column).point)
            path.addLine(to: place(cell.row, cell.column + 1).point)
            path.addLine(to: place(cell.row + 1, cell.column + 1).point)
            path.addLine(to: place(cell.row + 1, cell.column).point)
            path.closeSubpath()
            let here = rows[cell.row][cell.column]
            // Light from the north-west, as on paper maps.
            let slope = (rows[cell.row + 1][cell.column + 1] - here) / range
            let share = (here - heights.low) / range
            let light = max(0.2, min(0.9, 0.45 + share * 0.3 - slope * 1.6))
            let colour = here <= 0
                ? Color(hue: 0.57, saturation: 0.5, brightness: light)
                : Color(hue: (105 - share * 75) / 360, saturation: 0.45 - share * 0.2, brightness: light)
            context.fill(path, with: .color(colour))
        }
    }
}
