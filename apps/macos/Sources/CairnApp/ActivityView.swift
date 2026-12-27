import SwiftUI

private struct ListedJob: Decodable, Identifiable {
    let jobId: Int
    let title: String
    let state: String
    let stage: String
    let done: Double
    let total: Double?
    let startedAt: Double
    let endedAt: Double?
    let canCancel: Bool
    let error: String?
    let result: JSONValue?
    var id: Int { jobId }
}

/// Every job since the engine started.
struct ActivityView: View {
    @State private var jobs: [ListedJob]?
    @State private var problem = ""

    var body: some View {
        Panel {
            if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
            if jobs?.isEmpty == true { Text("Ancora nessun lavoro.").foregroundStyle(.secondary) }
            ForEach(jobs ?? []) { job in row(job) }
        }
        .navigationTitle("Attività")
        .navigationSubtitle("Tutti i lavori da quando il motore è acceso")
        .polling("jobs", every: 1) {
            do {
                jobs = try await Daemon.call("job.list")
                problem = ""
            } catch {
                problem = error.localizedDescription
            }
        }
    }

    private func row(_ job: ListedJob) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(job.title).font(.headline)
                Text(label(job.state)).font(.caption).foregroundStyle(colour(job.state))
                Spacer()
                Text(time(job)).font(.caption).foregroundStyle(.secondary)
            }
            if job.state == "running" {
                let fraction = job.total.flatMap { $0 > 0 ? min(job.done / $0, 1) : nil }
                JobBar(
                    progress: JobProgress(id: job.jobId, stage: Messages.stage(job.stage), fraction: fraction),
                    cancellable: job.canCancel)
            }
            if let error = job.error {
                Text(Messages.explain(error)).font(.caption).foregroundStyle(.red).textSelection(.enabled)
            }
            if let left = leftBehind(job.result) {
                Text(left).font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
            }
        }
        .glassCard()
    }

    private func label(_ state: String) -> String {
        switch state {
        case "running": "In corso"
        case "done": "Riuscito"
        case "failed": "Non riuscito"
        default: "Annullato"
        }
    }

    private func colour(_ state: String) -> Color {
        switch state {
        case "running": .orange
        case "done": .green
        case "failed": .red
        default: .secondary
        }
    }

    private func time(_ job: ListedJob) -> String {
        let now = Date().timeIntervalSince1970
        let elapsed = (job.endedAt ?? now) - job.startedAt
        var text = "\(Date(timeIntervalSince1970: job.startedAt).formatted()) · \(lasting(elapsed))"
        // A guess only once the work has gone some way.
        if job.state == "running", let total = job.total, total > 0, elapsed >= 10, job.done / total >= 0.1 {
            text += ", ancora circa \(lasting(elapsed / job.done * (total - job.done)))"
        }
        return text
    }

    private func leftBehind(_ result: JSONValue?) -> String? {
        guard case .object(let values)? = result else { return nil }
        var all = [String]()
        for key in ["path", "exported", "problem"] {
            if let text = values[key]?.text, !text.isEmpty { all.append(text) }
        }
        if let changed = values["changed"]?.number { all.append("\(Int(changed)) blocchi") }
        if case .list(let damaged)? = values["damaged"], !damaged.isEmpty { all.append("\(damaged.count) file rovinati") }
        return all.isEmpty ? nil : all.joined(separator: " · ")
    }
}
