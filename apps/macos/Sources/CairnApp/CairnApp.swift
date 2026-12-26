import SwiftUI

@main
struct CairnApp: App {
    @NSApplicationDelegateAdaptor private var delegate: AppDelegate
    @State private var model = AppModel()

    var body: some Scene {
        Window("Cairn", id: "main") {
            ContentView()
                .environment(model)
                .frame(minWidth: 920, minHeight: 620)
                .preferredColorScheme(.dark)
                .tint(Theme.ember)
        }
        .defaultSize(width: 1180, height: 780)

        MenuBarExtra("Cairn", systemImage: "mountain.2") { TrayMenu() }
    }
}

/// Closing the window leaves Cairn in the menu bar.
final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }
}

private struct TrayMenu: View {
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        Button("Apri Cairn") {
            openWindow(id: "main")
            NSApp.activate()
        }
        Divider()
        Button("Esci (i server restano accesi)") { NSApp.terminate(nil) }
        Button("Ferma i server ed esci") {
            Task { @MainActor in
                // The engine finishes stopping the servers on its own.
                try? await Daemon.send("system.shutdown")
                NSApp.terminate(nil)
            }
        }
    }
}

@MainActor
@Observable
final class AppModel {
    var servers: [Server] = []
    var selection: String?
    var connected = false
    var problem = ""
    /// Something the engine had to repair when it started.
    var notice = ""

    private struct Info: Decodable { let notice: String? }

    func refresh() async {
        do {
            let next: [Server] = try await Daemon.call("instance.list")
            // Assigning only on change keeps SwiftUI from redrawing for nothing.
            if next != servers { servers = next }
            if !connected { connected = true }
            if !problem.isEmpty { problem = "" }
        } catch {
            connected = false
            problem = error.localizedDescription
        }
    }

    func connect() async {
        do {
            try await Daemon.start()
        } catch {
            problem = error.localizedDescription
        }
        await refresh()
        let info: Info? = try? await Daemon.call("system.info")
        notice = info?.notice ?? ""
    }
}
