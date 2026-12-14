import Foundation

public enum ProviderId: String, Codable, CaseIterable, Identifiable, Sendable {
    case codex
    case antigravity

    public var id: String { rawValue }

    public var displayName: String {
        switch self {
        case .codex: "Codex"
        case .antigravity: "Antigravity"
        }
    }

    public var shortLabel: String {
        switch self {
        case .codex: "◎"
        case .antigravity: "✦"
        }
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        let raw = try container.decode(String.self).trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        switch raw {
        case "codex": self = .codex
        case "antigravity", "gemini": self = .antigravity
        default:
            throw DecodingError.dataCorruptedError(in: container, debugDescription: "Invalid provider id")
        }
    }
}

public enum PlanFormatter {
    public static func format(_ raw: String?) -> String? {
        guard let trimmed = raw?.trimmingCharacters(in: .whitespacesAndNewlines),
              !trimmed.isEmpty else {
            return nil
        }
        let lower = trimmed.lowercased()
        let mappings: [(String, String)] = [
            ("ultra", "Ultra"),
            ("pro", "Pro"),
            ("plus", "Plus"),
            ("free", "Free"),
            ("team", "Team"),
            ("enterprise", "Enterprise"),
            ("standard", "Standard"),
        ]
        for (needle, label) in mappings where lower.contains(needle) {
            return label
        }
        return trimmed.prefix(1).uppercased() + trimmed.dropFirst()
    }
}

public enum SnapshotSource: String, Codable, Sendable {
    case authJSON = "auth-json"
    case appServer = "app-server"
    case sessionLog = "session-log"
    case agyCLI = "agy-cli"
    case oauthAPI = "oauth-api"
}

public enum SnapshotStatus: String, Codable, Sendable {
    case ok
    case notInstalled = "not_installed"
    case notLoggedIn = "not_logged_in"
    case invalidAuth = "invalid_auth"
    case requestFailed = "request_failed"
}

public struct UsageWindow: Codable, Equatable, Sendable {
    public let name: String
    public let usedPercent: Double?
    public let remainingPercent: Double?
    public let resetAt: Int64?
    public let windowDurationSeconds: Int64?

    public init(
        name: String,
        usedPercent: Double?,
        remainingPercent: Double?,
        resetAt: Int64?,
        windowDurationSeconds: Int64?
    ) {
        self.name = name
        self.usedPercent = usedPercent
        self.remainingPercent = remainingPercent
        self.resetAt = resetAt.flatMap { $0 > 0 ? $0 : nil }
        self.windowDurationSeconds = windowDurationSeconds
    }
}

public enum RemainingStatus: Equatable, Sendable {
    case unknown
    case empty
    case critical
    case low
    case mid
    case good
    case full

    public init(remainingPercent: Double?) {
        guard let remainingPercent else {
            self = .unknown
            return
        }
        switch remainingPercent {
        case ...5:
            self = .empty
        case ...15:
            self = .critical
        case ...30:
            self = .low
        case ...50:
            self = .mid
        case ...70:
            self = .good
        default:
            self = .full
        }
    }
}

public struct ResetCreditItem: Codable, Equatable, Identifiable, Sendable {
    public let status: String?
    public let title: String?
    public let grantedAt: String?
    public let expiresAt: String?

    public var id: String {
        [title, grantedAt, expiresAt, status].compactMap { $0 }.joined(separator: "|")
    }

    public init(status: String?, title: String?, grantedAt: String?, expiresAt: String?) {
        self.status = status
        self.title = title
        self.grantedAt = grantedAt
        self.expiresAt = expiresAt
    }
}

public struct ExtraDetailItem: Codable, Equatable, Identifiable, Sendable {
    public let title: String
    public let subtitle: String
    public let status: String
    public let available: Bool

    public var id: String { "\(title)|\(subtitle)|\(status)" }

    public init(title: String, subtitle: String, status: String, available: Bool) {
        self.title = title
        self.subtitle = subtitle
        self.status = status
        self.available = available
    }
}

public struct UsageCredits: Codable, Equatable, Sendable {
    public let remaining: Int64?
    public let availableCount: Int64?
    public let resetCredits: Int64?
    public let resetAt: Int64?
    public let items: [ResetCreditItem]

    public init(
        remaining: Int64?,
        availableCount: Int64?,
        resetCredits: Int64?,
        resetAt: Int64?,
        items: [ResetCreditItem]
    ) {
        self.remaining = remaining
        self.availableCount = availableCount
        self.resetCredits = resetCredits
        self.resetAt = resetAt
        self.items = items
    }

    public var availableResetCount: Int64? {
        if let aggregate = availableCount ?? resetCredits ?? remaining {
            return aggregate
        }
        let recognizedStatuses = items.compactMap { item -> String? in
            guard let status = item.status?.lowercased(),
                  ["available", "active", "consumed", "used", "expired"].contains(status) else {
                return nil
            }
            return status
        }
        if !recognizedStatuses.isEmpty {
            return Int64(recognizedStatuses.count { $0 == "available" || $0 == "active" })
        }
        return nil
    }
}

public struct CodexUsageSnapshot: Codable, Equatable, Sendable {
    public let provider: ProviderId
    public let source: SnapshotSource
    public let status: SnapshotStatus
    public let planType: String?
    public let primaryWindow: UsageWindow?
    public let primaryWindowUnlimited: Bool
    public let secondaryWindow: UsageWindow?
    public let credits: UsageCredits?
    public let extraSectionTitle: String?
    public let extraItems: [ExtraDetailItem]
    public let rateLimitReachedType: String?
    public let updatedAt: Int64

    enum CodingKeys: String, CodingKey {
        case provider, source, status, planType, primaryWindow, primaryWindowUnlimited
        case secondaryWindow, credits, extraSectionTitle, extraItems, rateLimitReachedType, updatedAt
    }

    public init(
        provider: ProviderId = .codex,
        source: SnapshotSource,
        status: SnapshotStatus,
        planType: String? = nil,
        primaryWindow: UsageWindow? = nil,
        primaryWindowUnlimited: Bool = false,
        secondaryWindow: UsageWindow? = nil,
        credits: UsageCredits? = nil,
        extraSectionTitle: String? = nil,
        extraItems: [ExtraDetailItem] = [],
        rateLimitReachedType: String? = nil,
        updatedAt: Int64 = Int64(Date().timeIntervalSince1970)
    ) {
        self.provider = provider
        self.source = source
        self.status = status
        self.planType = planType
        self.primaryWindow = primaryWindow
        self.primaryWindowUnlimited = primaryWindowUnlimited
        self.secondaryWindow = secondaryWindow
        self.credits = credits
        self.extraSectionTitle = extraSectionTitle
        self.extraItems = extraItems
        self.rateLimitReachedType = rateLimitReachedType
        self.updatedAt = updatedAt
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        provider = try container.decodeIfPresent(ProviderId.self, forKey: .provider) ?? .codex
        source = try container.decode(SnapshotSource.self, forKey: .source)
        status = try container.decode(SnapshotStatus.self, forKey: .status)
        planType = try container.decodeIfPresent(String.self, forKey: .planType)
        primaryWindow = try container.decodeIfPresent(UsageWindow.self, forKey: .primaryWindow)
        primaryWindowUnlimited = try container.decodeIfPresent(Bool.self, forKey: .primaryWindowUnlimited) ?? false
        secondaryWindow = try container.decodeIfPresent(UsageWindow.self, forKey: .secondaryWindow)
        credits = try container.decodeIfPresent(UsageCredits.self, forKey: .credits)
        extraSectionTitle = try container.decodeIfPresent(String.self, forKey: .extraSectionTitle)
        extraItems = try container.decodeIfPresent([ExtraDetailItem].self, forKey: .extraItems) ?? []
        rateLimitReachedType = try container.decodeIfPresent(String.self, forKey: .rateLimitReachedType)
        updatedAt = try container.decodeIfPresent(Int64.self, forKey: .updatedAt) ?? Int64(Date().timeIntervalSince1970)
    }

    public static func empty(
        provider: ProviderId = .codex,
        source: SnapshotSource,
        status: SnapshotStatus
    ) -> CodexUsageSnapshot {
        CodexUsageSnapshot(provider: provider, source: source, status: status)
    }

    public var hasCompleteUsage: Bool {
        status == .ok && (primaryWindow != nil || secondaryWindow != nil)
    }

    public var bottleneckRemainingPercent: Double? {
        var candidates: [Double] = []
        if !primaryWindowUnlimited, let value = primaryWindow?.remainingPercent {
            candidates.append(min(100, max(0, value)))
        }
        if let value = secondaryWindow?.remainingPercent {
            candidates.append(min(100, max(0, value)))
        }
        return candidates.min()
    }
}

public typealias ProviderSnapshot = CodexUsageSnapshot

public enum PreferredProvider: String, Codable, CaseIterable, Sendable {
    case appServer = "app-server"
    case api
}

public enum GeminiSourcePreference: String, Codable, CaseIterable, Sendable {
    case cli
    case api
}

public enum MenuBarDisplay: String, Codable, CaseIterable, Sendable {
    case summary
    case fiveAndSeven
    case fiveHour
    case iconOnly

    public init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        let value = try container.decode(String.self)
        guard let mode = Self(rawValue: value) else {
            throw DecodingError.dataCorruptedError(in: container, debugDescription: "Invalid menu bar mode")
        }
        self = mode == .iconOnly ? .iconOnly : .summary
    }
}

public struct CodexProviderConfig: Codable, Equatable, Sendable {
    public var enabled: Bool
    public var command: String
    public var preferredSource: PreferredProvider

    public init(
        enabled: Bool = true,
        command: String = "codex",
        preferredSource: PreferredProvider = .appServer
    ) {
        self.enabled = enabled
        self.command = command
        self.preferredSource = preferredSource
    }
}

public struct GeminiProviderConfig: Codable, Equatable, Sendable {
    public var enabled: Bool
    public var command: String
    public var preferredSource: GeminiSourcePreference

    public init(
        enabled: Bool = true,
        command: String = "agy",
        preferredSource: GeminiSourcePreference = .cli
    ) {
        self.enabled = enabled
        self.command = command
        self.preferredSource = preferredSource
    }
}

public struct AppConfig: Codable, Equatable, Sendable {
    public var version: Int
    public var refreshIntervalSeconds: Int
    public var startOnBoot: Bool
    public var menuBarDisplay: MenuBarDisplay
    public var automaticallyChecksForUpdates: Bool
    public var activeProvider: ProviderId
    public var codex: CodexProviderConfig
    public var antigravity: GeminiProviderConfig
    public var quotaNotification: QuotaNotificationConfig

    enum CodingKeys: String, CodingKey {
        case version
        case refreshIntervalSeconds
        case startOnBoot
        case menuBarDisplay
        case automaticallyChecksForUpdates
        case activeProvider
        case codex
        case antigravity
        case gemini
        case quotaNotification
        case command
        case preferredProvider
    }

    public var command: String {
        get { codex.command }
        set { codex.command = newValue }
    }

    public var preferredProvider: PreferredProvider {
        get { codex.preferredSource }
        set { codex.preferredSource = newValue }
    }

    public init(
        version: Int = 4,
        refreshIntervalSeconds: Int = 60,
        startOnBoot: Bool = false,
        command: String = "codex",
        preferredProvider: PreferredProvider = .appServer,
        menuBarDisplay: MenuBarDisplay = .summary,
        automaticallyChecksForUpdates: Bool = true,
        activeProvider: ProviderId = .codex,
        codex: CodexProviderConfig? = nil,
        antigravity: GeminiProviderConfig = GeminiProviderConfig(),
        quotaNotification: QuotaNotificationConfig = QuotaNotificationConfig()
    ) {
        self.version = version
        self.refreshIntervalSeconds = refreshIntervalSeconds
        self.startOnBoot = startOnBoot
        self.menuBarDisplay = menuBarDisplay == .iconOnly ? .iconOnly : .summary
        self.automaticallyChecksForUpdates = automaticallyChecksForUpdates
        self.activeProvider = activeProvider
        self.codex = codex ?? CodexProviderConfig(
            enabled: true,
            command: command,
            preferredSource: preferredProvider
        )
        self.antigravity = antigravity
        self.quotaNotification = quotaNotification
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let refresh = try container.decodeIfPresent(Int.self, forKey: .refreshIntervalSeconds) ?? 60
        let boot = try container.decodeIfPresent(Bool.self, forKey: .startOnBoot) ?? false
        let display = try container.decodeIfPresent(MenuBarDisplay.self, forKey: .menuBarDisplay) ?? .summary
        let autoUpdate = try container.decodeIfPresent(Bool.self, forKey: .automaticallyChecksForUpdates) ?? true
        let active = try container.decodeIfPresent(ProviderId.self, forKey: .activeProvider) ?? .codex

        var codexConfig = try container.decodeIfPresent(CodexProviderConfig.self, forKey: .codex)
            ?? CodexProviderConfig()
        if let legacyCommand = try container.decodeIfPresent(String.self, forKey: .command)?
            .trimmingCharacters(in: .whitespacesAndNewlines),
           !legacyCommand.isEmpty {
            codexConfig.command = legacyCommand
        }
        if let legacyProvider = try container.decodeIfPresent(PreferredProvider.self, forKey: .preferredProvider) {
            codexConfig.preferredSource = legacyProvider
        }
        let antigravityConfig = try container.decodeIfPresent(GeminiProviderConfig.self, forKey: .antigravity)
            ?? container.decodeIfPresent(GeminiProviderConfig.self, forKey: .gemini)
            ?? GeminiProviderConfig()
        var notificationConfig = try container.decodeIfPresent(QuotaNotificationConfig.self, forKey: .quotaNotification)
            ?? QuotaNotificationConfig()
        notificationConfig.fiveHourThreshold = min(99, max(0, notificationConfig.fiveHourThreshold))
        notificationConfig.sevenDayThreshold = min(99, max(0, notificationConfig.sevenDayThreshold))

        self.version = 4
        self.refreshIntervalSeconds = min(3600, max(30, refresh))
        self.startOnBoot = boot
        self.menuBarDisplay = display == .iconOnly ? .iconOnly : .summary
        self.automaticallyChecksForUpdates = autoUpdate
        self.codex = codexConfig
        self.antigravity = antigravityConfig
        self.quotaNotification = notificationConfig
        self.activeProvider = active
        normalizeActiveProvider()
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(4, forKey: .version)
        try container.encode(refreshIntervalSeconds, forKey: .refreshIntervalSeconds)
        try container.encode(startOnBoot, forKey: .startOnBoot)
        try container.encode(menuBarDisplay, forKey: .menuBarDisplay)
        try container.encode(automaticallyChecksForUpdates, forKey: .automaticallyChecksForUpdates)
        try container.encode(activeProvider, forKey: .activeProvider)
        try container.encode(codex, forKey: .codex)
        try container.encode(antigravity, forKey: .antigravity)
        try container.encode(quotaNotification, forKey: .quotaNotification)
    }

    public var enabledProviders: [ProviderId] {
        ProviderId.allCases.filter { isEnabled($0) }
    }

    public func isEnabled(_ provider: ProviderId) -> Bool {
        switch provider {
        case .codex: codex.enabled
        case .antigravity: antigravity.enabled
        }
    }

    public mutating func normalizeActiveProvider() {
        let enabled = enabledProviders
        if !enabled.isEmpty && !enabled.contains(activeProvider) {
            activeProvider = enabled[0]
        }
    }
}
