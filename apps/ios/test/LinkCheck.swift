import Foundation

@main
struct LinkCheck {
    static func main() async throws {
        let client = LinkClient(address: "127.0.0.1", code: "ABCD-EFGH-JKLM-NPQR")
        let reply = try await client.call("list")
        precondition(reply.servers != nil, "no list")
        do {
            _ = try await LinkClient(address: "127.0.0.1", code: "AAAA-AAAA-AAAA-AAAA").call("list")
            preconditionFailure("a wrong code got in")
        } catch let problem as LinkProblem {
            precondition(problem.errorDescription == "Codice sbagliato", problem.errorDescription ?? "")
        }
        print("remote control ok")
    }
}
