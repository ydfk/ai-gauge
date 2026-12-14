import SwiftUI

struct UsageCard: View {
    let title: String
    let subtitle: String
    let remainingText: String
    let usedText: String
    let resetText: String
    let remaining: Float
    let level: FfiRemainingLevel
    let unlimited: Bool

    private var accent: Color {
        level.color
    }

    private var formattedResetText: String {
        if unlimited || resetText == "待激活" {
            return resetText
        }
        return "重置 \(resetText)"
    }

    var body: some View {
        VStack(spacing: 6) {
            HStack(alignment: .firstTextBaseline) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.system(size: 14, weight: .semibold))
                    Text(subtitle)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Text(remainingText)
                    .font(.system(size: 21, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                    .foregroundStyle(accent)
            }

            Gauge(value: Double(remaining), in: 0 ... 100) {}
                .gaugeStyle(.accessoryLinearCapacity)
                .tint(accent)
                .accessibilityLabel("\(title)剩余额度")
                .accessibilityValue(remainingText)

            HStack {
                Text(usedText)
                Spacer()
                Text(formattedResetText)
            }
            .font(.caption2)
            .foregroundStyle(.secondary)
        }
        .padding(10)
        .gaugeGlass(cornerRadius: 14, tint: accent.opacity(0.10))
    }
}

extension FfiRemainingLevel {
    var color: Color {
        switch self {
        case .unknown:
            .secondary
        case .empty:
            Color(red: 1.00, green: 0.33, blue: 0.43)
        case .critical:
            Color(red: 1.00, green: 0.48, blue: 0.51)
        case .low:
            Color(red: 1.00, green: 0.62, blue: 0.37)
        case .mid:
            Color(red: 1.00, green: 0.77, blue: 0.42)
        case .good:
            Color(red: 0.71, green: 0.93, blue: 0.46)
        case .full:
            Color(red: 0.45, green: 0.89, blue: 0.79)
        }
    }
}
