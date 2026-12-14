import AppKit
import Combine
import Foundation
import SwiftUI

@MainActor
final class AppModel: ObservableObject {
    enum PanelPage {
        case usage
        case settings
    }

    @Published private(set) var snapshots: [ProviderId: ProviderSnapshot]
    @Published private(set) var config: AppConfig
    @Published private(set) var refreshingProviders: Set<ProviderId> = []
    @Published private(set) var messages: [ProviderId: String] = [:]
    @Published private(set) var notificationMessage = ""
    @Published private(set) var isTestingNotification = false
    @Published var page: PanelPage = .usage

    let updater = UpdaterService()

    private let storage = AppStorage()
    private let usageService = UsageService()
    private var refreshLoops: [ProviderId: Task<Void, Never>] = [:]
    private var failureCounts: [ProviderId: Int] = [:]
    private var notificationStates: [ProviderId: QuotaNotificationState]
    private var hasStarted = false

    init() {
        let loadedConfig = storage.loadConfig()
        config = loadedConfig
        snapshots = storage.loadSnapshots()
        var loadedStates = storage.loadNotificationStates()
        if !loadedConfig.quotaNotification.enabled {
            loadedStates = [:]
        }
        notificationStates = loadedStates
    }

    deinit {
        refreshLoops.values.forEach { $0.cancel() }
    }

    var activeProvider: ProviderId {
        config.activeProvider
    }

    var enabledProviders: [ProviderId] {
        config.enabledProviders
    }

    var snapshot: ProviderSnapshot? {
        snapshots[activeProvider]
    }

    var isRefreshing: Bool {
        !refreshingProviders.isEmpty
    }

    var statusText: String {
        if enabledProviders.isEmpty {
            return "未启用任何监控平台"
        }
        if let message = messages[activeProvider], !message.isEmpty {
            return message
        }
        guard let snapshot else {
            return "正在读取 \(activeProvider.displayName) 用量"
        }
        switch snapshot.status {
        case .ok:
            return "用量状态正常"
        case .notInstalled:
            return "未检测到 \(activeProvider.displayName) CLI 或凭据"
        case .notLoggedIn:
            return "未检测到 \(activeProvider.displayName) 登录状态"
        case .invalidAuth:
            return "\(activeProvider.displayName) 凭据已失效"
        case .requestFailed:
            return "\(activeProvider.displayName) 用量查询失败"
        }
    }

    var menuBarTitle: String {
        MenuBarPresentation.title(
            snapshots: snapshots,
            enabledProviders: enabledProviders,
            mode: config.menuBarDisplay
        )
    }

    var menuBarTooltip: String {
        MenuBarPresentation.tooltip(snapshots: snapshots, enabledProviders: enabledProviders)
    }

    var sourceText: String {
        switch snapshot?.source {
        case .appServer:
            "App Server"
        case .authJSON:
            "AuthJson"
        case .sessionLog:
            "Session Log"
        case .agyCLI:
            "AGY CLI"
        case .oauthAPI:
            "OAuth API"
        case nil:
            "加载中"
        }
    }

    var needsLogin: Bool {
        snapshot?.status == .notLoggedIn
            || snapshot?.status == .invalidAuth
            || snapshot?.status == .notInstalled
    }

    func startIfNeeded() async {
        guard !hasStarted else { return }
        hasStarted = true
        updater.setAutomaticChecks(config.automaticallyChecksForUpdates)
        if config.startOnBoot {
            try? LoginItemService.setEnabled(true)
        }
        syncRefreshLoops(forceRestart: true)
    }

    func selectProvider(_ provider: ProviderId) {
        guard config.isEnabled(provider), config.activeProvider != provider else { return }
        var updated = config
        updated.activeProvider = provider
        applyConfig(updated)
    }

    func refresh() async {
        await withTaskGroup(of: Void.self) { group in
            for provider in enabledProviders {
                group.addTask {
                    await self.refreshProvider(provider)
                }
            }
        }
    }

    func refreshProvider(_ provider: ProviderId) async {
        guard config.isEnabled(provider), !refreshingProviders.contains(provider) else { return }
        refreshingProviders.insert(provider)
        messages[provider] = ""

        let currentConfig = config
        let refreshed = await usageService.refresh(provider: provider, config: currentConfig)
        snapshots[provider] = mergeFailure(provider, refreshed: refreshed, previous: snapshots[provider])
        try? storage.saveSnapshots(snapshots)
        await notifyRecovery(refreshed, provider: provider)
        refreshingProviders.remove(provider)
    }

    func testNotification() async {
        guard !isTestingNotification else { return }
        isTestingNotification = true
        notificationMessage = "正在发送测试通知…"
        let settings = config.quotaNotification
        do {
            try await SynologyChatClient.send(
                config: settings,
                text: SynologyChatClient.testMessage
            )
            if settings == config.quotaNotification {
                notificationMessage = "测试通知已发送"
            }
        } catch {
            if settings == config.quotaNotification {
                notificationMessage = error.localizedDescription
            }
        }
        isTestingNotification = false
    }

    private func notifyRecovery(_ refreshed: ProviderSnapshot, provider: ProviderId) async {
        let settings = config.quotaNotification
        var providerState = notificationStates[provider] ?? QuotaNotificationState()
        let recoveries = providerState.observe(refreshed, config: settings)
        notificationStates[provider] = providerState
        do {
            try storage.saveNotificationStates(notificationStates)
        } catch {
            notificationMessage = "通知状态保存失败"
            return
        }
        guard !recoveries.isEmpty, settings == config.quotaNotification else { return }
        do {
            try await SynologyChatClient.send(
                config: settings,
                text: QuotaRecovery.message(for: recoveries, snapshot: refreshed)
            )
            guard settings == config.quotaNotification else { return }
            var latestState = notificationStates[provider] ?? QuotaNotificationState()
            for recovery in recoveries {
                latestState.acknowledge(recovery.period)
            }
            notificationStates[provider] = latestState
            do {
                try storage.saveNotificationStates(notificationStates)
                notificationMessage = "\(provider.displayName) 额度恢复通知已发送"
            } catch {
                notificationMessage = "通知已发送，但状态保存失败，重启后可能重复提醒"
            }
        } catch {
            if settings == config.quotaNotification {
                notificationMessage = "\(error.localizedDescription)；后续刷新将重试"
            }
        }
    }

    func binding<Value>(for keyPath: WritableKeyPath<AppConfig, Value>) -> Binding<Value> {
        Binding(
            get: { self.config[keyPath: keyPath] },
            set: { value in
                var updated = self.config
                updated[keyPath: keyPath] = value
                self.applyConfig(updated)
            }
        )
    }

    func setStartOnBoot(_ enabled: Bool) {
        do {
            try LoginItemService.setEnabled(enabled)
            var updated = config
            updated.startOnBoot = enabled
            applyConfig(updated)
        } catch {
            messages[activeProvider] = "无法更新登录时启动设置"
        }
    }

    func openActiveLogin() {
        switch activeProvider {
        case .codex:
            guard let executable = CodexCommandResolver.resolve(config.codex.command) else {
                messages[.codex] = "找不到 Codex 命令"
                return
            }
            let process = Process()
            process.executableURL = executable
            process.arguments = ["login"]
            process.standardOutput = FileHandle.nullDevice
            process.standardError = FileHandle.nullDevice
            do {
                try process.run()
                messages[.codex] = "已打开 Codex 登录"
            } catch {
                messages[.codex] = "无法启动 Codex 登录"
            }
        case .antigravity:
            let process = Process()
            if let executable = GeminiCommandResolver.resolve(config.antigravity.command) {
                process.executableURL = URL(fileURLWithPath: "/usr/bin/open")
                process.arguments = ["-a", "Terminal", executable.path]
            } else {
                process.executableURL = URL(fileURLWithPath: "/usr/bin/open")
                process.arguments = ["-a", "Terminal"]
            }
            do {
                try process.run()
                messages[.antigravity] = "已打开终端，请运行 agy 登录"
            } catch {
                messages[.antigravity] = "请在终端运行 agy 登录"
            }
        }
    }

    func openCodexLogin() {
        openActiveLogin()
    }

    func quit() {
        NSApplication.shared.terminate(nil)
    }

    private func applyConfig(_ updatedInput: AppConfig) {
        var updated = updatedInput
        updated.normalizeActiveProvider()
        let previous = config
        if updated.quotaNotification != previous.quotaNotification {
            for provider in ProviderId.allCases {
                var state = notificationStates[provider] ?? QuotaNotificationState()
                state.reconfigure(from: previous.quotaNotification, to: updated.quotaNotification)
                notificationStates[provider] = state
            }
            notificationMessage = ""
            do {
                try storage.saveNotificationStates(notificationStates)
            } catch {
                notificationMessage = "通知状态保存失败"
            }
        }
        config = updated
        do {
            try storage.saveConfig(updated)
            messages[activeProvider] = ""
        } catch {
            messages[activeProvider] = "设置保存失败"
        }
        updater.setAutomaticChecks(updated.automaticallyChecksForUpdates)
        let intervalChanged = updated.refreshIntervalSeconds != previous.refreshIntervalSeconds
        syncRefreshLoops(forceRestart: intervalChanged)
    }

    private func syncRefreshLoops(forceRestart: Bool) {
        for provider in ProviderId.allCases {
            if !config.isEnabled(provider) {
                refreshLoops[provider]?.cancel()
                refreshLoops.removeValue(forKey: provider)
                failureCounts[provider] = 0
                continue
            }

            if forceRestart || refreshLoops[provider] == nil {
                refreshLoops[provider]?.cancel()
                refreshLoops[provider] = Task { [weak self] in
                    guard let self else { return }
                    await self.refreshProvider(provider)
                    while !Task.isCancelled {
                        let failures = self.failureCounts[provider] ?? 0
                        let delay = self.backoffDelay(failures: failures, configured: self.config.refreshIntervalSeconds)
                        try? await Task.sleep(for: .seconds(delay))
                        guard !Task.isCancelled else { return }
                        await self.refreshProvider(provider)
                    }
                }
            }
        }
    }

    private func backoffDelay(failures: Int, configured: Int) -> Int {
        switch failures {
        case 0: max(30, configured)
        case 1: 30
        case 2: 60
        case 3: 120
        default: 300
        }
    }

    private func mergeFailure(
        _ provider: ProviderId,
        refreshed: ProviderSnapshot,
        previous: ProviderSnapshot?
    ) -> ProviderSnapshot {
        guard refreshed.status != .ok else {
            failureCounts[provider] = 0
            return refreshed
        }
        failureCounts[provider] = (failureCounts[provider] ?? 0) + 1
        guard let previous, previous.status == .ok else {
            return refreshed
        }
        messages[provider] = statusMessage(for: provider, status: refreshed.status)
        return previous
    }

    private func statusMessage(for provider: ProviderId, status: SnapshotStatus) -> String {
        let name = provider.displayName
        return switch status {
        case .ok: ""
        case .notInstalled: "未检测到 \(name) CLI"
        case .notLoggedIn: "未检测到 \(name) 登录状态"
        case .invalidAuth: "\(name) 凭据已失效"
        case .requestFailed: "\(name) 刷新失败，显示上次结果"
        }
    }
}
