import SwiftUI

enum Theme {
    static let ember = Color(red: 0.91, green: 0.64, blue: 0.35)
}

/// Warm stone colours behind everything, so the glass has something to bend.
struct Backdrop: View {
    var body: some View {
        MeshGradient(
            width: 3, height: 3,
            points: [
                [0, 0], [0.5, 0], [1, 0],
                [0, 0.5], [0.6, 0.45], [1, 0.5],
                [0, 1], [0.5, 1], [1, 1],
            ],
            colors: [
                Color(red: 0.10, green: 0.09, blue: 0.08), Color(red: 0.16, green: 0.11, blue: 0.09),
                Color(red: 0.09, green: 0.10, blue: 0.13),
                Color(red: 0.13, green: 0.14, blue: 0.10), Color(red: 0.30, green: 0.18, blue: 0.09),
                Color(red: 0.11, green: 0.10, blue: 0.12),
                Color(red: 0.08, green: 0.11, blue: 0.10), Color(red: 0.11, green: 0.09, blue: 0.08),
                Color(red: 0.19, green: 0.12, blue: 0.09),
            ]
        )
        .ignoresSafeArea()
    }
}

extension View {
    /// A panel of Liquid Glass.
    func glassCard() -> some View {
        padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .glassEffect(.regular, in: .rect(cornerRadius: 18))
    }
}

/// A scrolling column of cards, the layout of every panel.
struct Panel<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        ScrollView {
            GlassEffectContainer(spacing: 12) {
                VStack(spacing: 12) { content }
            }
            .frame(maxWidth: 720)
            .frame(maxWidth: .infinity)
            .padding(20)
        }
    }
}

struct Card<Content: View>: View {
    let title: String
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(title).font(.headline)
            content
        }
        .glassCard()
    }
}

/// Text the user will want to paste somewhere.
struct Copyable: View {
    let label: String
    let value: String

    var body: some View {
        HStack {
            Text(label).foregroundStyle(.secondary)
            Text(value).font(.body.monospaced()).textSelection(.enabled)
            Button("Copia", systemImage: "doc.on.doc") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(value, forType: .string)
            }
            .labelStyle(.iconOnly)
            .buttonStyle(.glass)
        }
    }
}

/// Repeats `work` while the view is on screen and the app is not hidden, so an
/// idle window costs nothing.
struct Polling: ViewModifier {
    @Environment(\.scenePhase) private var phase
    let key: String
    let seconds: Double
    let work: @MainActor () async -> Void

    func body(content: Content) -> some View {
        content.task(id: "\(key) \(phase == .background)") {
            guard phase != .background else { return }
            while !Task.isCancelled {
                await work()
                let pace = NSApp.occlusionState.contains(.visible) ? seconds : max(seconds, 10)
                try? await Task.sleep(for: .seconds(pace))
            }
        }
    }
}

extension View {
    func polling(_ key: String, every seconds: Double, _ work: @escaping @MainActor () async -> Void) -> some View {
        modifier(Polling(key: key, seconds: seconds, work: work))
    }
}
