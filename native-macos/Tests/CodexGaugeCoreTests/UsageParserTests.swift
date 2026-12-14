import CodexGaugeCore
import Foundation
import Testing

@Test("解析 App Server 的 5h 与周额度")
func parsesAppServerWindows() throws {
    let value = try decode(
        """
        {
          "result": {
            "rateLimitsByLimitId": {
              "short": { "usedPercent": 42, "windowDurationMins": 300, "resetsAt": 1900000000 },
              "week": { "usedPercent": 17, "windowDurationMins": 10080, "resetsAt": 1900000000 }
            }
          }
        }
        """
    )

    let snapshot = UsageParser.parseAppServer(account: nil, rateLimits: value)

    #expect(snapshot.primaryWindow?.usedPercent == 42)
    #expect(snapshot.primaryWindow?.remainingPercent == 58)
    #expect(snapshot.secondaryWindow?.usedPercent == 17)
}

@Test("成功查询但缺少 5h 时识别为无限")
func marksMissingFiveHourAsUnlimited() throws {
    let value = try decode(
        """
        {
          "rateLimits": [
            { "usedPercent": 12, "windowDurationMins": 10080, "resetsAt": 1900000000 }
          ]
        }
        """
    )

    let snapshot = UsageParser.parseAppServer(account: nil, rateLimits: value)

    #expect(snapshot.status == .ok)
    #expect(snapshot.primaryWindowUnlimited)
}

@Test("5h 无限时菜单栏回退显示 7d")
func fallsBackToWeeklyMenuBarTitle() throws {
    let value = try decode(
        """
        {
          "rateLimits": [
            { "usedPercent": 42, "windowDurationMins": 10080, "resetsAt": 1900000000 }
          ]
        }
        """
    )
    let snapshot = UsageParser.parseAppServer(account: nil, rateLimits: value)

    #expect(MenuBarPresentation.title(snapshot: snapshot, mode: .fiveHour) == "7d 58%")
    #expect(MenuBarPresentation.title(snapshot: snapshot, mode: .fiveAndSeven) == "7d 58%")
}

@Test("5h 无限但 7d 缺失时保留周额度占位")
func showsUnknownWeeklyWhenUnavailable() {
    let snapshot = CodexUsageSnapshot(
        source: .appServer,
        status: .ok,
        primaryWindowUnlimited: true
    )

    #expect(MenuBarPresentation.title(snapshot: snapshot, mode: .fiveHour) == "7d --")
}

@Test("可用重置次数优先使用接口汇总")
func prefersAggregateResetCount() {
    let credits = UsageCredits(
        remaining: nil,
        availableCount: 3,
        resetCredits: 3,
        resetAt: nil,
        items: [
            ResetCreditItem(status: "available", title: "Full reset", grantedAt: nil, expiresAt: nil),
            ResetCreditItem(status: "consumed", title: "Full reset", grantedAt: nil, expiresAt: nil),
        ]
    )

    #expect(credits.availableResetCount == 3)
}

@Test("缺少接口汇总时回退统计可用明细")
func fallsBackToAvailableItems() {
    let credits = UsageCredits(
        remaining: nil,
        availableCount: nil,
        resetCredits: nil,
        resetAt: nil,
        items: [
            ResetCreditItem(status: "available", title: "Full reset", grantedAt: nil, expiresAt: nil),
            ResetCreditItem(status: "consumed", title: "Full reset", grantedAt: nil, expiresAt: nil),
        ]
    )

    #expect(credits.availableResetCount == 1)
}

@Test("相同内容的两张重置券都保留")
func preservesDuplicateCreditItems() throws {
    let value = try decode(
        """
        {
          "available_count": 2,
          "credits": [
            { "title": "Full reset", "status": "available" },
            { "title": "Full reset", "status": "available" }
          ]
        }
        """
    )

    #expect(UsageParser.parseResetCredits(value)?.items.count == 2)
}

@Test("剩余百分比沿用旧版六档状态")
func classifiesRemainingStatus() {
    #expect(RemainingStatus(remainingPercent: nil) == .unknown)
    #expect(RemainingStatus(remainingPercent: 5) == .empty)
    #expect(RemainingStatus(remainingPercent: 15) == .critical)
    #expect(RemainingStatus(remainingPercent: 30) == .low)
    #expect(RemainingStatus(remainingPercent: 50) == .mid)
    #expect(RemainingStatus(remainingPercent: 70) == .good)
    #expect(RemainingStatus(remainingPercent: 71) == .full)
}

@Test("解析 AuthJson API 的百分比与重置券")
func parsesWhamUsageAndCredits() throws {
    let value = try decode(
        """
        {
          "result": {
            "planType": "plus",
            "limits": [
              {
                "limit_window_seconds": 18000,
                "remaining_percent": 75,
                "reset_at": 1900000000
              },
              {
                "limit_window_seconds": 604800,
                "used_percent": 30,
                "reset_at": 1900000000
              }
            ],
            "rateLimitResetCredits": {
              "availableCount": 2,
              "items": [
                { "title": "Full reset", "status": "available" }
              ]
            }
          }
        }
        """
    )

    let snapshot = UsageParser.parseWhamUsage(value)

    #expect(snapshot.primaryWindow?.remainingPercent == 75)
    #expect(snapshot.primaryWindow?.usedPercent == 25)
    #expect(snapshot.secondaryWindow?.remainingPercent == 70)
    #expect(snapshot.credits?.availableCount == 2)
}

@Test("解析 Gemini (Antigravity) agy usage --json 响应与未激活占位时间")
func parsesGeminiQuotaSummary() throws {
    let value = try decode(
        """
        {
          "command": {
            "data": {
              "tier": "Google AI Pro",
              "groups": [
                {
                  "displayName": "Gemini Models",
                  "buckets": [
                    {
                      "bucketId": "gemini-5h",
                      "window": "5h",
                      "resetTime": "2026-12-14T18:00:00Z",
                      "remaining_fraction": 0.78
                    },
                    {
                      "bucketId": "gemini-weekly",
                      "window": "weekly",
                      "resetTime": "2026-12-21T00:00:00Z",
                      "remaining_fraction": 0.92
                    }
                  ]
                },
                {
                  "displayName": "Claude and GPT models",
                  "buckets": [
                    {
                      "bucketId": "3p-5h",
                      "window": "5h",
                      "resetTime": "1970-01-01T00:00:00Z",
                      "remaining_fraction": 1.0
                    }
                  ]
                }
              ]
            }
          }
        }
        """
    )

    let snapshot = GeminiUsageParser.parseQuotaSummary(value, source: .agyCLI)

    #expect(snapshot.provider == .antigravity)
    #expect(snapshot.status == .ok)
    #expect(snapshot.planType == "Pro")
    #expect(snapshot.primaryWindow?.remainingPercent == 78)
    #expect(snapshot.secondaryWindow?.remainingPercent == 92)
    #expect(snapshot.extraItems.count == 1)
    #expect(snapshot.extraItems[0].title == "Claude & GPT · 5 小时")
    #expect(snapshot.extraItems[0].subtitle == "待激活")
    #expect(snapshot.extraItems[0].status == "剩 100%")
}

@Test("解析 Antigravity loadCodeAssist 订阅计划层级")
func parsesAntigravityPlanTiers() throws {
    let pro = try decode("""
    {"currentTier":{"id":"free-tier","name":"Free"},"paidTier":{"id":"g1-pro-tier","name":"Google AI Pro"}}
    """)
    #expect(GeminiOAuthClient.parsePlanTier(pro) == "Pro")
    #expect(GeminiOAuthClient.parsePlanTier(try decode(#"{"paidTier":{"id":"g1-ultra-tier"}}"#)) == "Ultra")
    #expect(GeminiOAuthClient.parsePlanTier(try decode(#"{"currentTier":{"id":"g1-plus-tier"}}"#)) == "Plus")
    #expect(GeminiOAuthClient.parsePlanTier(try decode(#"{"currentTier":{"id":"free-tier"}}"#)) == "Free")
}

private func decode(_ text: String) throws -> JSONValue {
    try JSONDecoder().decode(JSONValue.self, from: Data(text.utf8))
}
