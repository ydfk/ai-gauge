import AppKit
import Combine
import SwiftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSPopoverDelegate {
    private let model = AppViewModel()
    private let statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let trackingView = StatusBarTrackingOverlayView(frame: .zero)
    private let popover = NSPopover()
    private lazy var hoverPanelController = HoverPreviewPanelController(model: model)
    private var modelObserver: AnyCancellable?

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApplication.shared.setActivationPolicy(.accessory)
        configurePopover()
        configureStatusItem()
        observeModel()
        updateStatusItem()

        model.startIfNeeded()
    }

    private func configurePopover() {
        popover.behavior = .transient
        popover.animates = false
        popover.delegate = self
        popover.contentSize = NSSize(width: 376, height: 510)
        popover.contentViewController = NSHostingController(rootView: MenuBarPanel(model: model))
    }

    private func configureStatusItem() {
        guard let button = statusItem.button else { return }
        button.target = self
        button.action = #selector(togglePopover)
        button.sendAction(on: [.leftMouseUp])
        button.imageScaling = .scaleProportionallyDown
        button.setAccessibilityLabel("AI Gauge")

        trackingView.frame = button.bounds
        trackingView.autoresizingMask = [.width, .height]
        trackingView.onHoverChanged = { [weak self, weak button] hovered in
            guard let self, let button else { return }
            if hovered && !self.popover.isShown {
                self.hoverPanelController.scheduleShow(relativeTo: button)
            } else {
                self.hoverPanelController.hide()
            }
        }
        button.addSubview(trackingView)
    }

    private func observeModel() {
        modelObserver = model.objectWillChange.sink { [weak self] _ in
            DispatchQueue.main.async {
                self?.updateStatusItem()
            }
        }
    }

    private func updateStatusItem() {
        guard let button = statusItem.button else { return }
        let title = model.vm.menuBarTitle

        // 有文本指标时不显示应用 Logo，仅在“仅图标”或未启用平台时保留状态栏图标入口
        if title.isEmpty {
            button.image = menuBarIcon()
            button.imagePosition = .imageOnly
            button.attributedTitle = NSAttributedString(string: "")
        } else {
            button.image = nil
            button.imagePosition = .noImage
            let summary = NSMutableAttributedString(
                string: title,
                attributes: titleAttributes(color: .labelColor)
            )
            for match in title.matches(of: #/[◎✦]/#) {
                summary.addAttribute(.font, value: NSFont.systemFont(ofSize: 14.5, weight: .medium),
                                     range: NSRange(match.range, in: title))
            }
            for match in title.matches(of: #/周 0%/#) {
                summary.addAttribute(.foregroundColor, value: NSColor.systemRed,
                                     range: NSRange(match.range, in: title))
            }
            button.attributedTitle = summary
        }

        trackingView.items = title.isEmpty ? [] : model.vm.hoverItems
        button.toolTip = nil
        button.setAccessibilityValue(title.isEmpty ? model.vm.activeDetail.statusText : title)
        hoverPanelController.refreshIfVisible(relativeTo: button)
    }

    private func menuBarIcon() -> NSImage? {
        guard let source = NSImage(named: "MenuBarIcon"),
              let image = source.copy() as? NSImage else {
            return nil
        }
        image.size = NSSize(width: 20, height: 20)
        image.isTemplate = true
        return image
    }

    private func titleAttributes(color: NSColor) -> [NSAttributedString.Key: Any] {
        [
            .font: NSFont.monospacedDigitSystemFont(ofSize: 12.5, weight: .medium),
            .foregroundColor: color,
        ]
    }

    func popoverWillShow(_ notification: Notification) {
        hoverPanelController.hide()
    }

    @objc
    private func togglePopover() {
        guard let button = statusItem.button else { return }
        hoverPanelController.hide()

        if popover.isShown {
            popover.performClose(nil)
            return
        }

        let clickLocation = NSEvent.mouseLocation
        popover.show(relativeTo: button.bounds, of: button, preferredEdge: .minY)
        NSApplication.shared.activate(ignoringOtherApps: true)
        positionPopover(near: clickLocation, fallbackScreen: button.window?.screen)
        popover.contentViewController?.view.window?.makeKey()

        DispatchQueue.main.async { [weak self] in
            self?.positionPopover(near: clickLocation, fallbackScreen: button.window?.screen)
            self?.popover.contentViewController?.view.window?.makeKey()
        }
    }

    private func positionPopover(near clickLocation: NSPoint, fallbackScreen: NSScreen?) {
        guard let window = popover.contentViewController?.view.window,
              let screen = NSScreen.screens.first(where: { $0.frame.contains(clickLocation) }) ?? fallbackScreen else {
            return
        }

        // 多显示器或竖屏下 AppKit 偶尔会把弹窗放到屏幕中部，这里按本次点击所在屏幕重新贴近菜单栏。
        let visibleFrame = screen.visibleFrame
        let horizontalPadding: CGFloat = 8
        let minimumX = visibleFrame.minX + horizontalPadding
        let maximumX = visibleFrame.maxX - window.frame.width - horizontalPadding
        let centeredX = clickLocation.x - window.frame.width / 2

        var frame = window.frame
        frame.origin.x = min(max(centeredX, minimumX), max(minimumX, maximumX))
        frame.origin.y = visibleFrame.maxY - frame.height
        window.setFrame(frame, display: true)
    }
}
