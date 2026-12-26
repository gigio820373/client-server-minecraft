import SwiftUI

private struct FileEntry: Decodable, Identifiable, Equatable {
    let path: String
    let size: Int
    var id: String { path }
}

private struct FileText: Decodable {
    let text: String
    let hash: String
}

private struct Saved: Decodable {
    let hash: String
}

/// The server's configuration files. The engine checks and backs up.
struct FilesView: View {
    let server: Server
    @State private var files: [FileEntry] = []
    @State private var open: String?
    @State private var text = ""
    @State private var original = ""
    @State private var hash = ""
    @State private var crlf = false
    @State private var note = ""
    @State private var problem = ""
    @State private var busy = false

    private var changed: Bool { text != original }

    var body: some View {
        HSplitView {
            List(files, selection: Binding(
                get: { open },
                // Unsaved changes are not thrown away by a click elsewhere.
                set: { path in if let path, !changed { read(path) } }
            )) { file in
                Text(file.path).lineLimit(1).truncationMode(.head).tag(file.path)
            }
            .frame(minWidth: 180, idealWidth: 220, maxWidth: 320)
            .overlay {
                if files.isEmpty {
                    Text("Nessun file: avvia il server almeno una volta.")
                        .foregroundStyle(.secondary).multilineTextAlignment(.center).padding()
                }
            }

            VStack(alignment: .leading, spacing: 8) {
                if server.isActive {
                    Text("Ferma il server per modificare i file.").foregroundStyle(.secondary)
                }
                if open != nil {
                    TextEditor(text: $text)
                        .font(.body.monospaced())
                        .autocorrectionDisabled()
                        .disabled(server.isActive)
                    HStack {
                        Button("Salva", action: save)
                            .buttonStyle(.glassProminent)
                            .keyboardShortcut("s")
                            .disabled(server.isActive || !changed || busy)
                        Button("Annulla modifiche") { text = original }
                            .disabled(!changed || busy)
                        Button("Ricarica") { if let open { read(open) } }
                            .disabled(changed || busy)
                    }
                    .buttonStyle(.glass)
                } else {
                    ContentUnavailableView("Scegli un file", systemImage: "doc.text")
                }
                if !note.isEmpty { Text(note).foregroundStyle(.secondary) }
                if !problem.isEmpty { Text(problem).foregroundStyle(.red).textSelection(.enabled) }
            }
            .padding(12)
            .frame(minWidth: 360, maxWidth: .infinity, maxHeight: .infinity)
        }
        .task {
            do {
                files = try await Daemon.call("files.list", ["instanceId": server.id])
            } catch {
                problem = error.localizedDescription
            }
        }
    }

    private func read(_ path: String) {
        note = ""
        problem = ""
        Task {
            do {
                let file: FileText = try await Daemon.call("files.read", ["instanceId": server.id, "path": path])
                crlf = file.text.contains("\r\n")
                original = file.text.replacingOccurrences(of: "\r\n", with: "\n")
                text = original
                hash = file.hash
                open = path
            } catch {
                problem = error.localizedDescription
            }
        }
    }

    private func save() {
        guard let open else { return }
        busy = true
        note = ""
        problem = ""
        let sent = text
        Task {
            do {
                let saved: Saved = try await Daemon.call("files.write", [
                    "instanceId": server.id,
                    "path": open,
                    "text": crlf ? sent.replacingOccurrences(of: "\n", with: "\r\n") : sent,
                    "hash": hash,
                ])
                hash = saved.hash
                original = sent
                note = "Salvato. Prima della modifica Cairn ha fatto un backup."
            } catch {
                problem = error.localizedDescription
            }
            busy = false
        }
    }
}
