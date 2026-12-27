import SwiftUI

/// Any JSON value, for what only the engine knows the shape of.
enum JSONValue: Decodable, Equatable {
    case null
    case bool(Bool)
    case number(Double)
    case text(String)
    case list([JSONValue])
    case object([String: JSONValue])

    init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        if container.decodeNil() {
            self = .null
        } else if let value = try? container.decode(Bool.self) {
            self = .bool(value)
        } else if let value = try? container.decode(Double.self) {
            self = .number(value)
        } else if let value = try? container.decode(String.self) {
            self = .text(value)
        } else if let value = try? container.decode([JSONValue].self) {
            self = .list(value)
        } else {
            self = .object(try container.decode([String: JSONValue].self))
        }
    }

    /// As `JSONSerialization` wants it.
    var plain: Any {
        switch self {
        case .null: return NSNull()
        case .bool(let value): return value
        case .number(let value):
            // Whole numbers stay whole: the engine tells 5 from 5.0.
            if value.rounded() == value, abs(value) < 9e15 { return Int(value) }
            return value
        case .text(let value): return value
        case .list(let values): return values.map(\.plain)
        case .object(let values): return values.mapValues(\.plain)
        }
    }

    var bool: Bool { self == .bool(true) }

    var number: Double? {
        if case .number(let value) = self { return value }
        return nil
    }

    var text: String {
        switch self {
        case .text(let value): return value
        case .number(let value): return Int(exactly: value).map { String($0) } ?? String(value)
        default: return ""
        }
    }
}

/// What a screen is doing for the user, and how it went.
@MainActor
@Observable
final class Work {
    var job: JobProgress?
    var busy = false
    var message = ""
    var problem = ""

    var running: Bool { job != nil || busy }

    /// A job, followed to its end. `failed` also runs after it was cancelled: part of it may be done.
    func run<Output: Decodable>(
        _ method: String, _ params: [String: Any],
        done: @escaping @MainActor (Output) async -> Void,
        failed: @escaping @MainActor () async -> Void = {}
    ) {
        guard !running else { return }
        message = ""
        problem = ""
        busy = true
        Task {
            do {
                let result: Output = try await Daemon.job(method, params) { self.job = $0 }
                await done(result)
            } catch {
                problem = error.localizedDescription
                await failed()
            }
            job = nil
            busy = false
        }
    }

    /// Something quick. The work may set a `message` of its own.
    func act(_ text: String = "", _ work: @escaping @MainActor () async throws -> Void) {
        guard !running else { return }
        message = ""
        problem = ""
        busy = true
        Task {
            do {
                try await work()
                if message.isEmpty { message = text }
            } catch {
                problem = error.localizedDescription
            }
            busy = false
        }
    }
}

struct WorkView: View {
    let work: Work
    var cancellable = true

    var body: some View {
        if let job = work.job { JobBar(progress: job, cancellable: cancellable) }
        if !work.message.isEmpty { Text(work.message).foregroundStyle(.green).textSelection(.enabled) }
        if !work.problem.isEmpty { Text(work.problem).foregroundStyle(.red).textSelection(.enabled) }
    }
}

/// A picture the engine sent as a data address.
struct DataImage: View {
    let address: String

    var body: some View {
        if let comma = address.firstIndex(of: ","),
           let data = Data(base64Encoded: String(address[address.index(after: comma)...])),
           let image = NSImage(data: data) {
            Image(nsImage: image).resizable().interpolation(.none).scaledToFit()
        }
    }
}

/// How long something lasted.
func lasting(_ seconds: Double) -> String {
    let whole = max(Int(seconds), 0)
    if whole >= 3600 { return "\(whole / 3600) h \(whole / 60 % 60) min" }
    if whole >= 60 { return "\(whole / 60) min \(whole % 60) s" }
    return "\(whole) s"
}
