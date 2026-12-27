import SwiftUI

struct ContentView: View {
    @Environment(AppModel.self) private var model
    @State private var creating = false
    @State private var importing = false
    @State private var remote = false
    @State private var storage = false
    @State private var place: Place?

    /// Screens that belong to no server.
    private enum Place { case generator, worlds, activity }

    private func about(_ server: Server) -> String {
        if let info = server.server { return "\(info.provider) \(info.version)" }
        if let live = server.live { return "Dal vivo \(live.version)" }
        return "processo"
    }

    var body: some View {
        @Bindable var model = model
        NavigationSplitView {
            List(model.servers, selection: $model.selection) { server in
                HStack(spacing: 10) {
                    Circle().fill(server.stateColor).frame(width: 9, height: 9)
                    VStack(alignment: .leading) {
                        Text(server.name).lineLimit(1)
                        Text(about(server))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }
                .tag(server.id)
            }
            .navigationSplitViewColumnWidth(min: 200, ideal: 230)
            // Buttons with their names, as on Windows: a narrow toolbar would hide them.
            .safeAreaInset(edge: .bottom) {
                VStack(alignment: .leading, spacing: 8) {
                    if !model.connected {
                        Text(model.problem).font(.caption).foregroundStyle(.red)
                        Button("Avvia il motore") { Task { await model.connect() } }
                    }
                    Group {
                        sidebarButton("Nuovo server", "plus") { creating = true }
                        sidebarButton("Generatore mondi", "globe.europe.africa") { go(.generator) }
                        sidebarButton("I miei mondi", "map") { go(.worlds) }
                        sidebarButton("Attività", "list.bullet.clipboard") { go(.activity) }
                        sidebarButton("Importa modpack", "shippingbox") { importing = true }
                        sidebarButton("Telegram e Discord", "paperplane") { remote = true }
                        sidebarButton("Spazio su disco", "internaldrive") { storage = true }
                    }
                    .disabled(!model.connected)
                    Link("☕ Offrimi un caffè", destination: URL(string: "https://ko-fi.com/gigiogi820373")!)
                        .font(.caption)
                }
                .buttonStyle(.glass)
                .padding(10)
            }
        } detail: {
            ZStack {
                Backdrop()
                if let server = model.servers.first(where: { $0.id == model.selection }) {
                    ServerView(server: server).id(server.id)
                } else if let place {
                    switch place {
                    case .generator: GeneratorView { id in Task { await model.refresh(); model.selection = id } }
                    case .worlds: WorldsView()
                    case .activity: ActivityView()
                    }
                } else {
                    ContentUnavailableView {
                        Label("Cairn", systemImage: "mountain.2")
                    } description: {
                        Text("Scegli un server a sinistra, o creane uno.")
                    } actions: {
                        Button("Nuovo server") { creating = true }
                            .buttonStyle(.glassProminent)
                            .disabled(!model.connected)
                    }
                }
            }
        }
        .sheet(isPresented: $creating) { NewServerView() }
        .sheet(isPresented: $importing) { ImportView() }
        .sheet(isPresented: $remote) { RemoteView() }
        .sheet(isPresented: $storage) { StorageView() }
        .alert("Cairn ha riparato i suoi dati", isPresented: Binding(
            get: { !model.notice.isEmpty }, set: { if !$0 { model.notice = "" } }
        )) {
            Button("Ho capito") { model.notice = "" }
        } message: {
            Text(model.notice)
        }
        .task { await model.connect() }
        .polling("servers", every: 2) { await model.refresh() }
    }

    private func go(_ next: Place) {
        model.selection = nil
        place = next
    }

    private func sidebarButton(_ title: String, _ icon: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Label(title, systemImage: icon).frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}
