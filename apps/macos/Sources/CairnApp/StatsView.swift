import Charts
import SwiftUI

struct StatsView: View {
    let server: Server
    @State private var metrics: Metrics?

    var body: some View {
        Panel {
            if let metrics, let last = metrics.samples.last, server.state == "running" {
                Card(title: "Adesso") {
                    HStack(spacing: 24) {
                        if let tick = metrics.tick {
                            // A tick has 50 ms: close to it, players start to notice.
                            number("Fluidità", tick.p95 < 35 ? "Ottima" : tick.p95 < 50 ? "Al limite" : "In affanno")
                        }
                        number("CPU", "\(Int(last.cpuPercent.rounded()))%")
                        number("RAM", String(format: "%.1f GB", last.memoryBytes / 1_073_741_824))
                        if let limit = metrics.memoryLimitMb {
                            number("Heap massimo", String(format: "%.1f GB", Double(limit) / 1024))
                        }
                        if let tick = metrics.tick {
                            number("Tick (mediana)", String(format: "%.1f ms", tick.p50))
                            number("Tick (95%)", String(format: "%.1f ms", tick.p95))
                        }
                        if let distances = metrics.governor {
                            number("Distanze", "\(distances.view)/\(distances.simulation)")
                        }
                    }
                }
                Card(title: "CPU") {
                    chart(metrics.samples) { $0.cpuPercent }
                }
                Card(title: "Memoria (GB)") {
                    chart(metrics.samples) { $0.memoryBytes / 1_073_741_824 }
                }
                Card(title: "Giocatori online") {
                    Text(metrics.players.isEmpty ? "Nessuno" : metrics.players.joined(separator: ", "))
                }
            } else {
                Card(title: "Prestazioni") {
                    Text("I numeri compaiono quando il server è acceso.").foregroundStyle(.secondary)
                }
            }
        }
        .polling("stats \(server.id)", every: 2) {
            metrics = try? await Daemon.call("instance.metrics", ["instanceId": server.id])
        }
    }

    private func number(_ title: String, _ value: String) -> some View {
        VStack(alignment: .leading) {
            Text(title).font(.caption).foregroundStyle(.secondary)
            Text(value).font(.title2.monospacedDigit())
        }
    }

    private func chart(_ samples: [Metrics.Sample], _ value: @escaping (Metrics.Sample) -> Double) -> some View {
        Chart(Array(samples.enumerated()), id: \.offset) { entry in
            AreaMark(x: .value("Tempo", entry.offset), y: .value("Valore", value(entry.element)))
                .foregroundStyle(Theme.ember.opacity(0.35))
            LineMark(x: .value("Tempo", entry.offset), y: .value("Valore", value(entry.element)))
                .foregroundStyle(Theme.ember)
        }
        .chartXAxis(.hidden)
        .frame(height: 110)
    }
}
