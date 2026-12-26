import SwiftUI

struct TunerView: View {
    let server: Server
    @State private var data: Tuner?
    @State private var problem = ""

    var body: some View {
        Panel {
            if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
            if let data {
                Card(title: "Questo Mac") {
                    Text(hardware(data.hardware))
                    ForEach(data.reasons, id: \.self) { Text($0).font(.caption).foregroundStyle(.secondary) }
                }
                Card(title: "Regolazione") {
                    Toggle("Regola automaticamente a ogni avvio", isOn: Binding(
                        get: { data.mode == "auto" },
                        set: { set(["mode": $0 ? "auto" : "manual"]) }
                    ))
                    if data.governorAvailable {
                        Toggle("Correggi le distanze anche a server acceso", isOn: Binding(
                            get: { data.governor },
                            set: { set(["governor": $0]) }
                        ))
                        .disabled(data.mode != "auto")
                    }
                    Picker("Profilo", selection: Binding(get: { data.preset }, set: { set(["preset": $0]) })) {
                        Text("Silenzioso").tag("eco")
                        Text("Bilanciato (giochi sullo stesso Mac)").tag("balanced")
                        Text("Massime prestazioni (Mac dedicato)").tag("max")
                    }
                }
                Card(title: "Valori (dal prossimo avvio)") {
                    ForEach(data.values, id: \.key) { value in
                        TunerRow(value: value) { setting in set(["key": value.key, "setting": setting]) }
                    }
                }
            } else {
                ProgressView()
            }
        }
        .buttonStyle(.glass)
        .task { await load() }
    }

    private func hardware(_ hardware: Tuner.Hardware) -> String {
        let slow = hardware.efficiencyCores > 0 ? " e \(hardware.efficiencyCores) a basso consumo" : ""
        return "\(hardware.performanceCores) core veloci\(slow) · \(hardware.totalMemoryMb / 1024) GB di RAM"
    }

    private func set(_ change: [String: Any]) {
        var params = change
        params["instanceId"] = server.id
        Task {
            do {
                try await Daemon.send("tuner.set", params)
                problem = ""
            } catch {
                problem = error.localizedDescription
            }
            await load()
        }
    }

    private func load() async {
        do {
            data = try await Daemon.call("tuner.get", ["instanceId": server.id])
        } catch {
            problem = error.localizedDescription
        }
    }
}

private struct TunerRow: View {
    let value: Tuner.Value
    let save: ([String: Any]) -> Void
    @State private var fixed = ""

    private var name: String {
        switch value.key {
        case "memory": "Memoria (MB)"
        case "view-distance": "Distanza visiva"
        case "simulation-distance": "Distanza di simulazione"
        default: value.key
        }
    }

    private var summary: String {
        let now = value.current.map(String.init) ?? "non scritto"
        let mode = switch value.setting.type {
        case "pinned": "bloccato a \(value.setting.value ?? 0)"
        case "range": "tra \(value.setting.min ?? 0) e \(value.setting.max ?? 0)"
        default: "automatico"
        }
        return "ora \(now) · al prossimo avvio \(value.planned) · \(mode)"
    }

    var body: some View {
        HStack {
            VStack(alignment: .leading) {
                Text(name)
                Text(summary).font(.caption).foregroundStyle(.secondary)
            }
            Spacer()
            TextField("valore", text: $fixed).frame(width: 80)
            Button("Blocca") {
                if let number = Int(fixed) { save(["type": "pinned", "value": number]) }
            }
            .disabled(Int(fixed) == nil)
            Button("Automatico") { save(["type": "auto"]) }
                .disabled(value.setting.type == "auto")
        }
    }
}
