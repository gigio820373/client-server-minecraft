import SwiftUI

struct BackupsView: View {
    let server: Server
    @State private var data: BackupList?
    @State private var note = ""
    @State private var job: JobProgress?
    @State private var problem = ""
    @State private var restoring: String?
    @State private var deleting: String?
    @State private var everyHours = 0
    @State private var keep = 10

    private var working: Bool { job != nil }

    var body: some View {
        Panel {
            if !problem.isEmpty { Text(problem).foregroundStyle(.red).textSelection(.enabled) }
            if let job {
                Card(title: "Sto lavorando") { JobBar(progress: job, cancellable: false) }
            }
            Card(title: "Nuovo backup") {
                HStack {
                    TextField("Nota (facoltativa)", text: $note)
                    Button("Salva adesso") {
                        start("backup.create", ["note": note])
                        note = ""
                    }
                }
                HStack {
                    Stepper(everyHours == 0 ? "Automatico: spento" : "Automatico: ogni \(everyHours) ore",
                            value: $everyHours, in: 0...168)
                    Stepper("Tieni \(keep)", value: $keep, in: 1...500)
                    Button("Applica") { apply("backup.setPolicy", ["everyHours": everyHours, "keep": keep]) }
                }
            }
            ForEach(data?.backups ?? []) { backup in
                HStack {
                    VStack(alignment: .leading) {
                        Text(Date(timeIntervalSince1970: backup.createdAt).formatted())
                        Text("\(label(backup.kind)) · \(Int64(backup.bytes).formatted(.byteCount(style: .file))) \(backup.note)")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("Ripristina") { restoring = backup.id }
                        .disabled(server.isActive)
                    Button("Elimina", systemImage: "trash") { deleting = backup.id }
                        .labelStyle(.iconOnly)
                }
                .glassCard()
            }
        }
        .buttonStyle(.glass)
        .disabled(working)
        .confirmationDialog("Ripristinare questo backup?", isPresented: Binding(
            get: { restoring != nil }, set: { if !$0 { restoring = nil } }
        ), presenting: restoring) { id in
            Button("Ripristina", role: .destructive) { start("backup.restore", ["backupId": id]) }
        } message: { _ in
            Text("Il mondo torna com'era. Prima viene salvata una copia dello stato attuale.")
        }
        .confirmationDialog("Eliminare questo backup?", isPresented: Binding(
            get: { deleting != nil }, set: { if !$0 { deleting = nil } }
        ), presenting: deleting) { id in
            Button("Elimina", role: .destructive) { apply("backup.delete", ["backupId": id]) }
        }
        .task { await load() }
    }

    private func label(_ kind: String) -> String {
        switch kind {
        case "auto": "Automatico"
        case "before_restore": "Prima di un ripristino"
        case "before_change": "Prima di una modifica"
        default: "Manuale"
        }
    }

    private func load() async {
        do {
            let next: BackupList = try await Daemon.call("backup.list", ["instanceId": server.id])
            data = next
            everyHours = next.policy.everyHours
            keep = next.policy.keep
        } catch {
            problem = error.localizedDescription
        }
    }

    private func apply(_ method: String, _ extra: [String: Any]) {
        var params = extra
        params["instanceId"] = server.id
        Task {
            do {
                try await Daemon.send(method, params)
                problem = ""
            } catch {
                problem = error.localizedDescription
            }
            await load()
        }
    }

    private func start(_ method: String, _ extra: [String: Any]) {
        var params = extra
        params["instanceId"] = server.id
        problem = ""
        Task {
            do {
                let _: Built = try await Daemon.job(method, params) { job = $0 }
            } catch {
                problem = error.localizedDescription
            }
            job = nil
            await load()
        }
    }
}
