import SwiftUI

// Mirror of `crates/protocol/src/rpc.rs`; keep the two in step.

struct Server: Decodable, Identifiable, Equatable {
    struct Info: Decodable, Equatable {
        let provider: String
        let version: String
        let memoryMb: Int
        let port: Int
        let lan: Bool
    }
    let id: String
    let name: String
    let state: String
    let server: Info?

    var isActive: Bool { state == "running" || state == "stopping" }
    var stateLabel: String {
        switch state {
        case "running": "Acceso"
        case "stopping": "In arresto"
        case "crashed": "Crash"
        default: "Fermo"
        }
    }
    var stateColor: Color {
        switch state {
        case "running": .green
        case "stopping": .yellow
        case "crashed": .red
        default: .gray
        }
    }
}

struct Logs: Decodable {
    let lines: [String]
    let nextOffset: Int
}

struct Metrics: Decodable {
    struct Sample: Decodable {
        let at: Double
        let cpuPercent: Double
        let memoryBytes: Double
    }
    struct Tick: Decodable { let p50: Double; let p95: Double }
    struct Distances: Decodable { let view: Int; let simulation: Int }
    let samples: [Sample]
    let players: [String]
    let memoryLimitMb: Int?
    let tick: Tick?
    let governor: Distances?
}

struct Validation: Decodable {
    struct Slot: Decodable { let slot: String; let level: String; let message: String }
    struct Plan: Decodable { let javaMajor: Int?; let javaInstalled: Bool; let serverBytes: Double?; let memoryMb: Int? }
    let slots: [Slot]
    let plan: Plan
    let ready: Bool
}

struct ShareStatus: Decodable {
    struct Crossplay: Decodable { let available: Bool; let enabled: Bool; let port: Int?; let open: Bool }
    struct Network: Decodable { let localIp: String; let gateway: String }
    struct Tool: Decodable { let installed: Bool; let running: Bool; let ip: String? }
    let crossplay: Crossplay
    let port: Int
    let lan: Bool
    let network: Network?
    let tailscale: Tool
    let playit: Tool
    struct Plugin: Decodable {
        let available: Bool
        let enabled: Bool
        let claim: String?
        let address: String?
    }
    let plugin: Plugin
    let address: String?
    let routerPortOpen: Int?
}

struct RouterCheck: Decodable {
    let upnp: Bool
    let upnpError: String?
    let publicIp: String?
    let reachability: String
}

struct Tuner: Decodable {
    struct Hardware: Decodable {
        let performanceCores: Int
        let efficiencyCores: Int
        let totalMemoryMb: Int
    }
    struct Machine: Decodable {
        let system: String?
        let threads: Int
        let physicalCores: Int?
        let availableMemoryMb: Int?
        let cpuPercent: Double?
        let freeDiskMb: Int?
        let disk: String?
        let onBattery: Bool?
        let memoryPressure: String?
    }
    struct Measure: Decodable {
        let at: Double
        let scenario: String
        let seconds: Int
        let samples: Int
        let tps: Double?
        let tickAverage: Double?
        let tickP95: Double?
        let tickWorst: Double?
        let cpuPercent: Double?
        let memoryPeakMb: Int?
        let gcPauses: Int?
        let gcTotalMs: Double?
        let players: Int
    }
    struct Setting: Decodable, Equatable { let type: String; let value: Int?; let min: Int?; let max: Int? }
    struct Value: Decodable { let key: String; let setting: Setting; let current: Int?; let planned: Int }
    let mode: String
    let preset: String
    let governor: Bool
    let governorAvailable: Bool
    let allowGameplay: Bool
    let slowMs: Int
    let calmMs: Int
    let hardware: Hardware
    let machine: Machine
    let java: String?
    let canRestore: Bool
    let scenarios: [String]
    let measuring: Int?
    let measures: [Measure]
    let reasons: [String]
    let values: [Value]
}

struct BackupList: Decodable {
    struct Item: Decodable, Identifiable {
        let id: String
        let createdAt: Double
        let kind: String
        let note: String
        let bytes: Double
        let files: Int
    }
    struct Policy: Decodable { let everyHours: Int; let keep: Int }
    let backups: [Item]
    let policy: Policy
}

struct AuditEntry: Decodable {
    let at: Double
    let key: String
    let old: String?
    let new: String?
}

struct HelperStatus: Decodable { let available: Bool; let enabled: Bool }

struct Finding: Decodable, Identifiable {
    let id: String
    let title: String
    let advice: String
    let fix: String?
    let line: String
}

struct Drift: Decodable {
    struct Change: Decodable { let key: String; let expected: String; let found: String; let canKeep: Bool }
    let changes: [Change]
    let offline: Bool
}

struct ModEntry: Decodable, Identifiable {
    let file: String
    let name: String
    let quarantined: Bool
    let reason: String
    let ask: Bool
    var id: String { file }
}

struct Review: Decodable {
    struct Missing: Decodable { let id: String; let requiredBy: String }
    let draftId: Int
    let name: String
    let minecraft: String
    let loader: String
    let loaderVersion: String?
    let mods: [ModEntry]
    let missing: [Missing]
    let warnings: [String]
}

struct BotsStatus: Decodable {
    let node: Bool
    let installed: Bool
    let installing: Bool
    let installError: String?
    let blocker: String?
    let count: Int
    let most: Int
    let log: [String]
}
