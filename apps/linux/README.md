# AI Gauge for Linux（扩展预留）

本目录为 Linux 原生桌面宿主预留。基于当前统一架构，Linux 端可直接复用以下共享层而无需重写任何采集、解析、调度或视图定义代码：

- **业务内核**：`crates/ai-gauge-core`（提供全部平台采集、调度退避、通知及展示层 ViewModel）
- **系统适配**：`crates/ai-gauge-os`（已实现 Linux XDG 目录规范、`~/.config/autostart/ai-gauge.desktop` 自启及 Linux CLI 路径探测）
- **界面组件**：`crates/ai-gauge-ui-slint`（提供完整的 Slint 状态条、悬浮卡、详情与设置面板、系统托盘定义）

## 后续接入规范

1. 在根 `Cargo.toml` 的 `members` 中加入 `"apps/linux"`；
2. 实现 `ai_gauge_ui_slint::backend::DesktopWindowBackend`：
   - **Wayland 桌面（KDE / Hyprland / Sway）**：基于 `wlr-layer-shell` 锚定顶部状态条，悬浮预览卡设置空 Input Region 实现鼠标穿透；
   - **GNOME / X11 环境**：回退为 X11 Dock 置顶或纯托盘常驻模式；
   - **系统托盘**：通过 `ksni` 实现 Freedesktop `StatusNotifierItem` DBus 协议；
3. 实现 `ai_gauge_ui_slint::backend::UpdaterBackend`：校验 GitHub Release `latest.json` 中的 `"linux-x86_64"` Minisign 签名并支持 AppImage 便携自替换。
