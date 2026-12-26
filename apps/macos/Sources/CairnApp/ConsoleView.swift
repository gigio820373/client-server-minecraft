import SwiftUI

private struct LogLine: Identifiable, Equatable {
    let id: Int
    let text: String

    var color: Color {
        if text.contains("ERROR]") || text.contains("FATAL]") || text.contains("Exception")
            || text.range(of: #"^\s+at "#, options: .regularExpression) != nil { return .red }
        if text.contains("WARN]") { return .yellow }
        if text.contains("Done (") { return .green }
        return .primary
    }
}

struct ConsoleView: View {
    let server: Server
    @State private var lines: [LogLine] = []
    @State private var offset = 0
    @State private var counter = 0
    @State private var command = ""
    @State private var problem = ""

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 2) {
                if lines.isEmpty {
                    Text("La console è vuota. Avvia il server.").foregroundStyle(.secondary)
                }
                ForEach(lines) { line in
                    Text(line.text)
                        .foregroundStyle(line.color)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .font(.caption.monospaced())
            .textSelection(.enabled)
            .padding(.horizontal, 20)
        }
        .defaultScrollAnchor(.bottom)
        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 4) {
                if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
                HStack {
                    TextField(server.state == "running" ? "comando del server…" : "il server è fermo", text: $command)
                        .textFieldStyle(.plain)
                        .font(.body.monospaced())
                        .padding(.horizontal, 16)
                        .padding(.vertical, 9)
                        .glassEffect(.regular.interactive(), in: .capsule)
                        .onSubmit(send)
                    Button("Invia", systemImage: "arrow.up", action: send)
                        .labelStyle(.iconOnly)
                        .buttonStyle(.glassProminent)
                        .disabled(command.isEmpty)
                }
                .disabled(server.state != "running")
            }
            .padding(14)
        }
        // Starting the server truncates its log: read it again from the top.
        .onChange(of: server.state) { old, new in
            if new == "running", old != "stopping" {
                lines = []
                offset = 0
            }
        }
        .polling("console \(server.id)", every: 0.6) { await read() }
    }

    private func read() async {
        let from = offset
        guard let logs: Logs = try? await Daemon.call("instance.logs", ["instanceId": server.id, "fromOffset": from]),
              offset == from else { return }
        offset = logs.nextOffset
        guard !logs.lines.isEmpty else { return }
        var next = lines
        for text in logs.lines {
            counter += 1
            next.append(LogLine(id: counter, text: text))
        }
        if next.count > 1500 { next.removeFirst(next.count - 1500) }
        lines = next
    }

    private func send() {
        let line = command.trimmingCharacters(in: .whitespaces)
        guard !line.isEmpty, server.state == "running" else { return }
        command = ""
        Task {
            do {
                try await Daemon.send("instance.command", ["instanceId": server.id, "line": line])
                problem = ""
            } catch {
                problem = error.localizedDescription
            }
        }
    }
}
