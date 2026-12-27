import Foundation

/// Talks to `cairnd`: JSON-RPC inside WebSocket over a Unix socket. One short
/// connection per call, so a slow call never holds up the others.
enum Daemon {
    static let protocolVersion = 1
    static let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "?"

    struct Failure: LocalizedError {
        let message: String
        var errorDescription: String? { message }
    }

    static var dataDirectory: String {
        let environment = ProcessInfo.processInfo.environment
        if let home = environment["CAIRN_HOME"], !home.isEmpty { return home }
        return (environment["HOME"] ?? NSHomeDirectory()) + "/Library/Application Support/Cairn"
    }

    /// Same hash as `AppDirs::fingerprint` in the Rust code.
    static var socketPath: String {
        var hash: UInt64 = 0xcbf2_9ce4_8422_2325
        for byte in dataDirectory.utf8 {
            hash = (hash ^ UInt64(byte)) &* 0x100_0000_01b3
        }
        return "/tmp/cairn-\(getuid())/" + String(format: "%016llx", hash) + "-daemon.sock"
    }

    static func call<T: Decodable>(_ method: String, _ params: [String: Any] = [:]) async throws -> T {
        let data = try await raw(method, params)
        return try JSONDecoder().decode(T.self, from: data)
    }

    /// For calls whose answer nobody reads.
    static func send(_ method: String, _ params: [String: Any] = [:]) async throws {
        _ = try await raw(method, params)
    }

    private static func raw(_ method: String, _ params: [String: Any]) async throws -> Data {
        let body = try JSONSerialization.data(withJSONObject: params)
        return try await withCheckedThrowingContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                continuation.resume(with: Result { try exchange(method, body) })
            }
        }
    }

    private static func exchange(_ method: String, _ params: Data) throws -> Data {
        let socket = try Socket(path: socketPath)
        try socket.upgrade()
        let token = try String(contentsOfFile: dataDirectory + "/run/daemon.token", encoding: .utf8)
        _ = try request(socket, 1, "session.hello",
                        ["protocol": protocolVersion, "token": token, "client": "mac/\(version)"])
        // Some calls download files before answering.
        socket.patience(seconds: 900)
        let object = try JSONSerialization.jsonObject(with: params)
        return try request(socket, 2, method, object)
    }

    private static func request(_ socket: Socket, _ id: Int, _ method: String, _ params: Any) throws -> Data {
        let message: [String: Any] = ["jsonrpc": "2.0", "id": id, "method": method, "params": params]
        try socket.writeText(JSONSerialization.data(withJSONObject: message))
        while true {
            let reply = try JSONSerialization.jsonObject(with: socket.readMessage())
            guard let reply = reply as? [String: Any], (reply["id"] as? Int) == id else { continue }
            if let error = reply["error"] as? [String: Any] {
                throw Failure(message: (error["message"] as? String).map(Messages.explain) ?? "errore sconosciuto")
            }
            let result = reply["result"] ?? NSNull()
            return try JSONSerialization.data(withJSONObject: result, options: [.fragmentsAllowed])
        }
    }

    /// Starts the engine shipped inside the app, unless it is already running.
    static func start() async throws {
        let tool = Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/cairn")
        let process = Process()
        process.executableURL = tool
        process.arguments = ["daemon", "start"]
        var environment = ProcessInfo.processInfo.environment
        // Apps opened from the Finder get a bare PATH.
        environment["PATH"] = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"
        process.environment = environment
        process.standardOutput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
            process.terminationHandler = { done in
                if done.terminationStatus == 0 {
                    continuation.resume()
                } else {
                    continuation.resume(throwing: Failure(message: "il motore non è partito"))
                }
            }
            do { try process.run() } catch { continuation.resume(throwing: error) }
        }
    }
}

/// The little of WebSocket that a local client needs.
private final class Socket {
    private let descriptor: Int32

    init(path: String) throws {
        descriptor = socket(AF_UNIX, SOCK_STREAM, 0)
        guard descriptor >= 0 else { throw Daemon.Failure(message: "socket non disponibile") }
        var one: Int32 = 1
        setsockopt(descriptor, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))
        // Greeting takes an instant: an engine that is stuck shows up soon.
        patience(seconds: 10)

        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        let capacity = MemoryLayout.size(ofValue: address.sun_path)
        let bytes = Array(path.utf8)
        guard bytes.count < capacity else {
            close(descriptor)
            throw Daemon.Failure(message: "percorso del socket troppo lungo")
        }
        withUnsafeMutableBytes(of: &address.sun_path) { target in
            target.copyBytes(from: bytes)
        }
        let size = socklen_t(MemoryLayout<sockaddr_un>.size)
        let connected = withUnsafePointer(to: &address) { pointer in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { connect(descriptor, $0, size) }
        }
        guard connected == 0 else {
            close(descriptor)
            throw Daemon.Failure(message: "il motore non è acceso")
        }
    }

    deinit { close(descriptor) }

    /// How long to wait for an answer.
    func patience(seconds: Int) {
        var timeout = timeval(tv_sec: seconds, tv_usec: 0)
        setsockopt(descriptor, SOL_SOCKET, SO_RCVTIMEO, &timeout, socklen_t(MemoryLayout<timeval>.size))
    }

    func upgrade() throws {
        let key = Data((0..<16).map { _ in UInt8.random(in: 0...255) }).base64EncodedString()
        let request = "GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\n"
            + "Connection: Upgrade\r\nSec-WebSocket-Key: \(key)\r\nSec-WebSocket-Version: 13\r\n\r\n"
        try writeAll(Array(request.utf8))
        var head: [UInt8] = []
        while !head.suffix(4).elementsEqual([13, 10, 13, 10]) {
            head += try read(1)
            if head.count > 4096 { throw Daemon.Failure(message: "risposta non valida dal motore") }
        }
        guard String(decoding: head, as: UTF8.self).contains(" 101 ") else {
            throw Daemon.Failure(message: "il motore ha rifiutato il collegamento")
        }
    }

    func writeText(_ payload: Data) throws {
        var frame: [UInt8] = [0x81]
        let count = payload.count
        if count < 126 {
            frame.append(0x80 | UInt8(count))
        } else if count <= 0xFFFF {
            frame += [UInt8(0x80 | 126), UInt8(count >> 8), UInt8(count & 0xFF)]
        } else {
            frame.append(0x80 | 127)
            for shift in stride(from: 56, through: 0, by: -8) {
                frame.append(UInt8((UInt64(count) >> UInt64(shift)) & 0xFF))
            }
        }
        let mask = (0..<4).map { _ in UInt8.random(in: 0...255) }
        frame += mask
        for (index, byte) in payload.enumerated() {
            frame.append(byte ^ mask[index % 4])
        }
        try writeAll(frame)
    }

    func readMessage() throws -> Data {
        var message = Data()
        while true {
            let head = try read(2)
            let last = head[0] & 0x80 != 0
            let opcode = head[0] & 0x0F
            var count = Int(head[1] & 0x7F)
            if count == 126 {
                count = try read(2).reduce(0) { $0 << 8 | Int($1) }
            } else if count == 127 {
                count = try read(8).reduce(0) { $0 << 8 | Int($1) }
            }
            guard count >= 0, count <= 64 << 20 else {
                throw Daemon.Failure(message: "messaggio troppo grande")
            }
            let payload = try read(count)
            switch opcode {
            case 0, 1:
                message.append(contentsOf: payload)
                if last { return message }
            case 8:
                throw Daemon.Failure(message: "il motore ha chiuso il collegamento")
            default:
                continue
            }
        }
    }

    private func read(_ count: Int) throws -> [UInt8] {
        var buffer = [UInt8](repeating: 0, count: count)
        var filled = 0
        while filled < count {
            let got = buffer.withUnsafeMutableBytes { raw in
                recv(descriptor, raw.baseAddress! + filled, count - filled, 0)
            }
            if got <= 0 { throw Daemon.Failure(message: "il motore non risponde") }
            filled += got
        }
        return buffer
    }

    private func writeAll(_ bytes: [UInt8]) throws {
        var sent = 0
        while sent < bytes.count {
            let wrote = bytes.withUnsafeBytes { raw in
                Darwin.send(descriptor, raw.baseAddress! + sent, bytes.count - sent, 0)
            }
            if wrote <= 0 { throw Daemon.Failure(message: "il motore non risponde") }
            sent += wrote
        }
    }
}
