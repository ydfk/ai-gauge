import Foundation

struct AppStorage {
    private let fileManager = FileManager.default
    private let root: URL

    init() {
        let base = fileManager.urls(
            for: .applicationSupportDirectory,
            in: .userDomainMask
        ).first ?? fileManager.homeDirectoryForCurrentUser
        let newRoot = base.appendingPathComponent("AI Gauge", isDirectory: true)
        let legacyRoot = base.appendingPathComponent("Codex Gauge Native", isDirectory: true)
        Self.migrateLegacyIfNeeded(fileManager: fileManager, newRoot: newRoot, legacyRoot: legacyRoot)
        root = newRoot
    }

    func loadConfig() -> AppConfig {
        var config = read(AppConfig.self, from: root.appendingPathComponent("config.json")) ?? AppConfig()
        config.normalizeActiveProvider()
        return config
    }

    func saveConfig(_ config: AppConfig) throws {
        try write(config, to: root.appendingPathComponent("config.json"))
    }

    func loadSnapshots() -> [ProviderId: ProviderSnapshot] {
        if let map = read([String: ProviderSnapshot].self, from: root.appendingPathComponent("snapshots.json")) {
            var result: [ProviderId: ProviderSnapshot] = [:]
            for (key, value) in map {
                switch key.lowercased() {
                case "codex":
                    result[.codex] = value
                case "antigravity", "gemini":
                    result[.antigravity] = value
                default:
                    break
                }
            }
            return result
        }
        if let legacy = read(CodexUsageSnapshot.self, from: root.appendingPathComponent("snapshot.json")) {
            return [.codex: legacy]
        }
        return [:]
    }

    func saveSnapshots(_ snapshots: [ProviderId: ProviderSnapshot]) throws {
        var encoded: [String: ProviderSnapshot] = [:]
        for (provider, snapshot) in snapshots {
            encoded[provider.rawValue] = snapshot
        }
        try write(encoded, to: root.appendingPathComponent("snapshots.json"))
    }

    func loadNotificationStates() -> [ProviderId: QuotaNotificationState] {
        if let map = read([String: QuotaNotificationState].self, from: root.appendingPathComponent("notifications-v2.json")) {
            var result: [ProviderId: QuotaNotificationState] = [:]
            for (key, value) in map {
                switch key.lowercased() {
                case "codex":
                    result[.codex] = value
                case "antigravity", "gemini":
                    result[.antigravity] = value
                default:
                    break
                }
            }
            return result
        }
        if let legacy = read(QuotaNotificationState.self, from: root.appendingPathComponent("notifications.json")) {
            return [.codex: legacy]
        }
        return [:]
    }

    func saveNotificationStates(_ states: [ProviderId: QuotaNotificationState]) throws {
        var encoded: [String: QuotaNotificationState] = [:]
        for (provider, state) in states {
            encoded[provider.rawValue] = state
        }
        try write(encoded, to: root.appendingPathComponent("notifications-v2.json"))
    }

    private static func migrateLegacyIfNeeded(
        fileManager: FileManager,
        newRoot: URL,
        legacyRoot: URL
    ) {
        let newConfig = newRoot.appendingPathComponent("config.json")
        let legacyConfig = legacyRoot.appendingPathComponent("config.json")
        guard !fileManager.fileExists(atPath: newConfig.path),
              fileManager.fileExists(atPath: legacyConfig.path) else {
            return
        }
        try? fileManager.createDirectory(at: newRoot, withIntermediateDirectories: true)
        for name in ["config.json", "snapshot.json", "snapshots.json", "notifications.json", "notifications-v2.json"] {
            let src = legacyRoot.appendingPathComponent(name)
            let dst = newRoot.appendingPathComponent(name)
            if fileManager.fileExists(atPath: src.path), !fileManager.fileExists(atPath: dst.path) {
                try? fileManager.copyItem(at: src, to: dst)
            }
        }
    }

    private func read<Value: Decodable>(_ type: Value.Type, from url: URL) -> Value? {
        guard let data = try? Data(contentsOf: url) else { return nil }
        return try? JSONDecoder().decode(type, from: data)
    }

    private func write<Value: Encodable>(_ value: Value, to url: URL) throws {
        try fileManager.createDirectory(at: root, withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        let data = try encoder.encode(value)
        try data.write(to: url, options: .atomic)
        try fileManager.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
    }
}
