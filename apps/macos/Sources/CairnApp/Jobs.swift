import SwiftUI

/// What a running daemon job says about itself.
struct JobProgress: Equatable {
    let id: Int
    let stage: String
    let fraction: Double?
}

private struct DaemonJob<Output: Decodable>: Decodable {
    let state: String
    let stage: String
    let done: Double
    let total: Double?
    let result: Output?
    let error: String?
}

private struct JobStarted: Decodable { let jobId: Int }

/// For jobs that may end well with nothing to say, such as a restore.
protocol MaybeEmpty { init() }

/// For jobs whose result only matters for the id of what was built.
struct Built: Decodable, MaybeEmpty {
    let id: String?
    init() { id = nil }
}

extension Daemon {
    /// Starts a job and follows it until it ends.
    @MainActor
    static func job<Output: Decodable>(
        _ method: String, _ params: [String: Any],
        progress: @escaping @MainActor (JobProgress) -> Void
    ) async throws -> Output {
        let started: JobStarted = try await call(method, params)
        var missed = 0
        while true {
            let job: DaemonJob<Output>
            do {
                job = try await call("job.get", ["jobId": started.jobId])
                missed = 0
            } catch {
                // The job goes on in the engine: one lost answer is not its end.
                missed += 1
                if missed >= 10 || Task.isCancelled { throw error }
                try await Task.sleep(for: .milliseconds(400))
                continue
            }
            switch job.state {
            case "running":
                let fraction = job.total.flatMap { $0 > 0 ? min(job.done / $0, 1) : nil }
                progress(JobProgress(id: started.jobId, stage: Messages.stage(job.stage), fraction: fraction))
            case "done":
                if let result = job.result { return result }
                if let empty = (Output.self as? any MaybeEmpty.Type)?.init() as? Output { return empty }
                throw Failure(message: "il lavoro è finito senza risultato")
            default:
                throw Failure(message: job.error.map(Messages.explain) ?? "operazione annullata")
            }
            try await Task.sleep(for: .milliseconds(400))
        }
    }
}

struct JobBar: View {
    let progress: JobProgress
    var cancellable = true

    var body: some View {
        HStack {
            VStack(alignment: .leading) {
                Text(progress.stage).font(.caption)
                if let fraction = progress.fraction {
                    ProgressView(value: fraction)
                } else {
                    ProgressView().controlSize(.small)
                }
            }
            if cancellable {
                Button("Annulla") {
                    Task { try? await Daemon.send("job.cancel", ["jobId": progress.id]) }
                }
                .buttonStyle(.glass)
            }
        }
    }
}
