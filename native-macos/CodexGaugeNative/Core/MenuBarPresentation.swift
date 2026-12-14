import Foundation

public enum MenuBarPresentation {
    public static func title(
        snapshots: [ProviderId: ProviderSnapshot],
        enabledProviders: [ProviderId],
        mode: MenuBarDisplay
    ) -> String {
        guard mode != .iconOnly, !enabledProviders.isEmpty else { return "" }
        return enabledProviders
            .map { provider in
                let value = percent(snapshots[provider]?.bottleneckRemainingPercent)
                return "\(provider.shortLabel) \(value)"
            }
            .joined(separator: " · ")
    }

    public static func tooltip(
        snapshots: [ProviderId: ProviderSnapshot],
        enabledProviders: [ProviderId]
    ) -> String {
        guard !enabledProviders.isEmpty else {
            return "AI Gauge\n未启用监控平台"
        }
        var lines = ["AI Gauge"]
        for provider in enabledProviders {
            guard let snapshot = snapshots[provider] else {
                lines.append("\(provider.displayName): 正在读取")
                continue
            }
            guard snapshot.hasCompleteUsage else {
                lines.append("\(provider.displayName): \(statusSummary(provider: provider, status: snapshot.status))")
                continue
            }
            let fivePart: String
            if snapshot.primaryWindowUnlimited {
                fivePart = "5h 无限"
            } else {
                fivePart = "5h \(percent(snapshot.primaryWindow?.remainingPercent)) (\(resetText(provider: provider, window: snapshot.primaryWindow)))"
            }
            let sevenPart = "7d \(percent(snapshot.secondaryWindow?.remainingPercent)) (\(resetText(provider: provider, window: snapshot.secondaryWindow)))"
            let plan = PlanFormatter.format(snapshot.planType).map { " [\($0)]" } ?? ""
            lines.append("\(provider.displayName)\(plan): \(fivePart) · \(sevenPart)")
        }
        return lines.joined(separator: "\n")
    }

    public static func title(
        snapshot: CodexUsageSnapshot?,
        mode: MenuBarDisplay
    ) -> String {
        guard mode != .iconOnly else { return "" }

        if snapshot?.primaryWindowUnlimited == true {
            return "7d \(percent(snapshot?.secondaryWindow?.remainingPercent))"
        }

        let fiveHour = "5h \(percent(snapshot?.primaryWindow?.remainingPercent))"
        let weekly = "7d \(percent(snapshot?.secondaryWindow?.remainingPercent))"
        return "\(fiveHour) · \(weekly)"
    }

    private static func percent(_ value: Double?) -> String {
        value.map { "\(Int($0.rounded()))%" } ?? "--"
    }

    private static func resetText(provider: ProviderId, window: UsageWindow?) -> String {
        guard let window else { return "未知" }
        if let resetAt = window.resetAt, resetAt > 0 {
            let date = Date(timeIntervalSince1970: TimeInterval(resetAt))
            return date.formatted(.dateTime.month(.twoDigits).day(.twoDigits).hour(.twoDigits(amPM: .omitted)).minute())
        }
        if provider == .antigravity, let remaining = window.remainingPercent, abs(remaining - 100) < 0.01 {
            return "待激活"
        }
        return "未知"
    }

    private static func statusSummary(provider: ProviderId, status: SnapshotStatus) -> String {
        switch status {
        case .ok: "正常"
        case .notInstalled: "未检测到 \(provider.displayName) CLI"
        case .notLoggedIn: "未登录"
        case .invalidAuth: "凭据已失效"
        case .requestFailed: "查询失败"
        }
    }
}
