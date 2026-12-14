import Foundation

public struct QuotaNotificationConfig: Codable, Equatable, Sendable {
    public var enabled = false
    public var botURL = ""
    public var userID = ""
    public var fiveHourThreshold = 3
    public var sevenDayThreshold = 3

    public init() {}
}

public enum QuotaPeriod: String, Codable, Sendable {
    case fiveHour = "5h"
    case sevenDay = "7d"
}

public struct QuotaRecovery: Equatable, Sendable {
    public let period: QuotaPeriod

    public static func message(for recoveries: [Self], snapshot: CodexUsageSnapshot) -> String {
        let periods = recoveries.map { $0.period.rawValue }.joined(separator: " / ")
        let fiveHour = snapshot.primaryWindowUnlimited
            ? "无限额" : remainingText(snapshot.primaryWindow?.remainingPercent)
        return """
        ✅ \(snapshot.provider.displayName) \(periods) 额度恢复
        ⏱️ 5h · \(fiveHour)
        📅 7d · \(remainingText(snapshot.secondaryWindow?.remainingPercent))
        """
    }

    private static func remainingText(_ remaining: Double?) -> String {
        guard let remaining, remaining.isFinite, (0...100).contains(remaining) else { return "未知" }
        return "剩余 \(String(format: "%.1f", locale: Locale(identifier: "en_US_POSIX"), remaining))%"
    }
}

public struct QuotaNotificationState: Codable, Equatable, Sendable {
    public var fiveHourArmed = false
    public var sevenDayArmed = false

    public init() {}

    public mutating func reconfigure(from previous: QuotaNotificationConfig, to current: QuotaNotificationConfig) {
        if previous.enabled != current.enabled || previous.botURL != current.botURL || previous.userID != current.userID {
            self = .init()
            return
        }
        if previous.fiveHourThreshold != current.fiveHourThreshold { fiveHourArmed = false }
        if previous.sevenDayThreshold != current.sevenDayThreshold { sevenDayArmed = false }
    }

    public mutating func observe(
        _ snapshot: CodexUsageSnapshot, config: QuotaNotificationConfig
    ) -> [QuotaRecovery] {
        guard config.enabled else {
            self = .init()
            return []
        }
        // 只接受本次查询的有效数值，不用缓存或重置倒计时推断恢复。
        guard snapshot.status == .ok else { return [] }
        var recoveries: [QuotaRecovery] = []
        if snapshot.primaryWindowUnlimited {
            fiveHourArmed = false
        } else if let event = observeWindow(
            snapshot.primaryWindow, period: .fiveHour,
            threshold: config.fiveHourThreshold, armed: &fiveHourArmed
        ) {
            recoveries.append(event)
        }
        if let event = observeWindow(
            snapshot.secondaryWindow, period: .sevenDay,
            threshold: config.sevenDayThreshold, armed: &sevenDayArmed
        ) {
            recoveries.append(event)
        }
        return recoveries
    }

    public mutating func acknowledge(_ period: QuotaPeriod) {
        switch period {
        case .fiveHour: fiveHourArmed = false
        case .sevenDay: sevenDayArmed = false
        }
    }
}

private func observeWindow(
    _ window: UsageWindow?, period: QuotaPeriod, threshold: Int, armed: inout Bool
) -> QuotaRecovery? {
    guard let remaining = window?.remainingPercent,
          remaining.isFinite, (0...100).contains(remaining) else { return nil }
    if remaining <= Double(min(99, max(0, threshold))) {
        armed = true
        return nil
    }
    return armed ? QuotaRecovery(period: period) : nil
}
