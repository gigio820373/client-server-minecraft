import SwiftUI

@main
struct CairnApp: App {
    @State private var model = AppModel()

    var body: some Scene {
        WindowGroup("Cairn") {
            ContentView()
                .environment(model)
                .frame(minWidth: 920, minHeight: 620)
                .preferredColorScheme(.dark)
                .tint(Theme.ember)
        }
        .defaultSize(width: 1180, height: 780)
    }
}

@MainActor
@Observable
final class AppModel {
    var servers: [Server] = []
    var selection: String?
    var connected = false
    var problem = ""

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
    }
}
