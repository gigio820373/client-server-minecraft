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
    @State private var mode = "auto"
    @State private var first = ""
    @State private var last = ""

    private var name: String {
        switch value.key {
        case "memory": "Memoria (MB)"
        case "view-distance": "Distanza visiva"
        case "simulation-distance": "Distanza di simulazione"
        default: value.key
        }
    }

    var body: some View {
        HStack {
            VStack(alignment: .leading) {
                Text(name)
                Text("ora \(value.current.map(String.init) ?? "non scritto") · al prossimo avvio \(value.planned)")
                    .font(.caption).foregroundStyle(.secondary)
            }
            Spacer()
            Picker("Modo", selection: Binding(get: { mode }, set: { choose($0) })) {
                Text("Automatico").tag("auto")
                Text("Bloccato").tag("pinned")
                Text("Intervallo").tag("range")
            }
            .labelsHidden()
            .fixedSize()
            if mode != "auto" {
                TextField("valore", text: $first).labelsHidden().frame(width: 70)
                if mode == "range" { TextField("massimo", text: $last).labelsHidden().frame(width: 70) }
                Button("Salva", action: submit)
                    .disabled(Int(first) == nil || (mode == "range" && Int(last) == nil))
            }
        }
        .onAppear(perform: reset)
        .onChange(of: value.setting) { reset() }
    }

    private func reset() {
        mode = value.setting.type
        first = String((mode == "pinned" ? value.setting.value : value.setting.min) ?? value.planned)
        last = String(value.setting.max ?? value.planned)
    }

    private func choose(_ next: String) {
        mode = next
        if next == "auto" { save(["type": "auto"]) }
    }

    private func submit() {
        guard let low = Int(first) else { return }
        if mode == "pinned" {
            save(["type": "pinned", "value": low])
        } else if let high = Int(last) {
            save(["type": "range", "min": low, "max": high])
        }
    }
}
