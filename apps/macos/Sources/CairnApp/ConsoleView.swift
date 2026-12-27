import AppKit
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

/// Things people ask a server often, without having to remember the words.
private struct Quick: Identifiable {
    let label: String
    let line: String
    var id: String { line }
}

private let quick = [
    Quick(label: "Chi c'è", line: "list"), Quick(label: "Salva il mondo", line: "save-all"),
    Quick(label: "Fai giorno", line: "time set day"), Quick(label: "Togli la pioggia", line: "weather clear"),
]

/// What Cairn's own measurements print: hidden unless asked for.
private let measuring = #"System chat: (The game is running normally|Target tick rate|Percentiles)|Average time per tick"#

struct ConsoleView: View {
    let server: Server
    @State private var lines: [LogLine] = []
    @State private var offset = 0
    @State private var counter = 0
    @State private var command = ""
    @State private var problem = ""
    @State private var search = ""
    @State private var technical = false
    @State private var history: [String] = []
    @State private var back = 0

    private var shown: [LogLine] {
        let wanted = search.trimmingCharacters(in: .whitespaces)
        return lines.filter { line in
            (technical || line.text.range(of: measuring, options: .regularExpression) == nil)
                && (wanted.isEmpty || line.text.localizedCaseInsensitiveContains(wanted))
        }
    }

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 2) {
                if lines.isEmpty {
                    Text("La console è vuota. Avvia il server.").foregroundStyle(.secondary)
                } else if shown.isEmpty {
                    Text("Nessuna riga corrisponde.").foregroundStyle(.secondary)
                }
                ForEach(shown) { line in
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
        .safeAreaInset(edge: .top) {
            HStack {
                TextField("Cerca nella console", text: $search)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 240)
                Toggle("Messaggi tecnici", isOn: $technical)
                Spacer()
                Button("Copia", systemImage: "doc.on.doc") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(shown.map(\.text).joined(separator: "\n"), forType: .string)
                }
                .buttonStyle(.glass)
                .disabled(shown.isEmpty)
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 6)
        }
        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 4) {
                if !problem.isEmpty { Text(problem).foregroundStyle(.red) }
                HStack {
                    ForEach(quick) { item in
                        Button(item.label) { run(item.line) }
                            .help(item.line)
                    }
                    Spacer()
                }
                .buttonStyle(.glass)
                .disabled(server.state != "running")
                HStack {
                    TextField(server.state == "running" ? "comando del server…" : "il server è fermo", text: $command)
                        .textFieldStyle(.plain)
                        .font(.body.monospaced())
                        .padding(.horizontal, 16)
                        .padding(.vertical, 9)
                        .glassEffect(.regular.interactive(), in: .capsule)
                        .onSubmit(send)
                        // Arrow up and down bring back what was already sent.
                        .onKeyPress(.upArrow) { recall(1) }
                        .onKeyPress(.downArrow) { recall(-1) }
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

    /// Reads up to the end, then shows the new lines together: a long console
    /// appears at once.
    private func read() async {
        var fresh: [String] = []
        while !Task.isCancelled {
            let from = offset
            guard let logs: Logs = try? await Daemon.call("instance.logs", ["instanceId": server.id, "fromOffset": from])
            else { break }
            // The server restarted while waiting: this answer is about the old log.
            guard offset == from else { return }
            offset = logs.nextOffset
            if logs.lines.isEmpty { break }
            fresh = Array((fresh + logs.lines).suffix(1500))
        }
        guard !fresh.isEmpty else { return }
        var next = lines
        for text in fresh {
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
        history = Array((history.filter { $0 != line } + [line]).suffix(50))
        back = 0
        run(line)
    }

    private func recall(_ step: Int) -> KeyPress.Result {
        back = max(0, min(history.count, back + step))
        command = back == 0 ? "" : history[history.count - back]
        return .handled
    }

    private func run(_ line: String) {
        guard server.state == "running" else { return }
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
