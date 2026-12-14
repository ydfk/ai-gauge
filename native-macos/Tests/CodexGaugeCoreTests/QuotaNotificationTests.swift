@testable import CodexGaugeCore
import Foundation
import Testing

private func notificationSnapshot(
    five: Double?, seven: Double?, status: SnapshotStatus = .ok, unlimited: Bool = false
) -> CodexUsageSnapshot {
    func window(_ value: Double?, _ name: String) -> UsageWindow? {
        value.map { UsageWindow(name: name, usedPercent: nil, remainingPercent: $0, resetAt: nil, windowDurationSeconds: nil) }
    }
    return CodexUsageSnapshot(
        source: .appServer, status: status, primaryWindow: window(five, "5h"),
        primaryWindowUnlimited: unlimited, secondaryWindow: window(seven, "weekly")
    )
}

private func enabledNotifications() -> QuotaNotificationConfig {
    var config = QuotaNotificationConfig()
    config.enabled = true
    return config
}

@Test("旧配置保留原设置，通知默认关闭且阈值为 3%")
func notificationConfigMigration() throws {
    let config = try JSONDecoder().decode(AppConfig.self, from: Data("""
    {"command":"/custom/codex","refreshIntervalSeconds":120,"startOnBoot":true,
     "preferredProvider":"api","menuBarDisplay":"iconOnly","automaticallyChecksForUpdates":false}
    """.utf8))
    #expect(config.command == "/custom/codex")
    #expect(config.startOnBoot)
    #expect(config.refreshIntervalSeconds == 120)
    #expect(!config.quotaNotification.enabled)
    #expect(config.quotaNotification.fiveHourThreshold == 3)
    #expect(config.quotaNotification.sevenDayThreshold == 3)
}

@Test("5h 与 7d 独立等待，成功后不重复通知")
func independentNotificationWindows() {
    let config = enabledNotifications()
    var state = QuotaNotificationState()
    #expect(state.observe(notificationSnapshot(five: 100, seven: 100), config: config).isEmpty)
    #expect(state.observe(notificationSnapshot(five: 3, seven: 2), config: config).isEmpty)
    let five = state.observe(notificationSnapshot(five: 90, seven: 2), config: config)
    #expect(five.map(\.period) == [.fiveHour])
    let fiveMessage = QuotaRecovery.message(for: five, snapshot: notificationSnapshot(five: 90, seven: 2))
    #expect(fiveMessage.contains("⏱️ 5h · 剩余 90.0%"))
    #expect(fiveMessage.contains("📅 7d · 剩余 2.0%"))
    state.acknowledge(.fiveHour)
    #expect(state.observe(notificationSnapshot(five: 90, seven: 2), config: config).isEmpty)
    let seven = state.observe(notificationSnapshot(five: 90, seven: 80), config: config)
    #expect(seven.map(\.period) == [.sevenDay])
    let sevenMessage = QuotaRecovery.message(for: seven, snapshot: notificationSnapshot(five: 90, seven: 80))
    #expect(sevenMessage.contains("📅 7d · 剩余 80.0%"))
    state.acknowledge(.sevenDay)
    #expect(state.observe(notificationSnapshot(five: 90, seven: 80), config: config).isEmpty)
}

@Test("边界、未知值、失败及无限额度不会误报")
func notificationIgnoresInvalidValues() {
    let config = enabledNotifications()
    var state = QuotaNotificationState()
    _ = state.observe(notificationSnapshot(five: 0, seven: 3), config: config)
    for snapshot in [
        notificationSnapshot(five: 3, seven: 3),
        notificationSnapshot(five: nil, seven: nil),
        notificationSnapshot(five: .nan, seven: 101),
        notificationSnapshot(five: 100, seven: 100, status: .requestFailed),
    ] {
        #expect(state.observe(snapshot, config: config).isEmpty)
    }
    let events = state.observe(notificationSnapshot(five: nil, seven: 90, unlimited: true), config: config)
    #expect(events.map(\.period) == [.sevenDay])
    #expect(!state.fiveHourArmed)
}

@Test("失败保留等待状态，重启后可重试，关闭时清空")
func notificationRetryAndRestart() throws {
    var config = enabledNotifications()
    var state = QuotaNotificationState()
    _ = state.observe(notificationSnapshot(five: 1, seven: 100), config: config)
    state = try JSONDecoder().decode(QuotaNotificationState.self, from: JSONEncoder().encode(state))
    for _ in 0..<2 {
        #expect(state.observe(notificationSnapshot(five: 100, seven: 100), config: config).count == 1)
    }
    config.enabled = false
    #expect(state.observe(notificationSnapshot(five: 100, seven: 100), config: config).isEmpty)
    #expect(!state.fiveHourArmed)
}

@Test("两个窗口使用各自的阈值")
func customNotificationThresholds() {
    var config = enabledNotifications()
    config.fiveHourThreshold = 0
    config.sevenDayThreshold = 10
    var state = QuotaNotificationState()
    _ = state.observe(notificationSnapshot(five: 1, seven: 10), config: config)
    #expect(!state.fiveHourArmed)
    #expect(state.sevenDayArmed)
    #expect(state.observe(notificationSnapshot(five: 100, seven: 11), config: config).map(\.period) == [.sevenDay])
}

@Test("周额度恢复时，5h 无限额不显示为 0% 或 100%")
func recoveryMessageWithUnlimitedFiveHour() {
    let config = enabledNotifications()
    var state = QuotaNotificationState()
    _ = state.observe(notificationSnapshot(five: 2, seven: 1), config: config)
    let current = notificationSnapshot(five: nil, seven: 90, unlimited: true)
    let recoveries = state.observe(current, config: config)
    #expect(recoveries.map(\.period) == [.sevenDay])
    #expect(!state.fiveHourArmed)
    #expect(QuotaRecovery.message(for: recoveries, snapshot: current) == """
    ✅ Codex 7d 额度恢复
    ⏱️ 5h · 无限额
    📅 7d · 剩余 90.0%
    """)
}

@Test("同时恢复合并展示，未知额度不伪装为无限额或零")
func recoveryMessageWithBothWindowsAndUnknownValues() {
    let config = enabledNotifications()
    var state = QuotaNotificationState()
    _ = state.observe(notificationSnapshot(five: 1, seven: 1), config: config)
    let current = notificationSnapshot(five: 80, seven: 90)
    let recoveries = state.observe(current, config: config)
    #expect(recoveries.map(\.period) == [.fiveHour, .sevenDay])
    #expect(QuotaRecovery.message(for: recoveries, snapshot: current).contains("Codex 5h / 7d 额度恢复"))
    let unknownValues: [Double?] = [nil, .nan, -1, 101]
    for value in unknownValues {
        let unknownSeven = notificationSnapshot(five: 80, seven: value)
        #expect(QuotaRecovery.message(for: recoveries, snapshot: unknownSeven).contains("📅 7d · 未知"))
        let unknownFive = notificationSnapshot(five: value, seven: 90)
        #expect(QuotaRecovery.message(for: recoveries, snapshot: unknownFive).contains("⏱️ 5h · 未知"))
    }
    #expect(state.observe(current, config: config).count == 2)
    for recovery in recoveries { state.acknowledge(recovery.period) }
    #expect(state.observe(current, config: config).isEmpty)
}

@Test("ChatBot 请求使用表单 payload、数字用户 ID 并保留 Token 编码")
func chatBotRequestEncoding() throws {
    var config = enabledNotifications()
    config.botURL = "http://127.0.0.1:20080/webapi/entry.cgi?api=SYNO.Chat.External&method=chatbot&version=2&token=%22a%2Bb%26c%22"
    config.userID = "5"
    let request = try SynologyChatClient.request(config: config, text: "✅ 5h 恢复 & + 100%")
    #expect(request.httpMethod == "POST")
    #expect(request.url?.absoluteString == config.botURL)
    let body = String(decoding: try #require(request.httpBody), as: UTF8.self)
    let payload = try #require(String(body.dropFirst("payload=".count)).removingPercentEncoding)
    let json = try #require(JSONSerialization.jsonObject(with: Data(payload.utf8)) as? [String: Any])
    #expect(json["text"] as? String == "✅ 5h 恢复 & + 100%")
    #expect(json["user_ids"] as? [Int] == [5])
    config.userID = "username"
    #expect(throws: ChatNotificationError.self) { try SynologyChatClient.request(config: config, text: "test") }
    config.userID = "5"
    config.botURL = "file:///tmp/test"
    #expect(throws: ChatNotificationError.self) { try SynologyChatClient.request(config: config, text: "test") }
}

@Test("修改一个窗口的阈值不清除另一窗口的等待状态")
func notificationThresholdReconfiguration() {
    let previous = enabledNotifications()
    var current = previous
    var state = QuotaNotificationState()
    _ = state.observe(notificationSnapshot(five: 2, seven: 2), config: previous)
    current.fiveHourThreshold = 5
    state.reconfigure(from: previous, to: current)
    #expect(!state.fiveHourArmed)
    #expect(state.sevenDayArmed)
    #expect(state.observe(notificationSnapshot(five: 100, seven: 100), config: current).map(\.period) == [.sevenDay])
    var recipientChange = current
    recipientChange.userID = "6"
    state.reconfigure(from: current, to: recipientChange)
    #expect(!state.fiveHourArmed && !state.sevenDayArmed)
}

private final class ChatResponseProtocol: URLProtocol, @unchecked Sendable {
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        let path = request.url!.path
        if path == "/network-error" {
            client?.urlProtocol(self, didFailWithError: URLError(.timedOut))
            return
        }
        let status = path == "/http-error" ? 500 : (path == "/redirect" ? 302 : 200)
        let response = HTTPURLResponse(url: request.url!, statusCode: status, httpVersion: nil, headerFields: nil)!
        let body = path == "/success" ? "{\"success\":true}" : (path == "/bad-json" ? "bad" : "{\"success\":false}")
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Data(body.utf8))
        client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() {}
}

@Test("ChatBot 必须确认成功，HTTP 错误、业务错误、无效响应和网络错误均保留失败")
func chatBotResponseHandling() async throws {
    let sessionConfig = URLSessionConfiguration.ephemeral
    sessionConfig.protocolClasses = [ChatResponseProtocol.self]
    let session = URLSession(configuration: sessionConfig)
    defer { session.invalidateAndCancel() }
    var config = enabledNotifications()
    config.userID = "5"
    for path in ["success", "http-error", "rejected", "bad-json", "network-error", "redirect"] {
        config.botURL = "http://localhost/\(path)?api=SYNO.Chat.External&method=chatbot&version=2&token=secret-token"
        do {
            try await SynologyChatClient.send(config: config, text: "test", session: session)
            #expect(path == "success")
        } catch {
            #expect(path != "success")
            #expect(error is ChatNotificationError)
            #expect(!error.localizedDescription.contains("secret-token"))
        }
    }
}
