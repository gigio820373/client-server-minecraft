import CryptoKit
import Foundation

/// Remote control on the same network. Every message is sealed with AES-256-GCM under a
/// key made from the code shown by the device that hosts the server.
enum Sealed {
    static let port = 25580

    static func key(_ code: String) -> SymmetricKey {
        let plain = code.filter { $0.isLetter || $0.isNumber }.uppercased()
        return SymmetricKey(data: SHA256.hash(data: Data("cairn-link-1:\(plain)".utf8)))
    }

    static func seal(_ code: String, _ aad: String, _ plain: Data) throws -> Data {
        try AES.GCM.seal(plain, using: key(code), authenticating: Data(aad.utf8)).combined!
    }

    static func open(_ code: String, _ aad: String, _ sealed: Data) -> Data? {
        guard let box = try? AES.GCM.SealedBox(combined: sealed) else { return nil }
        return try? AES.GCM.open(box, using: key(code), authenticating: Data(aad.utf8))
    }
}

struct RemoteServer: Decodable, Identifiable, Equatable {
    let id: String
    let name: String
    let type: String
    let version: String
    let state: String
    let players: Int
}

struct LinkReply: Decodable {
    let ok: Bool
    let error: String?
    let servers: [RemoteServer]?
    let lines: [String]?
}

struct LinkProblem: LocalizedError {
    let errorDescription: String?
    init(_ text: String) { errorDescription = text }
}

struct LinkClient {
    let address: String
    let code: String

    func call(_ action: String, _ id: String = "") async throws -> LinkReply {
        var host = address.trimmingCharacters(in: .whitespaces)
        if !host.contains(":") { host += ":\(Sealed.port)" }
        guard let url = URL(string: "http://\(host)/cairn"), url.host != nil else {
            throw LinkProblem("Indirizzo non valido")
        }
        let nonce = (0..<16).map { _ in String(format: "%02x", UInt8.random(in: 0...255)) }.joined()
        let body: [String: Any] = [
            "t": Int64(Date().timeIntervalSince1970 * 1000), "n": nonce, "a": action, "id": id,
        ]
        var request = URLRequest(url: url, timeoutInterval: 15)
        request.httpMethod = "POST"
        request.httpBody = try Sealed.seal(code, "cairn-req", JSONSerialization.data(withJSONObject: body))
        let (data, response) = try await URLSession.shared.data(for: request)
        if (response as? HTTPURLResponse)?.statusCode == 403 { throw LinkProblem("Codice sbagliato") }
        guard let plain = Sealed.open(code, "cairn-res:\(nonce)", data) else {
            throw LinkProblem("Risposta non valida: controlla il codice")
        }
        let reply = try JSONDecoder().decode(LinkReply.self, from: plain)
        guard reply.ok else { throw LinkProblem(reply.error ?? "Non riuscito") }
        return reply
    }
}
