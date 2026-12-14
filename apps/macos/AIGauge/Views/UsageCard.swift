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
        if unlimited || resetText == "暂未消耗" {
            return resetText
        }
        return "重置 \(resetText)"
    }

    private var progressValue: Double {
        if unlimited {
            return 1.0
        }
        if level == .unknown {
            return 0.0
        }
        return min(max(Double(remaining) / 100.0, 0.0), 1.0)
    }

    var body: some View {
        VStack(spacing: 8) {
            HStack(alignment: .firstTextBaseline) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.system(size: 13.5, weight: .semibold))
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

            UsageProgressBar(progress: progressValue, accent: accent)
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
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .gaugeGlass(cornerRadius: 14, tint: accent.opacity(0.09))
    }
}

/// 紧凑胶囊进度条，替代 macOS 上易产生多余留白的原生 Gauge
struct UsageProgressBar: View {
    let progress: Double
    let accent: Color
    var height: CGFloat = 6

    private var clampedProgress: Double {
        min(max(progress, 0.0), 1.0)
    }

    var body: some View {
        GeometryReader { proxy in
            ZStack(alignment: .leading) {
                Capsule(style: .continuous)
                    .fill(Color.primary.opacity(0.10))

                if clampedProgress > 0 {
                    Capsule(style: .continuous)
                        .fill(accent)
                        .frame(width: max(height, proxy.size.width * clampedProgress))
                }
            }
            .animation(.easeOut(duration: 0.25), value: clampedProgress)
        }
        .frame(height: height)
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
