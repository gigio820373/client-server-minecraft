import SwiftUI

private let modes: [(tag: String, name: String, help: String)] = [
    ("smart", "Automatica", "Bilanciata, e consuma meno a batteria o quando la memoria è sotto pressione."),
    ("balanced", "Bilanciata", "Per giocare sullo stesso Mac."),
    ("max", "Prestazioni", "Per un Mac dedicato al server."),
    ("eco", "Risparmio energetico", "Meno memoria e distanze corte: più silenzioso."),
    ("custom", "Personalizzata", "Decidi tu ogni valore."),
]

private func valueName(_ key: String) -> String {
    switch key {
    case "memory": "Memoria (MB)"
    case "view-distance": "Distanza visiva"
    case "simulation-distance": "Distanza di simulazione"
    default: key
    }
}

private func why(_ key: String) -> String {
    switch key {
    case "memory": "In base alla RAM del Mac, a quella libera adesso e al numero di mod. La memoria è condivisa con la grafica."
    case "view-distance": "In base ai core veloci. Cambia solo quanto lontano si vede."
    default: "Attenzione: cambia il gioco. Farm e redstone lontane dai giocatori si fermano prima."
    }
}

private func gigabytes(_ mb: Int?) -> String {
    mb.map { String(format: "%.1f GB", Double($0) / 1024) } ?? "non rilevata"
}

private func number(_ value: Double?, _ unit: String = "") -> String {
    value.map { String(format: "%.1f", $0) + unit } ?? "non rilevato"
}

struct TunerView: View {
    let server: Server
    @State private var data: Tuner?
    @State private var live: Metrics?
    @State private var problem = ""
    @State private var notice = ""
    @State private var custom = false
    @State private var proposal = false
    @State private var scenario = "Server vuoto"
    @State private var seconds = 60
    @State private var slow = ""
    @State private var calm = ""

    private var running: Bool { server.isActive }

    var body: some View {
        Panel {
            if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
            if !notice.isEmpty { Text(notice).foregroundStyle(.green) }
            if let data {
                device(data)
                settings(data)
                actions(data)
                benchmark(data)
            } else {
                ProgressView()
            }
        }
        .buttonStyle(.glass)
        .polling(server.id, every: 3) {
            live = try? await Daemon.call("instance.metrics", ["instanceId": server.id])
            if data == nil || data?.measuring != nil { await load() }
        }
    }

    private func device(_ data: Tuner) -> some View {
        let mac = data.machine
        let hardware = data.hardware
        let split = hardware.efficiencyCores > 0
            ? " (\(hardware.performanceCores) veloci, \(hardware.efficiencyCores) a basso consumo)" : ""
        return Card(title: "Questo Mac") {
            Text("\(mac.system ?? "Sistema non rilevato") · \(mac.physicalCores.map(String.init) ?? "?") core fisici, \(mac.threads) thread\(split)")
            Text("RAM \(gigabytes(hardware.totalMemoryMb)) condivisa, libera adesso \(gigabytes(mac.availableMemoryMb)) · pressione \(pressure(mac.memoryPressure))")
            Text("Disco \(mac.disk ?? "di tipo non rilevato"), liberi \(gigabytes(mac.freeDiskMb)) · Java \(data.java ?? "non rilevata")")
                .foregroundStyle(.secondary)
            Text("CPU in uso \(number(mac.cpuPercent, "%")) · \(power(mac.onBattery)) · temperatura: \(thermal)")
                .foregroundStyle(.secondary)
            if running {
                if let tick = live?.tick {
                    Text(String(format: "Adesso: tick P50 %.1f ms, P95 %.1f ms (sotto 50 ms tiene i 20 TPS)", tick.p50, tick.p95))
                } else {
                    Text("Server acceso: i tick si leggono in automatico o durante un benchmark (Minecraft 1.20.3 o più).")
                }
                if let distances = live?.governor { Text("Distanze ora \(distances.view)/\(distances.simulation)") }
            } else {
                Text("Server spento.")
            }
            Button("Analizza dispositivo") { Task { await load() } }
        }
    }

    private func pressure(_ level: String?) -> String {
        switch level {
        case "normal": "normale"
        case "warning": "alta"
        case "critical": "critica"
        default: "non rilevata"
        }
    }

    private func power(_ battery: Bool?) -> String {
        battery.map { $0 ? "a batteria" : "a corrente" } ?? "alimentazione non rilevata"
    }

    /// macOS does not give degrees, only how hard it is holding back.
    private var thermal: String {
        switch ProcessInfo.processInfo.thermalState {
        case .nominal: "normale"
        case .fair: "tiepido"
        case .serious: "caldo, macOS rallenta"
        case .critical: "molto caldo"
        @unknown default: "non rilevata"
        }
    }

    private func settings(_ data: Tuner) -> some View {
        let selected = custom ? "custom" : data.preset
        let locked = data.values.filter { $0.setting.type != "auto" }.count
        return Card(title: "Regolazione") {
            Picker("Modalità", selection: Binding(get: { selected }, set: { next in
                custom = next == "custom"
                if next != "custom" { set(["preset": next]) }
            })) {
                ForEach(modes, id: \.tag) { Text($0.name).tag($0.tag) }
            }
            Text(modes.first { $0.tag == selected }?.help ?? "").font(.caption).foregroundStyle(.secondary)
            if custom {
                ForEach(data.values, id: \.key) { value in
                    TunerRow(value: value) { setting in set(["key": value.key, "setting": setting]) }
                }
            } else if locked > 0 {
                Text("Valori bloccati a mano: \(locked). La modalità non li tocca (scegli Personalizzata per vederli).")
                    .font(.caption).foregroundStyle(.orange)
            }
            Toggle("Preserva vanilla", isOn: Binding(get: { !data.allowGameplay }, set: { set(["allowGameplay": !$0]) }))
            Text("Non tocca la distanza di simulazione, così farm e redstone restano come sono.")
                .font(.caption).foregroundStyle(.secondary)
            Toggle("Applica da solo a ogni avvio", isOn: Binding(get: { data.mode == "auto" }, set: { set(["mode": $0 ? "auto" : "manual"]) }))
            Toggle("Controllo mentre il server è acceso", isOn: Binding(get: { data.governor }, set: { set(["governor": $0]) }))
                .disabled(data.mode != "auto")
            Text(data.governorAvailable
                ? "Abbassa le distanze se i tick rallentano e le rialza quando torna tranquillo (plugin CairnBridge)."
                : "Su questo server non cambia le distanze (serve Paper o Purpur 1.20.3+): rinvia solo i backup se è in affanno.")
                .font(.caption).foregroundStyle(.secondary)
            if data.governor {
                HStack {
                    Text("Interviene sopra")
                    TextField("ms", text: $slow).labelsHidden().frame(width: 50)
                    Text("ms, recupera sotto")
                    TextField("ms", text: $calm).labelsHidden().frame(width: 50)
                    Text("ms")
                    Button("Salva soglie") {
                        if let high = Int(slow), let low = Int(calm) { set(["slowMs": high, "calmMs": low]) }
                    }
                }
            }
        }
    }

    private func actions(_ data: Tuner) -> some View {
        let changes = data.values.filter { $0.current != $0.planned }
        return Card(title: "Modifiche") {
            HStack {
                Button("Ottimizza") { Task { await load(); proposal = true } }
                    .buttonStyle(.glassProminent)
                Button("Ripristina configurazione precedente") {
                    send("tuner.restore", [:], done: "Ho rimesso la configurazione di prima e spento l'applicazione automatica.")
                }
                .disabled(running || !data.canRestore)
            }
            if proposal {
                if changes.isEmpty { Text("Il server è già come lo consiglierei.") }
                ForEach(changes, id: \.key) { value in
                    VStack(alignment: .leading) {
                        Text("\(valueName(value.key)): \(value.current.map(String.init) ?? "non scritto") → \(value.planned)")
                        Text(why(value.key)).font(.caption)
                            .foregroundStyle(value.key == "simulation-distance" ? Color.orange : Color.secondary)
                    }
                }
                ForEach(data.reasons, id: \.self) { Text($0).font(.caption).foregroundStyle(.secondary) }
                Text("Valgono al prossimo avvio. Salvo prima una copia, e le opzioni di memoria di Java vengono impostate insieme.")
                    .font(.caption).foregroundStyle(.secondary)
                Button("Applica modifiche") {
                    proposal = false
                    send("tuner.apply", [:], done: "Fatto. Le modifiche partono al prossimo avvio.")
                }
                .disabled(running)
                if running { Text("Prima spegni il server.").font(.caption).foregroundStyle(.orange) }
            }
        }
    }

    private func benchmark(_ data: Tuner) -> some View {
        Card(title: "Benchmark") {
            Text("Misura il server com'è adesso, senza creare carico: entra e fai quello che vuoi provare. Ripeti dopo le modifiche per confrontare.")
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                Picker("Prova", selection: $scenario) {
                    ForEach(data.scenarios, id: \.self) { Text($0).tag($0) }
                }
                Picker("Durata", selection: $seconds) {
                    Text("1 minuto").tag(60)
                    Text("5 minuti").tag(300)
                }
                Button(data.measuring.map { "Misuro… \($0) s" } ?? "Esegui benchmark") {
                    send("tuner.bench", ["scenario": scenario, "seconds": seconds])
                }
                .disabled(!running || data.measuring != nil)
            }
            if !running { Text("Avvia il server per misurare.").font(.caption).foregroundStyle(.secondary) }
            ForEach(Array(data.measures.prefix(4).enumerated()), id: \.offset) { _, measure in
                result(measure)
            }
        }
    }

    private func result(_ m: Tuner.Measure) -> some View {
        let pauses = m.gcPauses.map(String.init) ?? "non rilevate"
        return VStack(alignment: .leading) {
            Text("\(m.scenario) · \(Date(timeIntervalSince1970: m.at).formatted()) · \(m.seconds) s · giocatori \(m.players)")
            if m.samples == 0 {
                Text("Il server non ha risposto: nessun dato sui tick.").foregroundStyle(.secondary)
            } else {
                Text("TPS \(number(m.tps)) · tick medio \(number(m.tickAverage, " ms")) · P95 \(number(m.tickP95, " ms")) · peggiore \(number(m.tickWorst, " ms"))")
            }
            Text("CPU \(number(m.cpuPercent, "%")) · RAM massima \(gigabytes(m.memoryPeakMb)) · pause di Java \(pauses) (\(number(m.gcTotalMs, " ms")))")
                .foregroundStyle(.secondary)
        }
        .font(.callout)
    }

    private func set(_ change: [String: Any]) {
        send("tuner.set", change)
    }

    private func send(_ method: String, _ change: [String: Any], done: String = "") {
        var params = change
        params["instanceId"] = server.id
        notice = ""
        Task {
            do {
                try await Daemon.send(method, params)
                problem = ""
                notice = done
            } catch {
                problem = error.localizedDescription
            }
            await load()
        }
    }

    private func load() async {
        do {
            let fresh: Tuner = try await Daemon.call("tuner.get", ["instanceId": server.id])
            // Do not overwrite a threshold that is being typed.
            if data?.slowMs != fresh.slowMs || slow.isEmpty { slow = String(fresh.slowMs) }
            if data?.calmMs != fresh.calmMs || calm.isEmpty { calm = String(fresh.calmMs) }
            data = fresh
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

    private var name: String { valueName(value.key) }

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
