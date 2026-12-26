// swift-tools-version: 6.2
import PackageDescription

// The native Mac app. It talks to the same `cairnd` as the Windows app, and
// needs macOS 26 for Apple's Liquid Glass.
let package = Package(
    name: "CairnApp",
    platforms: [.macOS(.v26)],
    targets: [
        .executableTarget(name: "CairnApp", path: "Sources/CairnApp")
    ],
    swiftLanguageModes: [.v5]
)
