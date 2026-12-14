import Foundation

public enum GeminiUsageParser {
    private struct ParsedBucket {
        let window: String?
        let bucketID: String?
        let displayName: String?
        let remainingPercent: Double?
        let resetAt: Int64?
    }

    public static func parseQuotaSummary(
        _ value: JSONValue,
        source: SnapshotSource
    ) -> ProviderSnapshot {
        let root = unwrapDataRoot(value)
        let planType = PlanFormatter.format(
            UsageParser.firstString(
                in: root,
                keys: ["tier", "planType", "plan_type", "subscriptionTier", "plan"]
            )
        )

        guard let groups = findGroups(in: root), !groups.isEmpty else {
            return ProviderSnapshot(
                provider: .antigravity,
                source: source,
                status: .requestFailed,
                planType: planType
            )
        }

        let primaryIndex = selectGeminiGroupIndex(in: groups) ?? 0
        var fiveHour: UsageWindow?
        var weekly: UsageWindow?

        if primaryIndex < groups.count {
            for bucket in parseGroupBuckets(groups[primaryIndex]) {
                switch classifyWindow(bucket) {
                case "5h":
                    fiveHour = mergeWindow(fiveHour, buildWindow(name: "5h", duration: 18_000, bucket: bucket))
                case "weekly":
                    weekly = mergeWindow(weekly, buildWindow(name: "weekly", duration: 604_800, bucket: bucket))
                default:
                    break
                }
            }
        }

        var extraItems: [ExtraDetailItem] = []
        for (index, group) in groups.enumerated() where index != primaryIndex {
            let groupName = shortGroupName(
                group["displayName"]?.stringValue
                    ?? group["display_name"]?.stringValue
                    ?? group["name"]?.stringValue
                    ?? "其他模型"
            )
            for bucket in parseGroupBuckets(group) {
                guard let remaining = bucket.remainingPercent else { continue }
                let windowLabel: String
                switch classifyWindow(bucket) {
                case "5h":
                    windowLabel = "5 小时"
                case "weekly":
                    windowLabel = "7 天"
                default:
                    windowLabel = bucket.displayName ?? "配额"
                }
                let subtitle: String
                if let resetAt = bucket.resetAt, resetAt > 0 {
                    subtitle = "重置 \(formatLocalReset(resetAt))"
                } else {
                    subtitle = "待激活"
                }
                extraItems.append(
                    ExtraDetailItem(
                        title: "\(groupName) · \(windowLabel)",
                        subtitle: subtitle,
                        status: "剩 \(Int(min(100, max(0, remaining)).rounded()))%",
                        available: remaining > 15
                    )
                )
            }
        }

        let status: SnapshotStatus = (fiveHour == nil && weekly == nil) ? .requestFailed : .ok
        return ProviderSnapshot(
            provider: .antigravity,
            source: source,
            status: status,
            planType: planType,
            primaryWindow: fiveHour,
            primaryWindowUnlimited: false,
            secondaryWindow: weekly,
            extraSectionTitle: extraItems.isEmpty ? nil : "其他模型组额度",
            extraItems: extraItems
        )
    }

    private static func unwrapDataRoot(_ value: JSONValue) -> JSONValue {
        if let commandData = value["command"]?["data"], commandData != .null {
            return commandData
        }
        if let result = value["result"], result != .null {
            return result
        }
        if let data = value["data"], data != .null {
            return data
        }
        return value
    }

    private static func findGroups(in value: JSONValue) -> [JSONValue]? {
        value["groups"]?.arrayValue ?? value["quotaSummary"]?["groups"]?.arrayValue
    }

    private static func selectGeminiGroupIndex(in groups: [JSONValue]) -> Int? {
        groups.firstIndex { group in
            let name = (group["displayName"]?.stringValue
                ?? group["display_name"]?.stringValue
                ?? group["name"]?.stringValue
                ?? "").lowercased()
            let bucketMatch = (group["buckets"]?.arrayValue ?? []).contains { bucket in
                let id = (bucket["bucketId"]?.stringValue
                    ?? bucket["bucket_id"]?.stringValue
                    ?? bucket["id"]?.stringValue
                    ?? "").lowercased()
                return id.contains("gemini")
            }
            return name.contains("gemini") || bucketMatch
        }
    }

    private static func parseGroupBuckets(_ group: JSONValue) -> [ParsedBucket] {
        (group["buckets"]?.arrayValue ?? []).map { item in
            let fraction = firstDouble(in: item, keys: ["remainingFraction", "remaining_fraction"])
                .map(normalizeFraction)
            let directPercent = firstDouble(in: item, keys: ["remainingPercent", "remaining_percent"])
                .map { min(100, max(0, $0)) }
            return ParsedBucket(
                window: firstString(in: item, keys: ["window", "windowType", "window_type"]),
                bucketID: firstString(in: item, keys: ["bucketId", "bucket_id", "id"]),
                displayName: firstString(in: item, keys: ["displayName", "display_name", "name"]),
                remainingPercent: fraction ?? directPercent,
                resetAt: firstTimestamp(in: item, keys: ["resetTime", "reset_time", "resetAt", "resetsAt"])
            )
        }
    }

    private static func classifyWindow(_ bucket: ParsedBucket) -> String? {
        for raw in [bucket.window, bucket.bucketID, bucket.displayName].compactMap({ $0 }) {
            let lower = raw.lowercased()
            if lower == "5h" || lower.contains("5h") || lower.contains("five_hour")
                || lower.contains("five hour") || lower.contains("five-hour") {
                return "5h"
            }
            if lower == "weekly" || lower == "7d" || lower.contains("weekly")
                || lower.contains("7d") || lower.contains("week") {
                return "weekly"
            }
        }
        return nil
    }

    private static func buildWindow(name: String, duration: Int64, bucket: ParsedBucket) -> UsageWindow {
        let remaining = bucket.remainingPercent.map { min(100, max(0, $0)) }
        let used = remaining.map { min(100, max(0, 100 - $0)) }
        return UsageWindow(
            name: name,
            usedPercent: used,
            remainingPercent: remaining,
            resetAt: bucket.resetAt.flatMap { $0 > 0 ? $0 : nil },
            windowDurationSeconds: duration
        )
    }

    private static func mergeWindow(_ current: UsageWindow?, _ candidate: UsageWindow) -> UsageWindow {
        guard let current else { return candidate }
        switch (current.remainingPercent, candidate.remainingPercent) {
        case let (.some(a), .some(b)):
            return b < a ? candidate : current
        case (.none, .some):
            return candidate
        default:
            return current
        }
    }

    private static func shortGroupName(_ name: String) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.caseInsensitiveCompare("Claude and GPT models") == .orderedSame {
            return "Claude & GPT"
        }
        return trimmed
    }

    private static func formatLocalReset(_ timestamp: Int64) -> String {
        Date(timeIntervalSince1970: TimeInterval(timestamp)).formatted(
            .dateTime.month(.twoDigits).day(.twoDigits).hour(.twoDigits(amPM: .omitted)).minute()
        )
    }

    private static func normalizeFraction(_ value: Double) -> Double {
        if (0 ... 1).contains(value) {
            return min(100, max(0, value * 100))
        }
        return min(100, max(0, value))
    }

    private static func firstString(in value: JSONValue, keys: [String]) -> String? {
        for key in keys {
            if let text = value[key]?.stringValue {
                return text
            }
        }
        return nil
    }

    private static func firstDouble(in value: JSONValue, keys: [String]) -> Double? {
        for key in keys {
            if let number = value[key]?.doubleValue {
                return number
            }
        }
        return nil
    }

    private static func firstTimestamp(in value: JSONValue, keys: [String]) -> Int64? {
        for key in keys {
            if let number = value[key]?.doubleValue {
                let seconds = abs(number) >= 100_000_000_000 ? number / 1_000 : number
                return Int64(seconds)
            }
            if let text = value[key]?.stringValue?.trimmingCharacters(in: .whitespacesAndNewlines),
               !text.isEmpty {
                if let numeric = Int64(text) {
                    return numeric > 10_000_000_000 ? numeric / 1_000 : numeric
                }
                let formatter = ISO8601DateFormatter()
                formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
                let fractional = formatter.date(from: text)
                formatter.formatOptions = [.withInternetDateTime]
                if let date = fractional ?? formatter.date(from: text) {
                    return Int64(date.timeIntervalSince1970)
                }
            }
        }
        return nil
    }
}
