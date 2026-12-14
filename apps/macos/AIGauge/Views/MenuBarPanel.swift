import SwiftUI

struct MenuBarPanel: View {
    @ObservedObject var model: AppViewModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            LinearGradient(
                colors: [
                    Color.accentColor.opacity(0.06),
                    Color.mint.opacity(0.03),
                    .clear,
                ],
                startPoint: .topLeading,
                endPoint: .bottomTrailing
            )
            .ignoresSafeArea()

            VStack(spacing: 0) {
                header
                Divider().opacity(0.55)

                Group {
                    switch model.page {
                    case .usage:
                        UsageOverview(model: model)
                    case .settings:
                        SettingsPanel(model: model)
                    }
                }
            }
        }
        .frame(width: 376, height: 510)
        .task {
            model.startIfNeeded()
        }
    }

    private var headerTitle: String {
        guard model.page == .usage else { return "设置" }
        if model.vm.providerTabs.count == 1 && model.vm.hasEnabledProviders {
            return "AI Gauge · \(model.vm.activeDetail.providerName)"
        }
        return "AI Gauge"
    }

    private var headerSubtitle: String {
        if model.page == .usage {
            return model.vm.activeDetail.statusText
        }
        return "AI Gauge \(model.vm.versionText)"
    }

    private var header: some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text(headerTitle)
                    .font(.system(size: 15, weight: .semibold))
                Text(headerSubtitle)
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
            Spacer()

            let isRefreshingUsage = model.page == .usage && model.vm.isRefreshing
            Button {
                if model.page == .usage {
                    model.refresh()
                } else {
                    withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) {
                        model.page = .usage
                    }
                }
            } label: {
                Image(systemName: model.page == .usage ? "arrow.clockwise" : "chevron.left")
                    .font(.system(size: 13, weight: .semibold))
                    .frame(width: 18, height: 18)
                    .rotationEffect(isRefreshingUsage && !reduceMotion ? .degrees(360) : .zero)
                    .animation(
                        isRefreshingUsage && !reduceMotion
                            ? .linear(duration: 0.8).repeatForever(autoreverses: false)
                            : .default,
                        value: isRefreshingUsage
                    )
            }
            .gaugeButtonStyle()
            .disabled(isRefreshingUsage)
            .help(model.page == .usage ? "刷新用量" : "返回用量")
        }
        .padding(.horizontal, 16)
        .frame(height: 60)
    }
}

private struct UsageOverview: View {
    @ObservedObject var model: AppViewModel

    private var detail: FfiProviderDetail {
        model.vm.activeDetail
    }

    var body: some View {
        VStack(spacing: 0) {
            if !model.vm.hasEnabledProviders {
                emptyState
            } else {
                VStack(spacing: 0) {
                    if model.vm.providerTabs.count > 1 {
                        ProviderTabBar(tabs: model.vm.providerTabs) { id in
                            model.selectProvider(id: id)
                        }
                        .padding(.horizontal, 14)
                        .padding(.top, 10)
                        .padding(.bottom, 4)
                    }

                    ScrollView {
                        VStack(spacing: 8) {
                            if detail.loginNeeded {
                                loginNotice
                            }

                            GlassGroup {
                                VStack(spacing: 8) {
                                    UsageCard(
                                        title: "5 小时",
                                        subtitle: "短周期额度",
                                        remainingText: detail.fiveRemainingText,
                                        usedText: detail.fiveUsedText,
                                        resetText: detail.fiveResetText,
                                        remaining: detail.fiveRemaining,
                                        level: detail.fiveLevel,
                                        unlimited: detail.fiveUnlimited
                                    )
                                    UsageCard(
                                        title: "7 天",
                                        subtitle: "长周期额度",
                                        remainingText: detail.sevenRemainingText,
                                        usedText: detail.sevenUsedText,
                                        resetText: detail.sevenResetText,
                                        remaining: detail.sevenRemaining,
                                        level: detail.sevenLevel,
                                        unlimited: false
                                    )
                                }
                            }

                            facts

                            if !detail.detailItems.isEmpty {
                                detailList(
                                    title: detail.detailSectionTitle,
                                    items: detail.detailItems
                                )
                            }
                        }
                        .padding(.horizontal, 14)
                        .padding(.top, model.vm.providerTabs.count > 1 ? 6 : 10)
                        .padding(.bottom, 10)
                    }
                    .frame(maxHeight: .infinity, alignment: .top)
                }
            }

            Divider().opacity(0.55)
            footer
        }
    }

    private var emptyState: some View {
        VStack(spacing: 12) {
            Spacer()
            Text("当前未启用任何监控平台")
                .font(.headline)
            Text("请在设置中开启 Codex 或 Antigravity 监控")
                .font(.caption)
                .foregroundStyle(.secondary)
            Button("前往设置") {
                withAnimation(.easeOut(duration: 0.2)) {
                    model.page = .settings
                }
            }
            .gaugeButtonStyle(prominent: true)
            Spacer()
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .padding(20)
    }

    private var loginNotice: some View {
        Button(action: model.triggerActiveLogin) {
            HStack {
                Label(
                    model.loginMessage.isEmpty ? detail.loginActionLabel : model.loginMessage,
                    systemImage: "person.crop.circle.badge.exclamationmark"
                )
                .lineLimit(1)
                Spacer()
            }
            .font(.caption)
            .padding(12)
            .frame(maxWidth: .infinity)
        }
        .gaugeButtonStyle(prominent: true)
    }

    private var facts: some View {
        HStack(spacing: 0) {
            FactCell(title: detail.extraFactLabel, value: detail.extraFactValue)
            if !detail.planText.isEmpty {
                Divider().frame(height: 34)
                FactCell(title: "当前计划", value: detail.planText)
            }
            Divider().frame(height: 34)
            FactCell(title: "数据来源", value: detail.sourceText)
        }
        .padding(.vertical, 6)
        .gaugeGlass(cornerRadius: 14)
    }

    private func detailList(title: String, items: [FfiDetailItem]) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title)
                .font(.caption2.weight(.semibold))
                .foregroundStyle(.secondary)
                .textCase(.uppercase)

            ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                HStack(alignment: .center, spacing: 8) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.title)
                            .font(.caption.weight(.semibold))
                            .lineLimit(1)
                        Text(item.subtitle)
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    Spacer()
                    Text(item.status)
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(item.available ? FfiRemainingLevel.full.color : .secondary)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 8)
                .gaugeGlass(cornerRadius: 10)
            }
        }
    }

    private var footer: some View {
        HStack {
            Text("更新于 \(detail.updatedText)")
                .font(.caption2)
                .foregroundStyle(.secondary)
            Spacer()
            Button("设置") {
                withAnimation(.easeOut(duration: 0.2)) {
                    model.page = .settings
                }
            }
            .gaugeButtonStyle()
            Button("退出", action: model.quit)
                .gaugeButtonStyle()
        }
        .padding(.horizontal, 14)
        .frame(height: 48)
    }
}

private struct FactCell: View {
    let title: String
    let value: String

    var body: some View {
        VStack(spacing: 3) {
            Text(title)
                .font(.caption2)
                .foregroundStyle(.secondary)
            Text(value)
                .font(.caption.weight(.semibold))
                .lineLimit(1)
        }
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .combine)
    }
}

/// 顶部多平台分段切换条，确保整个药丸区域均可稳定命中点击
private struct ProviderTabBar: View {
    let tabs: [FfiProviderTab]
    let onSelect: (String) -> Void

    @State private var hoveredTabId: String?

    var body: some View {
        HStack(spacing: 6) {
            ForEach(tabs, id: \.id) { tab in
                let isHovered = hoveredTabId == tab.id
                Button {
                    onSelect(tab.id)
                } label: {
                    HStack(spacing: 6) {
                        Circle()
                            .fill(tab.level.color)
                            .frame(width: 6, height: 6)
                        Text(tab.name)
                            .font(.caption.weight(tab.active ? .semibold : .medium))
                            .foregroundStyle(tab.active ? .primary : .secondary)
                        Spacer(minLength: 4)
                        Text(tab.badgeText)
                            .font(.caption2.weight(.semibold))
                            .monospacedDigit()
                            .foregroundStyle(tab.active ? .primary : .secondary)
                    }
                    .padding(.horizontal, 10)
                    .frame(height: 30)
                    .frame(maxWidth: .infinity)
                    .background(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .fill(
                                tab.active
                                    ? Color.accentColor.opacity(0.20)
                                    : (isHovered ? Color.primary.opacity(0.08) : Color.primary.opacity(0.001))
                            )
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .stroke(
                                tab.active ? Color.accentColor.opacity(0.50) : Color.clear,
                                lineWidth: 1
                            )
                    )
                    .contentShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                }
                .buttonStyle(.plain)
                .contentShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                .onHover { hovering in
                    hoveredTabId = hovering ? tab.id : (hoveredTabId == tab.id ? nil : hoveredTabId)
                }
            }
        }
        .padding(3)
        .gaugeGlass(cornerRadius: 11)
    }
}
