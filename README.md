<p align="center">
  <img src="crates/ai-gauge-ui-slint/assets/app-logo.png" width="88" alt="AI Gauge logo" />
</p>

# AI Gauge

一个轻量、纯原生、无 WebView 的本机多 AI 平台配额监控工具，支持 **Codex** 与 **Antigravity**，在共享同一套 Rust 业务内核的基础上分别提供 Windows 11 与 macOS 26+ 原生客户端（并预留 Linux 扩展）。

## 平台与技术架构

| 平台 | 技术栈 | 形态 | 状态 |
| --- | --- | --- | --- |
| Windows 11 x64 | Rust、Slint、`windows-rs` | 顶部紧凑状态条、无焦点穿透悬浮卡、统一面板、系统托盘 | 可开发与发布 |
| macOS 26.0+ (Apple Silicon) | Swift 6、SwiftUI (Liquid Glass)、UniFFI (`libai_gauge_ffi.a`) | 菜单栏状态项（悬停多行摘要）与 Liquid Glass 弹出面板 | 可开发与发布 |
| Linux（扩展预留） | Rust、Slint、StatusNotifierItem / Wayland | 复用核心内核与共享 Slint UI，按需实现桌面窗口后端 | 架构已就绪 |

项目采用 **“Rust 统一内核 + 平台最优薄外壳”** 分层架构：

- **业务与解析统一**：`crates/ai-gauge-core` 与 `crates/ai-gauge-os` 集中管理平台插件采集、并发调度退避、恢复通知与展示 ViewModel；
- **Codex**：优先通过本机 `codex app-server` 读取，不可用时在内存中读取本机 Codex OAuth 登录状态查询用量；
- **Antigravity**：静默执行本机 `agy usage --json` 查询各模型组配额摘要，支持自动识别订阅层级并在未返回时可选设置手动标注；
- **安全边界**：认证凭据与 Token 只存在于单次请求内存栈内，不会跨越 FFI 边界或进入 UI、配置、快照与日志。

## 功能特性

- **多平台监控与独立开关**：支持 Codex 与 Antigravity，可在设置页单独启停任一平台（关闭后立即停止后台轮询并隐藏展示）
- **5 小时与 7 天双周期配额**：展示剩余比例、已用比例、重置时间（未开始周期显示“暂未消耗”）、套餐层级及附属详情（Codex 重置券 / Antigravity 其他模型组额度）
- **低干扰桌面交互**：Windows 11 提供 22px 顶部紧凑状态条与无焦点鼠标穿透悬浮预览；macOS 26+ 常驻菜单栏并原生适配 Liquid Glass 材质
- **独立并发与指数退避**：各平台独立轮询与失败退避，某平台异常时保留上次成功快照并明确提示，互不阻塞
- **额度恢复通知（Synology Chat）**：支持为 5h/7d 分别设置恢复阈值，额度回升后自动发送一次通知

## 快速开始

### 全工作区检查（Win / macOS / Linux 通用）

要求安装 Rust 1.85+：

```powershell
# Windows 11
.\scripts\check.ps1
```

```bash
# macOS / Linux
./scripts/check.sh
```

### Windows 11 x64 开发与打包

```powershell
# 启动本地开发调试
.\apps\windows\scripts\dev.ps1

# 构建便携版 ZIP，已安装 Inno Setup 6 时同时生成标准安装包
.\apps\windows\scripts\build.ps1
```

产物在 `apps/windows/dist/`。使用便携版时，将 `AI.Gauge_<version>_x64.portable.zip` 解压到独立目录，运行其中的 `ai-gauge.exe`。使用安装版时，运行 `AI.Gauge_<version>_x64-setup.exe`。

### macOS 26.0+ 开发与打包

要求 macOS 26.0+、Xcode 26+ 与 Rust `aarch64-apple-darwin` 目标：

```bash
rustup target add aarch64-apple-darwin
./apps/macos/scripts/build.sh
```

也可以直接用 Xcode 打开 `apps/macos/AIGauge.xcodeproj`（Build Phase 会自动编译 `libai_gauge_ffi.a` 并刷新 Swift 绑定）。更多说明见 [macOS 本地安装指南](apps/macos/docs/LOCAL_XCODE_INSTALL.md)。

## 自动更新

推送 `v*.*.*` 标签后，工作流会构建 Windows x64 安装包、便携版 ZIP 和 macOS ARM64 公证 DMG，并发布至 `ydfk/ai-gauge` GitHub Releases。配置 Windows 更新签名后，客户端按 `latest.json` 下载对应的包并通过 Minisign 验签。便携版先验证整个 ZIP，再解压替换主程序。macOS 使用 Sparkle 和 `appcast.xml`。完整配置见 [发布说明](docs/RELEASE.md) 与 [macOS GitHub Actions 配置指南](apps/macos/docs/GITHUB_ACTIONS_RELEASE.md)。

## 仓库目录

```text
ai-gauge/
├─ crates/
│  ├─ ai-gauge-os/          # 跨平台标准目录、无窗/PATH 子进程、CLI 探测与自启
│  ├─ ai-gauge-core/        # 插件化采集、轮询退避、通知状态机、存储与 ViewModel
│  ├─ ai-gauge-ffi/         # UniFFI 桥接层（编译为 macOS 静态库与 Swift 绑定）
│  └─ ai-gauge-ui-slint/    # Windows 11 与 Linux 共享 Slint 界面与桥接层
├─ apps/
│  ├─ windows/              # Windows 11 x64 极薄宿主与 Minisign 自更新器
│  ├─ macos/                # macOS 26+ SwiftUI Liquid Glass 极薄宿主
│  └─ linux/                # Linux 桌面宿主扩展预留
├─ tools/sign-update/       # Minisign 更新签名与密钥生成工具
├─ tests/fixtures/          # 跨端共享脱敏测试夹具
├─ scripts/                 # 跨平台检查脚本
└─ docs/                    # 架构规划、设计、安全与发布说明
```

## License

本仓库暂未声明开源许可证。在添加许可证前，默认保留全部权利。
