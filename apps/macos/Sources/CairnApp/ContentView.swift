import SwiftUI

struct ContentView: View {
    @Environment(AppModel.self) private var model
    @State private var creating = false
    @State private var importing = false
    @State private var remote = false
    @State private var storage = false

    var body: some View {
        @Bindable var model = model
        NavigationSplitView {
            List(model.servers, selection: $model.selection) { server in
                HStack(spacing: 10) {
                    Circle().fill(server.stateColor).frame(width: 9, height: 9)
                    VStack(alignment: .leading) {
                        Text(server.name).lineLimit(1)
                        Text(server.server.map { "\($0.provider) \($0.version)" } ?? "processo")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }
                .tag(server.id)
            }
            .navigationSplitViewColumnWidth(min: 200, ideal: 230)
            .safeAreaInset(edge: .bottom) {
                if !model.connected {
                    VStack(alignment: .leading, spacing: 8) {
                        Text(model.problem).font(.caption).foregroundStyle(.red)
                        Button("Avvia il motore") { Task { await model.connect() } }
                            .buttonStyle(.glass)
                    }
                    .padding()
                }
            }
            .toolbar {
                Button("Spazio su disco", systemImage: "internaldrive") { storage = true }
                    .disabled(!model.connected)
                Button("Telegram e Discord", systemImage: "paperplane") { remote = true }
                    .disabled(!model.connected)
                Button("Importa modpack", systemImage: "shippingbox") { importing = true }
                    .disabled(!model.connected)
                Button("Nuovo server", systemImage: "plus") { creating = true }
                    .disabled(!model.connected)
            }
        } detail: {
            ZStack {
                Backdrop()
                if let server = model.servers.first(where: { $0.id == model.selection }) {
                    ServerView(server: server).id(server.id)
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
        .task { await model.connect() }
        .polling("servers", every: 2) { await model.refresh() }
    }
}
