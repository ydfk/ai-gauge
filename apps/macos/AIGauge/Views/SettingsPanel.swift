import SwiftUI

struct SettingsPanel: View {
    @ObservedObject var model: AppViewModel

    var body: some View {
        ScrollView {
            VStack(spacing: 14) {
                settingsSection("菜单栏") {
                    settingRow("显示内容") {
                        Picker("", selection: model.binding(for: \.menuBarDisplay)) {
                            Text("多平台精简").tag(FfiDisplayMode.summary)
                            Text("仅图标").tag(FfiDisplayMode.iconOnly)
                        }
                        .labelsHidden()
                        .frame(width: 164)
                    }

                    Divider()

                    settingRow("刷新间隔") {
                        Picker("", selection: model.binding(for: \.refreshIntervalSeconds)) {
                            Text("30 秒").tag(UInt32(30))
                            Text("1 分钟").tag(UInt32(60))
                            Text("2 分钟").tag(UInt32(120))
                            Text("5 分钟").tag(UInt32(300))
                            Text("10 分钟").tag(UInt32(600))
                        }
                        .labelsHidden()
                        .frame(width: 164)
                    }

                    Divider()

                    Toggle(
                        "登录时启动",
                        isOn: Binding(
                            get: { model.config.startOnBoot },
                            set: model.setStartOnBoot
                        )
                    )
                }

                settingsSection("Codex") {
                    Toggle("启用 Codex 监控", isOn: model.binding(for: \.codex.enabled))

                    Divider()

                    VStack(alignment: .leading, spacing: 6) {
                        Text("命令路径")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                        TextField(
                            "codex",
                            text: model.binding(for: \.codex.command)
                        )
                        .textFieldStyle(.roundedBorder)
                    }

                    Divider()

                    settingRow("优先查询方式") {
                        Picker("", selection: model.binding(for: \.codex.preferredSource)) {
                            Text("App Server").tag(FfiSourcePreference.primary)
                            Text("AuthJson API").tag(FfiSourcePreference.fallback)
                        }
                        .labelsHidden()
                        .frame(width: 164)
                    }
                }

                settingsSection("Antigravity") {
                    Toggle("启用 Antigravity 监控", isOn: model.binding(for: \.antigravity.enabled))

                    Divider()

                    VStack(alignment: .leading, spacing: 6) {
                        Text("AGY 命令路径")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                        TextField(
                            "agy",
                            text: model.binding(for: \.antigravity.command)
                        )
                        .textFieldStyle(.roundedBorder)
                    }

                    Divider()

                    VStack(alignment: .leading, spacing: 6) {
                        settingRow("订阅类型") {
                            Picker("", selection: model.binding(for: \.antigravity.planOverride)) {
                                Text("自动检测").tag("")
                                Text("Free").tag("Free")
                                Text("Plus").tag("Plus")
                                Text("Pro").tag("Pro")
                                Text("Ultra").tag("Ultra")
                            }
                            .labelsHidden()
                            .frame(width: 164)
                        }
                        Text("自动检测优先，CLI 未返回时使用手动标注")
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                    }
                }

                settingsSection("额度恢复通知 · Synology Chat") {
                    Toggle("启用恢复通知", isOn: model.binding(for: \.quotaNotification.enabled))

                    Text("剩余 ≤ 阈值后开始等待，回升至阈值以上通知一次。5h 与 7d 分别记录，应用需保持运行。")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)

                    Stepper(
                        "5h 阈值：\(model.config.quotaNotification.fiveHourThreshold)%",
                        value: model.thresholdBinding(for: \.fiveHourThreshold),
                        in: 0 ... 99
                    )
                    Stepper(
                        "7d 阈值：\(model.config.quotaNotification.sevenDayThreshold)%",
                        value: model.thresholdBinding(for: \.sevenDayThreshold),
                        in: 0 ... 99
                    )

                    VStack(alignment: .leading, spacing: 6) {
                        Text("ChatBot 完整地址（含 Token）").font(.caption).foregroundStyle(.secondary)
                        TextField("http(s)://…/webapi/entry.cgi?…", text: model.binding(for: \.quotaNotification.botUrl))
                            .textFieldStyle(.roundedBorder)
                        Text("接收用户 ID（数字）").font(.caption).foregroundStyle(.secondary)
                        TextField("例如 5", text: model.binding(for: \.quotaNotification.userId))
                            .textFieldStyle(.roundedBorder)
                    }

                    HStack {
                        Text("地址及 Token 保存在本机配置中。")
                            .font(.caption2).foregroundStyle(.secondary)
                        Spacer()
                        Button(model.isTestingNotification ? "发送中…" : "测试通知") {
                            model.sendTestNotification()
                        }
                        .gaugeButtonStyle()
                        .disabled(model.isTestingNotification)
                    }
                    if !model.notificationMessage.isEmpty {
                        Text(model.notificationMessage)
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }

                settingsSection("更新") {
                    Toggle(
                        "自动检查更新",
                        isOn: model.binding(for: \.automaticallyChecksForUpdates)
                    )
                    .disabled(!model.updater.isConfigured)

                    Divider()

                    HStack {
                        VStack(alignment: .leading, spacing: 3) {
                            Text("Sparkle 安全更新")
                                .font(.caption.weight(.semibold))
                            Text(updateDescription)
                                .font(.caption2)
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        Button("检查更新") {
                            model.updater.checkForUpdates()
                        }
                        .gaugeButtonStyle()
                        .disabled(!model.updater.isConfigured)
                    }
                }

                Text("登录凭据只在后端内存中用于请求，不会写入原生应用配置或日志。")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .padding(14)
        }
    }

    private var updateDescription: String {
        if model.updater.isConfigured {
            return "通过签名 appcast 自动检查并安装"
        }
        return "发布前需在 Local.xcconfig 配置 Ed25519 公钥"
    }

    private func settingsSection<Content: View>(
        _ title: String,
        @ViewBuilder content: () -> Content
    ) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            Text(title)
                .font(.caption2.weight(.semibold))
                .foregroundStyle(.secondary)
                .textCase(.uppercase)
                .padding(.leading, 3)

            VStack(spacing: 10) {
                content()
            }
            .padding(12)
            .gaugeGlass(cornerRadius: 15)
        }
    }

    private func settingRow<Content: View>(
        _ title: String,
        @ViewBuilder content: () -> Content
    ) -> some View {
        HStack {
            Text(title)
                .font(.caption)
                .foregroundStyle(.secondary)
            Spacer()
            content()
        }
    }
}
