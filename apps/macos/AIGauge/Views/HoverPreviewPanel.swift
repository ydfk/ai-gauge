import AppKit
import SwiftUI

/// 挂载于菜单栏按钮上的透明鼠标追踪视图，不拦截点击事件
final class StatusBarTrackingOverlayView: NSView {
    var onHoverChanged: ((Bool) -> Void)?
    var items: [FfiHoverProvider] = [] {
        didSet { needsDisplay = true }
    }
    private var trackingAreaRef: NSTrackingArea?

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        guard !items.isEmpty, let button = superview as? NSStatusBarButton else { return }
        let title = button.attributedTitle
        let originX = bounds.midX - title.size().width / 2
        // 将占位符也计入顺序，避免前一个平台无数据时把周余量画到错误的数字下方。
        let values = title.string.matches(of: #/周 0%|[0-9]+%|--/#)
        for (item, value) in zip(items, values) {
            guard !item.fiveUnlimited, item.fiveLevel != .unknown, item.sevenLevel != .unknown else {
                continue
            }
            let range = NSRange(value.range, in: title.string)
            let prefix = title.attributedSubstring(from: NSRange(location: 0, length: range.location))
            let width = title.attributedSubstring(from: range).size().width
            let remaining = min(100, max(0, CGFloat(item.sevenRemaining)))
            var track = NSRect(x: originX + prefix.size().width, y: 2, width: width, height: 1.5)
            let base = remaining <= 5 ? NSColor.systemRed.withAlphaComponent(0.3)
                                      : NSColor.labelColor.withAlphaComponent(0.13)
            base.setFill()
            NSBezierPath(roundedRect: track, xRadius: 0.75, yRadius: 0.75).fill()
            guard remaining > 0 else { continue }
            track.size.width = max(1, width * remaining / 100)
            let fill: NSColor = remaining <= 5 ? .systemRed
                : remaining <= 15 ? .systemOrange : .labelColor.withAlphaComponent(0.55)
            fill.setFill()
            NSBezierPath(roundedRect: track, xRadius: 0.75, yRadius: 0.75).fill()
        }
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        nil
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let existing = trackingAreaRef {
            removeTrackingArea(existing)
        }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(area)
        trackingAreaRef = area
    }

    override func mouseEntered(with event: NSEvent) {
        super.mouseEntered(with: event)
        onHoverChanged?(true)
    }

    override func mouseExited(with event: NSEvent) {
        super.mouseExited(with: event)
        onHoverChanged?(false)
    }
}

/// 菜单栏悬停展示的 Liquid Glass 多平台额度悬浮卡视图
struct HoverPreviewView: View {
    @ObservedObject var model: AppViewModel

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            header

            if model.vm.hoverItems.isEmpty {
                emptyCard
            } else {
                VStack(spacing: 8) {
                    ForEach(model.vm.hoverItems, id: \.id) { item in
                        HoverProviderCard(item: item)
                    }
                }
            }

            footerHint
        }
        .padding(12)
        .frame(width: 324)
        .background {
            LinearGradient(
                colors: [
                    Color.accentColor.opacity(0.06),
                    Color.mint.opacity(0.03),
                    .clear,
                ],
                startPoint: .topLeading,
                endPoint: .bottomTrailing
            )
        }
        .gaugeGlass(cornerRadius: 16)
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text("AI Gauge")
                .font(.system(size: 13, weight: .semibold))
            Text("额度概览")
                .font(.caption2)
                .foregroundStyle(.secondary)
            Spacer()
            if model.vm.isRefreshing {
                HStack(spacing: 4) {
                    ProgressView()
                        .controlSize(.mini)
                    Text("刷新中")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            } else {
                Text("更新于 \(model.vm.activeDetail.updatedText)")
                    .font(.caption2)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.horizontal, 2)
    }

    private var emptyCard: some View {
        HStack(spacing: 8) {
            Image(systemName: "slider.horizontal.3")
                .font(.caption)
                .foregroundStyle(.secondary)
            Text("未启用任何监控平台 · 单击打开设置")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 16)
        .padding(.horizontal, 12)
        .hoverCardSurface(cornerRadius: 12)
    }

    private var footerHint: some View {
        Text("单击状态栏展开详情与设置")
            .font(.caption2)
            .foregroundStyle(.tertiary)
            .frame(maxWidth: .infinity, alignment: .center)
            .padding(.top, 1)
    }
}

private struct HoverProviderCard: View {
    let item: FfiHoverProvider

    private var symbol: String {
        item.id == "antigravity" ? "✦" : "◎"
    }

    private var statusDotColor: Color {
        guard item.hasUsage else { return .secondary }
        if item.fiveUnlimited {
            return item.sevenLevel.color
        }
        return worstLevel(item.fiveLevel, item.sevenLevel).color
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                Circle()
                    .fill(statusDotColor)
                    .frame(width: 6, height: 6)
                Text(symbol)
                    .font(.caption.weight(.medium))
                    .foregroundStyle(.secondary)
                Text(item.name)
                    .font(.system(size: 12.5, weight: .semibold))
                Spacer()
                if !item.planText.isEmpty {
                    Text(item.planText)
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2)
                        .background(
                            Capsule(style: .continuous)
                                .fill(Color.primary.opacity(0.08))
                        )
                }
            }

            if item.hasUsage {
                VStack(spacing: 6) {
                    HoverWindowRow(
                        label: "5h",
                        valueText: item.fiveText,
                        resetText: item.fiveReset,
                        remaining: item.fiveRemaining,
                        level: item.fiveLevel,
                        unlimited: item.fiveUnlimited
                    )
                    HoverWindowRow(
                        label: "7d",
                        valueText: item.sevenText,
                        resetText: item.sevenReset,
                        remaining: item.sevenRemaining,
                        level: item.sevenLevel,
                        unlimited: false
                    )
                }
            } else {
                HStack(spacing: 6) {
                    Image(systemName: "exclamationmark.circle")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Text(item.statusText)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                .padding(.vertical, 2)
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 9)
        .hoverCardSurface(cornerRadius: 12)
    }

    private func worstLevel(_ a: FfiRemainingLevel, _ b: FfiRemainingLevel) -> FfiRemainingLevel {
        levelRank(a) <= levelRank(b) ? a : b
    }

    private func levelRank(_ level: FfiRemainingLevel) -> Int {
        switch level {
        case .empty: 0
        case .critical: 1
        case .low: 2
        case .mid: 3
        case .good: 4
        case .full: 5
        case .unknown: 6
        }
    }
}

private extension View {
    /// 悬浮卡内层使用轻透半透明底板，避免嵌套 Liquid Glass 遮挡前景文字
    func hoverCardSurface(cornerRadius: CGFloat) -> some View {
        background(
            RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                .fill(Color.primary.opacity(0.05))
        )
        .overlay(
            RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                .stroke(Color.primary.opacity(0.10), lineWidth: 0.75)
        )
    }
}

private struct HoverWindowRow: View {
    let label: String
    let valueText: String
    let resetText: String
    let remaining: Float
    let level: FfiRemainingLevel
    let unlimited: Bool

    private var progress: Double {
        if unlimited {
            return 1.0
        }
        if level == .unknown {
            return 0.0
        }
        return min(max(Double(remaining) / 100.0, 0.0), 1.0)
    }

    var body: some View {
        HStack(spacing: 8) {
            Text(label)
                .font(.caption2.weight(.semibold))
                .foregroundStyle(.secondary)
                .frame(width: 20, alignment: .leading)

            UsageProgressBar(progress: progress, accent: level.color, height: 5)
                .frame(width: 82)

            Text(valueText)
                .font(.caption.weight(.semibold))
                .monospacedDigit()
                .foregroundStyle(level.color)
                .frame(width: 38, alignment: .leading)

            Spacer(minLength: 4)

            Text(resetText)
                .font(.caption2)
                .monospacedDigit()
                .foregroundStyle(.secondary)
                .lineLimit(1)
        }
    }
}

/// 管理状态栏悬停详情面板的非激活展示、延迟防抖与越界自动关闭
@MainActor
final class HoverPreviewPanelController {
    private let model: AppViewModel
    private var panel: NSPanel?
    private var hostingView: NSHostingView<HoverPreviewView>?
    private var pendingShowWorkItem: DispatchWorkItem?
    private var globalMonitor: Any?
    private var localMonitor: Any?
    private weak var anchorButton: NSStatusBarButton?

    init(model: AppViewModel) {
        self.model = model
    }

    func scheduleShow(relativeTo button: NSStatusBarButton) {
        anchorButton = button
        pendingShowWorkItem?.cancel()

        let workItem = DispatchWorkItem { [weak self, weak button] in
            guard let self, let button else { return }
            self.showIfCursorStillInside(button: button)
        }
        pendingShowWorkItem = workItem
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.18, execute: workItem)
    }

    func hide() {
        pendingShowWorkItem?.cancel()
        pendingShowWorkItem = nil
        removeEventMonitors()
        panel?.orderOut(nil)
    }

    func refreshIfVisible(relativeTo button: NSStatusBarButton?) {
        guard let panel, panel.isVisible, let targetButton = button ?? anchorButton else {
            return
        }
        updateSizeAndPosition(relativeTo: targetButton)
    }

    private func showIfCursorStillInside(button: NSStatusBarButton) {
        guard let buttonRect = screenRect(for: button) else { return }
        guard buttonRect.insetBy(dx: -4, dy: -4).contains(NSEvent.mouseLocation) else {
            return
        }

        ensurePanel()
        updateSizeAndPosition(relativeTo: button)
        panel?.orderFrontRegardless()
        installEventMonitors(for: button)
    }

    private func ensurePanel() {
        if panel != nil {
            return
        }

        let hosting = NSHostingView(rootView: HoverPreviewView(model: model))
        let newPanel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 324, height: 180),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        newPanel.level = .statusBar
        newPanel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle, .transient]
        newPanel.backgroundColor = .clear
        newPanel.isOpaque = false
        newPanel.hasShadow = true
        newPanel.ignoresMouseEvents = true
        newPanel.hidesOnDeactivate = false
        newPanel.contentView = hosting

        self.hostingView = hosting
        self.panel = newPanel
    }

    private func updateSizeAndPosition(relativeTo button: NSStatusBarButton) {
        guard let panel, let hostingView, let buttonRect = screenRect(for: button) else {
            return
        }

        hostingView.layoutSubtreeIfNeeded()
        let targetSize = hostingView.fittingSize
        let width = max(324, targetSize.width)
        let height = max(84, targetSize.height)

        let screen = button.window?.screen
            ?? NSScreen.screens.first(where: { $0.frame.contains(buttonRect.origin) })
            ?? NSScreen.main
        guard let visibleFrame = screen?.visibleFrame else {
            return
        }

        let horizontalPadding: CGFloat = 8
        let minX = visibleFrame.minX + horizontalPadding
        let maxX = visibleFrame.maxX - width - horizontalPadding
        let centeredX = buttonRect.midX - width / 2
        let originX = min(max(centeredX, minX), max(minX, maxX))
        let originY = min(buttonRect.minY, visibleFrame.maxY) - height - 6

        panel.setFrame(NSRect(x: originX, y: originY, width: width, height: height), display: true)
    }

    private func screenRect(for button: NSStatusBarButton) -> NSRect? {
        guard let window = button.window else { return nil }
        let rectInWindow = button.convert(button.bounds, to: nil)
        return window.convertToScreen(rectInWindow)
    }

    private func installEventMonitors(for button: NSStatusBarButton) {
        removeEventMonitors()

        let mask: NSEvent.EventTypeMask = [.mouseMoved, .leftMouseDown, .rightMouseDown]
        globalMonitor = NSEvent.addGlobalMonitorForEvents(matching: mask) { [weak self, weak button] event in
            DispatchQueue.main.async {
                self?.handlePointerEvent(event, button: button)
            }
        }
        localMonitor = NSEvent.addLocalMonitorForEvents(matching: mask) { [weak self, weak button] event in
            DispatchQueue.main.async {
                self?.handlePointerEvent(event, button: button)
            }
            return event
        }
    }

    private func handlePointerEvent(_ event: NSEvent, button: NSStatusBarButton?) {
        if event.type == .leftMouseDown || event.type == .rightMouseDown {
            hide()
            return
        }
        guard let button, let buttonRect = screenRect(for: button) else {
            hide()
            return
        }
        if !buttonRect.insetBy(dx: -8, dy: -8).contains(NSEvent.mouseLocation) {
            hide()
        }
    }

    private func removeEventMonitors() {
        if let globalMonitor {
            NSEvent.removeMonitor(globalMonitor)
            self.globalMonitor = nil
        }
        if let localMonitor {
            NSEvent.removeMonitor(localMonitor)
            self.localMonitor = nil
        }
    }
}
