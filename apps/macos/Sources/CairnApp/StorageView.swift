import SwiftUI

private struct Usage: Decodable {
    let serversBytes: Int64
    let worldsBytes: Int64
    let backupsBytes: Int64
    let javaBytes: Int64
    let unusedJavaBytes: Int64
    let downloadsBytes: Int64
}

private struct Freed: Decodable {
    let freedBytes: Int64
}

private func size(_ bytes: Int64) -> String {
    ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file)
}

struct StorageView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var usage: Usage?
    @State private var note = ""
    @State private var busy = false

    var body: some View {
        VStack(spacing: 0) {
            Form {
                if let usage {
                    Section("Spazio usato da Cairn") {
                        LabeledContent("Server e mondi in uso", value: size(usage.serversBytes))
                        LabeledContent("Mondi messi da parte", value: size(usage.worldsBytes))
                        LabeledContent("Backup", value: size(usage.backupsBytes))
                        LabeledContent("Java", value: size(usage.javaBytes))
                        LabeledContent("File scaricati", value: size(usage.downloadsBytes))
                    }
                    Section {
                        Button("Libera \(size(usage.downloadsBytes + usage.unusedJavaBytes))") { run(clean: true) }
                            .buttonStyle(.glass)
                            .disabled(busy || usage.downloadsBytes + usage.unusedJavaBytes == 0)
                        Text("Toglie solo file che si possono riscaricare. Mondi e backup restano.")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
                if !note.isEmpty { Text(note) }
            }
            .formStyle(.grouped)
            HStack {
                Spacer()
                Button("Chiudi") { dismiss() }
                    .buttonStyle(.glassProminent)
                    .keyboardShortcut(.cancelAction)
            }
            .padding(16)
        }
        .frame(width: 440, height: 420)
        .task { run(clean: false) }
    }

    private func run(clean: Bool) {
        busy = true
        Task {
            do {
                if clean {
                    let freed: Freed = try await Daemon.call("storage.clean")
                    note = "Liberati \(size(freed.freedBytes))."
                }
                usage = try await Daemon.call("storage.get")
            } catch {
                note = error.localizedDescription
            }
            busy = false
        }
    }
}
