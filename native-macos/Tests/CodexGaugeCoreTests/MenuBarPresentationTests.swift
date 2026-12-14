import CodexGaugeCore
import Foundation
import Testing

@Test("有限 5h 同时显示周额度，兼容旧显示模式")
func showsBothLimitedWindows() {
    for mode in [MenuBarDisplay.fiveHour, .fiveAndSeven] {
        for remaining in [0.0, 9.0, 50.0, 100.0] {
            let snapshot = menuBarSnapshot(five: remaining, weekly: 100)
            #expect(MenuBarPresentation.title(snapshot: snapshot, mode: mode)
                == "5h \(Int(remaining))% · 7d 100%")
        }
    }
}

@Test("缺失额度使用占位且不隐藏另一窗口")
func showsMissingMenuBarValues() {
    for mode in [MenuBarDisplay.fiveHour, .fiveAndSeven] {
        #expect(MenuBarPresentation.title(snapshot: nil, mode: mode) == "5h -- · 7d --")
        #expect(MenuBarPresentation.title(snapshot: menuBarSnapshot(five: 50, weekly: nil), mode: mode)
            == "5h 50% · 7d --")
    }
}

@Test("额度状态切换时菜单栏内容增减，图标模式保持无文字")
func menuBarContentAdaptsToWindowAvailability() {
    let limited = menuBarSnapshot(five: 100, weekly: 90)
    let unlimited = menuBarSnapshot(five: nil, weekly: 90, unlimited: true)
    for mode in [MenuBarDisplay.fiveHour, .fiveAndSeven] {
        let titles = [limited, unlimited, limited].map {
            MenuBarPresentation.title(snapshot: $0, mode: mode)
        }
        #expect(titles == ["5h 100% · 7d 90%", "7d 90%", "5h 100% · 7d 90%"])
    }
    for snapshot in [limited, unlimited] {
        #expect(MenuBarPresentation.title(snapshot: snapshot, mode: .iconOnly).isEmpty)
    }
}

@Test("新配置默认显示双窗口，旧配置迁移不丢失个人设置")
func migratesLegacyMenuBarMode() throws {
    #expect(AppConfig().menuBarDisplay == .summary)
    let original = AppConfig(refreshIntervalSeconds: 300, startOnBoot: true, menuBarDisplay: .fiveHour)
    let data = try JSONEncoder().encode(original)
    let restored = try JSONDecoder().decode(AppConfig.self, from: data)
    #expect(restored.menuBarDisplay == .summary)
    #expect(restored.refreshIntervalSeconds == 300)
    #expect(restored.startOnBoot)
    let icon = try JSONDecoder().decode(MenuBarDisplay.self, from: Data("\"iconOnly\"".utf8))
    #expect(icon == .iconOnly)
}

@Test("多平台精简模式显示各自短板百分比并生成悬停明细")
func multiProviderMenuBarSummaryAndTooltip() throws {
    let codex = menuBarSnapshot(five: 75, weekly: 90)
    let antigravity = CodexUsageSnapshot(
        provider: .antigravity,
        source: .agyCLI,
        status: .ok,
        planType: "Google AI Pro",
        primaryWindow: UsageWindow(
            name: "5h", usedPercent: 22, remainingPercent: 78,
            resetAt: 1900000000, windowDurationSeconds: 18000
        ),
        secondaryWindow: UsageWindow(
            name: "weekly", usedPercent: 8, remainingPercent: 92,
            resetAt: nil, windowDurationSeconds: 604800
        )
    )
    let snapshots: [ProviderId: ProviderSnapshot] = [.codex: codex, .antigravity: antigravity]

    #expect(
        MenuBarPresentation.title(
            snapshots: snapshots,
            enabledProviders: [.codex, .antigravity],
            mode: .summary
        ) == "◎ 75% · ✦ 78%"
    )
    #expect(
        MenuBarPresentation.title(
            snapshots: snapshots,
            enabledProviders: [.antigravity],
            mode: .summary
        ) == "✦ 78%"
    )
    #expect(
        MenuBarPresentation.title(
            snapshots: snapshots,
            enabledProviders: [.codex, .antigravity],
            mode: .iconOnly
        ).isEmpty
    )

    let tip = MenuBarPresentation.tooltip(snapshots: snapshots, enabledProviders: [.codex, .antigravity])
    #expect(tip.contains("Codex"))
    #expect(tip.contains("Antigravity [Pro]"))
    #expect(tip.contains("7d 92%"))

    let legacyConfig = try JSONDecoder().decode(AppConfig.self, from: Data("""
    {"version":4,"activeProvider":"gemini","gemini":{"enabled":false,"command":"custom-agy","preferredSource":"api"}}
    """.utf8))
    #expect(!legacyConfig.antigravity.enabled)
    #expect(legacyConfig.antigravity.command == "custom-agy")
    #expect(legacyConfig.antigravity.preferredSource == .api)
    #expect(legacyConfig.activeProvider == .codex)
}

private func menuBarSnapshot(five: Double?, weekly: Double?, unlimited: Bool = false) -> CodexUsageSnapshot {
    CodexUsageSnapshot(
        source: .appServer,
        status: .ok,
        primaryWindow: five.map {
            UsageWindow(name: "5h", usedPercent: 100 - $0, remainingPercent: $0,
                        resetAt: nil, windowDurationSeconds: 18000)
        },
        primaryWindowUnlimited: unlimited,
        secondaryWindow: weekly.map {
            UsageWindow(name: "weekly", usedPercent: 100 - $0, remainingPercent: $0,
                        resetAt: nil, windowDurationSeconds: 604800)
        }
    )
}
