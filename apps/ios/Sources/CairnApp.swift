import SwiftUI

@_cdecl("cairn_app_main")
func cairnAppMain() { MainActor.assumeIsolated { CairnApp.main() } }

struct CairnApp: App {
    var body: some Scene {
        WindowGroup {
            TabView {
                RemoteScreen().tabItem { Label("Telecomando", systemImage: "av.remote") }
                LocalScreen().tabItem { Label("Su questo dispositivo", systemImage: "server.rack") }
            }
            .tint(.green)
        }
    }
}
