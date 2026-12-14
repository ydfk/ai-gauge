import AppKit
import Combine
import Foundation
import SwiftUI

@MainActor
final class AppViewModel: ObservableObject {
    enum PanelPage {
        case usage
        case settings
    }

    @Published private(set) var vm: FfiDashboardViewModel
    @Published private(set) var config: FfiAppConfig
    @Published private(set) var loginMessage = ""
    @Published private(set) var notificationMessage = ""
    @Published private(set) var isTestingNotification = false
    @Published var page: PanelPage = .usage

    let updater = UpdaterService()

    private let listenerBridge: ListenerBridge
    private let core: GaugeCoreHandle
    private var hasStarted = false

    init() {
        let appVersion = Bundle.main.object(
            forInfoDictionaryKey: "CFBundleShortVersionString"
        ) as? String ?? "0.3.0"

        let bridge = ListenerBridge()
        let handle = GaugeCoreHandle(listener: bridge, appVersion: appVersion)
        let initial = handle.currentState()

        self.listenerBridge = bridge
        self.core = handle
        self.vm = initial.vm
        self.config = initial.config
        bridge.owner = self
    }

    func startIfNeeded() {
        guard !hasStarted else { return }
        hasStarted = true
        updater.setAutomaticChecks(config.automaticallyChecksForUpdates)
        if config.startOnBoot {
            try? LoginItemService.setEnabled(true)
        }
        core.start()
    }

    func refresh() {
        loginMessage = ""
        core.refreshAll()
    }

    func selectProvider(id: String) {
        let provider: FfiProviderId = id == "antigravity" ? .antigravity : .codex
        loginMessage = ""
        core.selectProvider(provider: provider)
        // 立即同步读取最新状态，避免异步回调延迟导致顶部标签点击看似无响应
        let snapshot = core.currentState()
        self.vm = snapshot.vm
        self.config = snapshot.config
    }

    func triggerActiveLogin() {
        core.triggerActiveLogin()
    }

    func sendTestNotification() {
        guard !isTestingNotification else { return }
        isTestingNotification = true
        notificationMessage = "正在发送测试通知…"
        core.sendTestNotification()
    }

    func setStartOnBoot(_ enabled: Bool) {
        do {
            try LoginItemService.setEnabled(enabled)
            var updated = config
            updated.startOnBoot = enabled
            applyConfig(updated)
        } catch {
            loginMessage = "无法更新登录时启动设置"
        }
    }

    func binding<Value>(for keyPath: WritableKeyPath<FfiAppConfig, Value>) -> Binding<Value> {
        Binding(
            get: { self.config[keyPath: keyPath] },
            set: { value in
                var updated = self.config
                updated[keyPath: keyPath] = value
                self.applyConfig(updated)
            }
        )
    }

    func thresholdBinding(for keyPath: WritableKeyPath<FfiNotificationConfig, UInt8>) -> Binding<Int> {
        Binding(
            get: { Int(self.config.quotaNotification[keyPath: keyPath]) },
            set: { value in
                var updated = self.config
                updated.quotaNotification[keyPath: keyPath] = UInt8(clamping: min(99, max(0, value)))
                self.applyConfig(updated)
            }
        )
    }

    func quit() {
        core.stop()
        NSApplication.shared.terminate(nil)
    }

    private func applyConfig(_ updated: FfiAppConfig) {
        config = updated
        updater.setAutomaticChecks(updated.automaticallyChecksForUpdates)
        core.updateConfig(next: updated)
    }

    fileprivate func handleStateChanged(vm: FfiDashboardViewModel, config: FfiAppConfig) {
        self.vm = vm
        self.config = config
    }

    fileprivate func handleFeedback(kind: FfiFeedbackKind, message: String) {
        switch kind {
        case .login:
            loginMessage = message
        case .notification:
            isTestingNotification = false
            notificationMessage = message
        case .config:
            notificationMessage = message
        }
    }
}

private final class ListenerBridge: GaugeEventListener, @unchecked Sendable {
    weak var owner: AppViewModel?

    func onStateChanged(vm: FfiDashboardViewModel, config: FfiAppConfig) {
        DispatchQueue.main.async { [weak self] in
            self?.owner?.handleStateChanged(vm: vm, config: config)
        }
    }

    func onFeedback(kind: FfiFeedbackKind, message: String) {
        DispatchQueue.main.async { [weak self] in
            self?.owner?.handleFeedback(kind: kind, message: message)
        }
    }
}
