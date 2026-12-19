# AI Gauge 多平台统一架构重构设计方案（定稿版）

> **状态**：已定稿（待排期实施，当前暂不进入代码开发）
> **目标平台**：macOS 26.0+（Apple Silicon `arm64`）、Windows 11（`x86_64`），并预留 Linux（Wayland / X11 `x86_64` & `aarch64`）原生扩展能力

---

## 一、设计背景与已锁定架构决策

`ai-gauge` 是从原 `codex-gauge` 独立演进而来的全新多 AI 平台本机配额监控工具（当前支持 **Codex** 与 **Antigravity**，后续可扩展更多 AI 编程/对话平台）。

针对现有代码库中 **Rust（Windows）与 Swift（macOS）业务逻辑 100% 双写、配置与状态 Schema 漂移、双机交替开发校验割裂、无法低成本扩展 Linux** 的核心问题，经架构评审已锁定以下 **4 项基线决策**：

| 决策项 | 已锁定方案 | 核心工程约束 |
| --- | --- | --- |
| **1. 总体技术路线** | **方案 A：Rust 统一跨平台内核 + 平台最优薄外壳** | 采集、解析、调度、存储、通知、展示格式化 100% 收敛至纯 Rust Workspace；macOS 26+ 采用原生 SwiftUI Liquid Glass 薄壳（通过 UniFFI 静态链接 Rust 内核）；Windows 11 与未来 Linux 共用跨平台 Slint UI 组件库 |
| **2. 应用与工程标识** | **全面启用全新 `AI Gauge` 品牌与标识** | 剥离旧 `CodexGaugeNative` / `codex-gauge` 工程名与历史包袱；启用全新 Bundle ID（`com.ydfk.ai-gauge`）、二进制名、产物名与 GitHub Release 更新地址（`ydfk/ai-gauge`） |
| **3. Windows 支持架构** | **仅支持 Windows 11 `x86_64`** | 编译目标固定为 `x86_64-pc-windows-msvc`，保持构建与签名发布链路精简 |
| **4. macOS 支持基线** | **最低支持 macOS 26.0+（Apple Silicon `arm64`）** | 移除所有 macOS 15–25 的 `#available` 材质降级兼容分支，纯血采用 macOS 26 Liquid Glass 与 Xcode 26 / Swift 6 工具链 |

### 核心非功能与安全红线（继承并强化）
- **零 WebView / 零 Node.js 运行时**：保持极低内存占用与毫秒级冷启动。
- **严格凭据内存隔离**：`auth.json`、`oauth_creds.json`、`access_token`、`refresh_token`、Cookie 及 Authorization 请求头仅在单次采集请求的内存生命周期内存在，**严禁进入 FFI 跨语言边界、UI 状态树、配置文件、快照文件或日志**。
- **跨机单命令可验证**：在 Windows 11 或 macOS 26 任一开发机上，执行单条 `cargo test --workspace` 即可跑通全部平台的解析、状态机、路径探测与配置序列化测试。

---

## 二、总体四层架构与 Monorepo 目录规范

### 1. 四层架构拓扑图

```mermaid
flowchart TD
    subgraph Layer1_2["Layer 1 & 2: 纯 Rust 跨平台核心工作区 (无任何 GUI 依赖)"]
        OS["crates/ai-gauge-os<br/>标准目录 (AppData / AppSupport / XDG)<br/>无窗子进程派生与超时回收<br/>CLI 可执行路径探测 · 登录终端拉起 · 自启接口"]
        Providers["crates/ai-gauge-core::providers<br/>插件化 QuotaProvider Trait 与注册表<br/>Codex 采集器 (app-server + Wham API)<br/>Antigravity 采集器 (agy CLI + CloudCode OAuth)"]
        Engine["crates/ai-gauge-core<br/>统一领域模型 · Config/State 原子存储<br/>独立并发刷新调度与指数退避状态机<br/>5h/7d 阈值恢复通知引擎 (Synology Chat)<br/>跨端统一展示模型 (Presentation ViewModel)"]

        OS --> Providers
        OS --> Engine
        Providers --> Engine
    end

    subgraph Layer3["Layer 3: 跨语言静态桥接与共享声明式 UI 层"]
        FFI["crates/ai-gauge-ffi (UniFFI)<br/>编译为 libai_gauge_ffi.a 静态库<br/>自动生成 Swift 6 Sendable 数据结构与事件回调"]
        SlintUI["crates/ai-gauge-ui-slint<br/>跨平台共享 .slint 视图组件库<br/>(顶部胶囊条 · 悬浮预览卡 · 详情/设置面板 · 托盘菜单)"]
    end

    Engine --> FFI
    Engine --> SlintUI

    subgraph Layer4["Layer 4: 平台极薄宿主外壳 (apps/)"]
        MacApp["apps/macos (macOS 26.0+ arm64)<br/>AIGauge.xcodeproj (Swift 6 + SwiftUI)<br/>纯 Liquid Glass 面板 + NSStatusItem/NSPopover<br/>SMAppService 登录项 + Sparkle 2 公证更新"]
        WinApp["apps/windows (Windows 11 x86_64)<br/>Win32/DWM 无边框置顶 · 鼠标穿透悬浮控制<br/>系统托盘宿主 + Minisign 便携自替换更新"]
        LinuxApp["apps/linux (Linux 扩展预留)<br/>Freedesktop StatusNotifierItem (ksni)<br/>Wayland wlr-layer-shell / X11 EWMH 适配"]
    end

    FFI --> MacApp
    SlintUI --> WinApp
    SlintUI --> LinuxApp
```

### 2. 目标仓库目录结构

```text
ai-gauge/
├─ Cargo.toml                     # 根级 Rust Workspace（统一管理 workspace.dependencies 与 lints）
├─ Cargo.lock                     # 全局唯一依赖锁文件
├─ .gitattributes                 # 跨系统行尾规范（强制 LF，仅 *.ps1 使用 CRLF）
├─ .gitignore                     # 统一忽略 target/、dist/、DerivedData/、build/、Local.xcconfig
├─ crates/
│  ├─ ai-gauge-os/                # Layer 1: 操作系统基础能力抽象层
│  │  ├─ Cargo.toml
│  │  └─ src/
│  │     ├─ lib.rs
│  │     ├─ paths.rs              # 三端配置/状态/日志目录与凭据默认路径解析（支持注入测试）
│  │     ├─ process.rs            # 子进程执行器（Win CREATE_NO_WINDOW / Unix 登录 Shell PATH 补全）
│  │     ├─ cli_resolver.rs       # codex / agy 等 CLI 候选路径跨平台探测纯函数
│  │     ├─ login_launcher.rs     # 本机浏览器/终端登录引导拉起
│  │     └─ autostart.rs          # Win 注册表 Run / Linux XDG .desktop 自启实现
│  ├─ ai-gauge-core/              # Layer 2: 100% 跨平台核心业务引擎
│  │  ├─ Cargo.toml
│  │  └─ src/
│  │     ├─ lib.rs
│  │     ├─ model.rs              # ProviderId、UsageWindow、ProviderSnapshot、套餐格式化
│  │     ├─ config.rs             # 统一 AppConfig（通用业务配置 + 分平台 desktop 外壳配置）
│  │     ├─ storage.rs            # config.json / state.json 原子读写与脱敏 update.log
│  │     ├─ scheduler.rs          # GaugeEngine：并发轮询、指数退避、失败快照优雅合并
│  │     ├─ presentation.rs       # 统一输出 TopBarVM / HoverCardVM / PanelVM / TrayTooltip
│  │     ├─ notifications/
│  │     │  ├─ mod.rs             # 5h/7d 阈值布防与恢复判定状态机 + Notifier Trait
│  │     │  └─ synology_chat.rs   # Synology Chat Webhook 校验与脱敏表单推送
│  │     └─ providers/
│  │        ├─ mod.rs             # QuotaProvider Trait 与 ProviderRegistry
│  │        ├─ codex/             # app_server JSON-RPC + auth_json Wham API + 重置券解析
│  │        └─ antigravity/       # agy usage --json + CloudCode OAuth 配额与订阅层级解析
│  ├─ ai-gauge-ffi/               # Layer 3A: macOS Swift 静态库桥接层（基于 UniFFI）
│  │  ├─ Cargo.toml               # crate-type = ["lib", "staticlib"]
│  │  └─ src/
│  │     └─ lib.rs                # 导出 FfiGaugeEngine 与 FfiEventListener 回调协议
│  └─ ai-gauge-ui-slint/          # Layer 3B: Windows 11 与 Linux 共享 Slint UI 层
│     ├─ Cargo.toml
│     ├─ build.rs                 # slint-build 编译 ui/gauge.slint
│     ├─ assets/                  # 共享 SVG / PNG 图标资源
│     ├─ ui/
│     │  ├─ gauge.slint
│     │  ├─ primitives.slint
│     │  ├─ widgets.slint
│     │  ├─ hover.slint
│     │  ├─ panel.slint
│     │  └─ tray.slint
│     └─ src/
│        ├─ lib.rs
│        └─ bridge.rs             # 将 ai-gauge-core::presentation 映射绑定至 Slint 组件属性
├─ apps/
│  ├─ windows/                    # Layer 4A: Windows 11 x86_64 宿主（二进制名 ai-gauge.exe）
│  │  ├─ Cargo.toml
│  │  ├─ build.rs                 # 嵌入 Windows EXE 图标与版本资源
│  │  └─ src/
│  │     ├─ main.rs               # DPI 感知初始化、--replace 更新辅助入口
│  │     ├─ shell.rs              # Win32/DWM 置顶、横向拖拽、鼠标穿透悬浮、OLED 微位移
│  │     └─ updater.rs            # GitHub Release latest.json + Minisign 校验与便携自替换
│  ├─ macos/                      # Layer 4B: macOS 26.0+ arm64 宿主（AI Gauge.app）
│  │  ├─ AIGauge.xcodeproj/       # 全新 Xcode 26 工程（Bundle ID: com.ydfk.ai-gauge）
│  │  ├─ Config/
│  │  │  ├─ Base.xcconfig
│  │  │  ├─ Info.plist
│  │  │  └─ Local.xcconfig.example
│  │  ├─ Generated/               # 脚本自动生成的 UniFFI Swift 绑定与 modulemap（Git 忽略或受控生成）
│  │  ├─ AIGauge/
│  │  │  ├─ App/                  # AIGaugeApp.swift、AppDelegate.swift、AppViewModel.swift（极薄状态转发）
│  │  │  ├─ Services/             # LoginItemService.swift (SMAppService)、UpdaterService.swift (Sparkle 2)
│  │  │  ├─ Views/                # 纯 macOS 26 Liquid Glass 组件：MenuBarPanel、UsageCard、SettingsPanel
│  │  │  └─ Assets.xcassets/
│  │  └─ scripts/
│  │     ├─ build-rust-ffi.sh     # 编译 aarch64-apple-darwin 静态库并生成 Swift 绑定
│  │     ├─ build.sh              # 本地 Debug 构建
│  │     └─ release.sh            # Developer ID 签名、Apple notarytool 公证、DMG 与 Sparkle appcast
│  └─ linux/                      # Layer 4C: Linux 扩展宿主预留骨架（Wayland / X11）
│     └─ README.md                # 明确接入规范，按需激活 Cargo member
├─ tools/
│  └─ sign-update/                # 纯 Rust Minisign 更新包签名与密钥生成工具（纳入根 Workspace）
├─ scripts/
│  ├─ check.ps1                   # Windows 本地一键 fmt + clippy + test
│  └─ check.sh                    # macOS / Linux 本地一键 fmt + clippy + test
├─ tests/
│  └─ fixtures/                   # 跨端共享脱敏测试夹具（JSON-RPC、Wham、agy CLI、CloudCode 响应样本）
├─ docs/
│  ├─ ARCHITECTURE_PLAN.md        # 本架构重构规范文档
│  ├─ DESIGN.md
│  ├─ RELEASE.md
│  └─ SECURITY.md
└─ .github/workflows/
   ├─ ci.yml                      # Push / PR 触发：Win11 x64 + macOS 26 arm64 + Ubuntu x64 矩阵检查
   └─ release.yml                 # v*.*.* 标签触发：构建双端签名产物并统一发布至 GitHub Release
```

---

## 三、现有代码向新架构的迁移与去重映射表

重构时严格按照下表合并去重，预计可消除 **约 2,600+ 行 Swift 侧重复业务与测试代码**，同时将 Windows 宿主拆解为高内聚的小模块（单文件均控制在 500 行以内）：

| 现有路径 | 重构后归属 | 处理动作说明 |
| --- | --- | --- |
| `native-windows/src/model.rs` + `native-macos/.../Core/Models.swift` | `crates/ai-gauge-core/src/model.rs` | **合并唯一保留**；统一枚举序列化与短板百分比算法 |
| `native-windows/src/codex/*` + `native-macos/.../Core/{AppServerClient,AuthJSONClient,UsageParser}.swift` | `crates/ai-gauge-core/src/providers/codex/` | **合并唯一保留**；子进程派生委托给 `ai-gauge-os` |
| `native-windows/src/gemini/*` + `native-macos/.../Core/{AgyCLIClient,GeminiOAuthClient,GeminiUsageParser}.swift` | `crates/ai-gauge-core/src/providers/antigravity/` | **合并唯一保留**；模块目录正式命名为 `antigravity` |
| `native-macos/.../Core/{CodexCommandResolver,GeminiCommandResolver}.swift` + Win 端路径探测逻辑 | `crates/ai-gauge-os/src/cli_resolver.rs` | **合并升级**为支持 Win / macOS / Linux 三端候选路径的纯函数探测器 |
| `native-windows/src/notifications.rs` + `native-macos/.../Core/{QuotaNotification,SynologyChatClient}.swift` | `crates/ai-gauge-core/src/notifications/` | **合并唯一保留**；抽出 `NotificationChannel` Trait 以便未来扩展系统原生通知或其他 Webhook |
| `native-windows/src/config.rs` + `storage.rs` + `native-macos/.../Services/AppStorage.swift` | `crates/ai-gauge-core/src/{config,storage}.rs` | **合并唯一保留**；统一 JSON Schema 与原子落盘逻辑 |
| `native-windows/src/presentation.rs` + `native-macos/.../Core/MenuBarPresentation.swift` | `crates/ai-gauge-core/src/presentation.rs` | **合并唯一保留**；统一生成状态栏文本、Tooltip、悬浮卡和详情页展示结构 |
| `native-windows/src/app.rs`（轮询/退避/合并部分）+ `native-macos/.../Services/UsageService.swift` | `crates/ai-gauge-core/src/scheduler.rs` | **合并唯一保留**为跨平台后台引擎 `GaugeEngine` |
| `native-windows/ui/*.slint` + `src/app/{callbacks,ui_bridge}.rs` + `assets/*` | `crates/ai-gauge-ui-slint/` | **抽离跨端共享**；解耦 Win32 API，通过 `DesktopShellAdapter` Trait 回调平台窗口动作 |
| `native-windows/src/windows/window.rs` + `updater.rs` + `main.rs` | `apps/windows/src/` | **保留并瘦身**为纯粹的 Windows 11 `x86_64` 宿主与自更新器 |
| `native-windows/src/windows/autostart.rs` | `crates/ai-gauge-os/src/autostart.rs` | 移入 OS 适配层（`#[cfg(target_os = "windows")]`），预留 Linux XDG `.desktop` 分支 |
| `native-macos/.../App/*` + `Views/*` + `Services/{LoginItemService,UpdaterService}.swift` | `apps/macos/AIGauge/` | **升级为全新 `AIGauge` 工程**；移除 `if #available(macOS 26.0, *)` 降级代码，纯血使用 Liquid Glass，状态由 `ai-gauge-ffi` 驱动 |
| `native-macos/Package.swift` + `Tests/CodexGaugeCoreTests/*` + `Core/JSONValue.swift` | *退役删除* | 核心测试全部迁入 `crates/ai-gauge-core/tests/`，由三端共跑 |

---

## 四、核心模块接口与数据契约设计

### 1. 插件化 AI 平台采集契约（`QuotaProvider` Trait）

在 `crates/ai-gauge-core/src/providers/mod.rs` 中定义统一扩展接口，消除散落在各处的 `match provider` 硬编码：

```rust
/// 单个平台的静态元数据声明
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderDescriptor {
    pub id: ProviderId,
    pub display_name: &'static str,
    pub menu_symbol: &'static str,       // 例如 Codex: "◎", Antigravity: "✦"
    pub default_command: &'static str,   // 例如 "codex" / "agy"
    pub supported_sources: &'static [SourcePreference],
}

/// 所有 AI 配额监控平台的统一插件契约
pub trait QuotaProvider: Send + Sync {
    /// 返回平台元数据
    fn descriptor(&self) -> ProviderDescriptor;

    /// 执行一次配额采集（内部封装首选源与回退源切换，绝不将凭据带出函数栈）
    fn collect_snapshot(&self, config: &ProviderItemConfig) -> ProviderSnapshot;

    /// 拉起本机登录引导流程，返回面向用户的脱敏提示文案
    fn launch_login(&self, config: &ProviderItemConfig) -> String;
}
```

**未来新增第 3 个平台（例如 Claude Code 或 Cursor）的标准 3 步流程**：
1. 在 `ProviderId` 枚举追加新变体，并在 `providers/<new_provider>/` 实现 `QuotaProvider` Trait；
2. 在 `ProviderRegistry::builtin()` 注册该实现，并放入脱敏响应夹具至 `tests/fixtures/`；
3. 在 `ai-gauge-ui-slint/assets/` 与 `apps/macos/.../Assets.xcassets` 放入一枚对应平台 SVG 图标——轮询、退避、配置开关、Synology Chat 恢复通知、顶部胶囊条、悬浮预览与分段切换 Tab 均自动生效。

### 2. 统一配置与运行时状态 Schema

#### `config.json`（统一结构，分区存放通用配置与各系统桌面外壳偏好）

```json
{
  "version": 1,
  "refreshIntervalSeconds": 60,
  "startOnBoot": false,
  "activeProvider": "codex",
  "providers": {
    "codex": {
      "enabled": true,
      "command": "codex",
      "preferredSource": "primary"
    },
    "antigravity": {
      "enabled": true,
      "command": "agy",
      "preferredSource": "primary"
    }
  },
  "quotaNotification": {
    "enabled": false,
    "botUrl": "",
    "userId": "",
    "fiveHourThreshold": 3,
    "sevenDayThreshold": 3
  },
  "update": {
    "checkOnStartup": true,
    "endpoint": "https://github.com/ydfk/ai-gauge/releases/latest/download/latest.json",
    "publicKey": ""
  },
  "desktop": {
    "windows": {
      "showTopOnStartup": true,
      "topBarDisplay": "summary",
      "topAlwaysOnTop": true,
      "topLockPosition": false,
      "oledShiftEnabled": false,
      "opacity": 0.92,
      "topX": null
    },
    "macos": {
      "menuBarDisplay": "summary"
    },
    "linux": {
      "showTopOnStartup": true,
      "topBarDisplay": "summary",
      "preferLayerShell": true
    }
  }
}
```

> **说明**：`preferredSource` 统一抽象为 `"primary"`（本地 CLI / App Server 优先，即 Codex `app-server`、Antigravity `agy` CLI）与 `"fallback"`（本地内存读取 OAuth / AuthJson 直连 API 优先），既直观又对未来新平台具备通用性。

#### `state.json`（三端统一的脱敏运行时状态）

```json
{
  "version": 1,
  "providers": {
    "codex": {
      "lastSnapshot": { "...": "脱敏后的 ProviderSnapshot" },
      "consecutiveFailures": 0,
      "lastSuccessAt": 1797240000,
      "notification": {
        "fiveHourArmed": false,
        "sevenDayArmed": false
      }
    }
  }
}
```

### 3. 统一失败降级与展示层契约（`presentation.rs`）

消除此前 Windows 与 macOS 在刷新失败时的展示分歧，在 `GaugeEngine` 中统一采用 **“保留上次成功数据 + 显式标记降级状态”** 策略：
- 当某平台本轮刷新失败（如网络波动 `RequestFailed`），且本地存在历史成功快照时：
  - 进度条、剩余百分比与重置时间继续展示上次成功数值（避免状态栏闪烁成 `--`）；
  - 状态文案明确提示 `“<平台名> 刷新失败，当前显示上次记录（HH:MM:SS）”`；
  - 指数退避统一按 `0 次 -> 配置间隔`、`1 次 -> 30s`、`2 次 -> 60s`、`3 次 -> 120s`、`>=4 次 -> 300s` 独立调度，某平台故障绝不拖慢其他启用平台。
- `ai-gauge-core::presentation` 直接产出面向全平台 UI 的纯展示结构体 `DashboardViewModel`：
  - `menu_bar_title: String`（如 `◎ 75% · ✦ 78%`，供 macOS 菜单栏与 Linux 状态栏直接绑定）
  - `tray_tooltip: String`（多行完整 5h/7d 摘要，供 Win11 托盘、macOS 菜单栏悬停 Tooltip、Linux SNI Tooltip 直接绑定）
  - `top_metrics: Vec<TopMetricVM>`（供 Win11 / Linux 顶部紧凑状态条绑定）
  - `hover_cards: Vec<HoverProviderVM>`（供 Win11 / Linux 无焦点悬浮卡绑定）
  - `provider_tabs: Vec<ProviderTabVM>` 与 `active_detail: ProviderDetailVM`（供三端主面板直接渲染，UI 层不再编写任何百分比截断、时间格式化或“待激活/无限”判断代码）。

---

## 五、各平台外壳与跨语言桥接详细设计

### 1. `ai-gauge-os` 三端系统差异映射表

| 系统能力 | Windows 11 (`x86_64`) | macOS 26.0+ (`arm64`) | Linux 扩展 (`x86_64` / `aarch64`) |
| --- | --- | --- | --- |
| **配置与状态目录** | `%APPDATA%\AIGauge\` | `~/Library/Application Support/AI Gauge/` | 配置 `~/.config/ai-gauge/`<br>状态 `~/.local/state/ai-gauge/` |
| **无窗静默子进程** | `CommandExt::creation_flags(CREATE_NO_WINDOW)` | 直接 `Command::new` + 补全 GUI 应用缺失的 `/opt/homebrew/bin`、`~/.local/bin` 等 PATH | 直接 `Command::new` + 补全 `~/.local/bin`、`/usr/local/bin` 等 PATH |
| **Codex 默认探测路径** | `%LOCALAPPDATA%\OpenAI\Codex\bin\codex.exe`、Store 包目录、`PATH` | `/Applications/{Codex,ChatGPT}.app/.../codex`、`/opt/homebrew/bin/codex`、`~/.local/bin/codex`、`PATH` | `~/.local/bin/codex`、`~/.npm-global/bin/codex`、`/usr/local/bin/codex`、`PATH` |
| **AGY 默认探测路径** | `~/.gemini/bin/agy.exe`、`%LOCALAPPDATA%\Programs\Antigravity\bin\agy.exe`、`PATH` | `~/.gemini/bin/agy`、`/Applications/Antigravity.app/Contents/Resources/app/bin/agy`、`/opt/homebrew/bin/agy`、`PATH` | `~/.gemini/bin/agy`、`~/.local/bin/agy`、`/opt/antigravity/bin/agy`、`/usr/bin/agy`、`PATH` |
| **开机自启** | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\AIGauge` | 外壳层调用 `SMAppService.mainApp` | `~/.config/autostart/ai-gauge.desktop` |

### 2. macOS 26.0+ 外壳与 UniFFI 静态桥接设计（`apps/macos`）

#### 全新工程标识规范
- **Xcode 工程路径**：`apps/macos/AIGauge.xcodeproj`（Scheme: `AIGauge`）
- **应用包名称**：`AI Gauge.app`（`EXECUTABLE_NAME = AIGauge`）
- **Bundle Identifier**：`com.ydfk.ai-gauge`
- **构建基线**：`MACOSX_DEPLOYMENT_TARGET = 26.0`，`SWIFT_VERSION = 6.0`，`ARCHS = arm64`
- **更新订阅地址**：`https://github.com/ydfk/ai-gauge/releases/latest/download/appcast.xml`
- **发布 DMG 命名**：`AI-Gauge-<version>-macOS-arm64.dmg`

#### UniFFI 跨语言契约（`crates/ai-gauge-ffi`）
采用基于过程宏的 `uniffi`（0.28+），无需手写任何 `unsafe` C 指针转换：

```rust
#[uniffi::export(callback_interface)]
pub trait GaugeEventListener: Send + Sync {
    /// 当任意平台刷新完成、配置变更或通知状态更新时，向 Swift 推送最新完整展示快照
    fn on_view_model_Changed(&self, vm: DashboardViewModel, config: AppConfig);
    /// 异步动作结果提示（如测试通知完成、拉起登录终端反馈）
    fn on_feedback(&self, kind: FeedbackKind, message: String);
}

#[derive(uniffi::Object)]
pub struct GaugeCoreHandle { /* 内部持有 Arc<GaugeEngine> */ }

#[uniffi::export]
impl GaugeCoreHandle {
    #[uniffi::constructor]
    pub fn new(listener: Box<dyn GaugeEventListener>) -> Arc<Self>;
    pub fn start(&self);
    pub fn refresh_all(&self);
    pub fn refresh_provider(&self, provider_id: String);
    pub fn select_provider(&self, provider_id: String);
    pub fn update_config(&self, config: AppConfig);
    pub fn trigger_active_login(&self);
    pub fn send_test_notification(&self);
    pub fn shutdown(&self);
}
```

#### 静态链接与 Apple 公证零摩擦策略
- `scripts/build-rust-ffi.sh` 执行 `cargo build -p ai-gauge-ffi --target aarch64-apple-darwin`（Release 时追加 `--release`），产出 **`libai_gauge_ffi.a` 静态库**，并调用 `uniffi-bindgen generate` 输出 `AIGaugeFFI.swift` 与 C Header 至 `apps/macos/Generated/`；
- Xcode Target 通过 `OTHER_LDFLAGS = ("-lai_gauge_ffi")` 将 Rust 核心直接静态编译进 `AI Gauge.app/Contents/MacOS/AIGauge` 主可执行文件；
- **关键优势**：应用包 `Frameworks/` 内仍然只有 `Sparkle.framework`，不引入任何未签名第三方 `.dylib`，彻底兼容现有的 Hardened Runtime、`codesign --strict` 与 Apple `notarytool` 自动公证流水线。

#### 纯血 macOS 26 Liquid Glass 视图层
- 直接使用 `glassEffect(Glass.regular.tint(...).interactive(...))`、`GlassEffectContainer` 与 `.buttonStyle(.glass)` / `.buttonStyle(.glassProminent)`，删除所有旧系统的 Material 降级判断；
- `AppViewModel.swift` 缩减至 120 行以内：仅实现 `GaugeEventListener`，将接收到的 `DashboardViewModel` 切回 `@MainActor` 更新 `@Published` 属性，并协调 `SMAppService` 登录自启与 `SPUStandardUpdaterController`（Sparkle 2）。

### 3. Windows 11 (`x86_64`) 外壳与共享 Slint UI 设计（`apps/windows`）

- **全新产物规范**：
  - Cargo package 名：`ai-gauge-windows`，输出二进制：`ai-gauge.exe`
  - 编译目标：仅 `x86_64-pc-windows-msvc`
  - 发布便携包命名：`AI.Gauge_<version>_x64.portable.zip`（配对 `.sig` 与 `latest.json`）
  - 默认更新清单地址：`https://github.com/ydfk/ai-gauge/releases/latest/download/latest.json`
- **共享 UI 与平台窗口解耦**：
  - `crates/ai-gauge-ui-slint` 封装全部 `.slint` 文件与 `SlintUiController`，并定义平台窗口操作回调接口 `DesktopWindowBackend`（置顶切换、位置锁定、横向拖拽开始、计算面板吸附位置、显示/隐藏鼠标穿透悬浮卡、触发检查/安装更新）；
  - `apps/windows/src/shell.rs` 实现 Win32 / DWM 专属的 `DesktopWindowBackend`（保留现有的 Per-Monitor V2 DPI 感知、`WS_EX_TOOLWINDOW` 隐藏任务栏图标、`WS_EX_TRANSPARENT | WS_EX_NOACTIVATE` 悬浮卡鼠标穿透、多显示器工作区边界吸附与 OLED 防烧屏微位移）。

### 4. Linux 未来扩展预留设计（`apps/linux`）

得益于 `ai-gauge-core` + `ai-gauge-os` + `ai-gauge-ui-slint` 已经完成了 90% 以上的工作，未来开启 Linux 支持时**无需重写一行采集逻辑或一条 `.slint` 界面代码**，仅需在 `apps/linux` 实现 Linux 版 `DesktopWindowBackend`：
1. **状态栏常驻托盘**：集成 `ksni`（纯 Rust 实现的 Freedesktop `StatusNotifierItem` DBus 协议），原生兼容 KDE Plasma、Waybar、Hyprland 顶栏及装有 AppIndicator 扩展的 GNOME；
2. **顶部胶囊条与悬浮卡适配**：
   - **Wayland 环境**（KDE / Hyprland / Sway）：通过 `smithay-client-toolkit` / `wlr-layer-shell` 将 `TopWidget` 挂载到屏幕 `Top` 边缘层，将 `HoverCardWindow` 设为空 Input Region 实现与 Win11 相同的鼠标穿透预览；
   - **GNOME / X11 回退模式**：GNOME Wayland 不开放 `wlr-layer-shell` 时，自动优雅回退为“顶栏托盘图标 + 点击弹出 `PanelWindow` 主面板”或 X11 `_NET_WM_WINDOW_TYPE_DOCK` 置顶模式；
3. **分发与自动更新**：构建 `AI-Gauge-<version>-linux-x86_64.AppImage`（可直接复用与 Windows 相同的 Minisign `latest.json` 签名校验自替换机制，在 `platforms` 字段新增 `"linux-x86_64"` 即可）及 `.deb` / `.rpm` 包。

---

## 六、Windows 11 与 macOS 26+ 双机协同工作流与 CI/CD 设计

### 1. `.gitattributes` 跨系统行尾防污染规范

在仓库根目录配置 `.gitattributes`，彻底解决 Windows 与 macOS 双机切换时的 `CRLF` / `LF` 混用及 Shell 脚本执行报错问题：

```gitattributes
* text=auto eol=lf

# Rust / Swift / Slint / Xcode / 配置文件强制 LF
*.rs text eol=lf
*.swift text eol=lf
*.slint text eol=lf
*.toml text eol=lf
*.yml text eol=lf
*.yaml text eol=lf
*.json text eol=lf
*.md text eol=lf
*.sh text eol=lf
*.xcconfig text eol=lf
*.plist text eol=lf
*.pbxproj text eol=lf

# Windows PowerShell 脚本保持 CRLF
*.ps1 text eol=crlf

# 二进制资源
*.png binary
*.ico binary
```

### 2. 双机交替开发日常规范

1. **Git 同步铁律**：在 Windows 11 或 macOS 26 任一设备上开始修改代码前，**必须先执行 `git pull --rebase`** 拉取远程最新提交，防止跨设备冲突。
2. **内核先行开发流**：
   - 任何涉及新平台接入、API 字段变更、通知阈值、文案格式化的需求，只在 `crates/ai-gauge-core` 或 `crates/ai-gauge-os` 中修改；
   - 在当前手头设备（无论是 Win11 还是 Mac）运行 `cargo test -p ai-gauge-core -p ai-gauge-os`，测试全绿即可提交。
3. **本地一键检查脚本**：
   - Windows 11：`.\scripts\check.ps1`（执行 `cargo fmt --check`、`cargo clippy --workspace -- -D warnings`、`cargo test --workspace`）
   - macOS 26+：`./scripts/check.sh`（执行上述 Rust Workspace 全量检查 + `./apps/macos/scripts/build-rust-ffi.sh` + `xcodebuild build`）

### 3. GitHub Actions 双工作流设计

#### 新增 `.github/workflows/ci.yml`（Push `main` 与 Pull Request 触发）
无需配置任何签名私钥即可运行，为您在单台设备开发时提供跨平台编译兜底：
- **`check-core-linux` (`ubuntu-latest`)**：验证 `ai-gauge-os`、`ai-gauge-core`、`ai-gauge-ui-slint`、`sign-update` 在 Linux 下的格式、Clippy 与全部单元测试（确保 Linux 兼容性永不退化）；
- **`check-windows-x64` (`windows-latest`)**：验证 Windows 11 `x86_64` 完整客户端编译与全量测试；
- **`check-macos-arm64` (`macos-26` / 内置 Xcode 26 Runner)**：编译 `ai-gauge-ffi` 静态库、生成 UniFFI Swift 绑定，并执行 `CODE_SIGNING_ALLOWED=NO` 的 `xcodebuild build`，自动校验 Swift 6 + Liquid Glass 视图层编译通过。

#### 升级 `.github/workflows/release.yml`（推送 `v*.*.*` 标签触发）
- **`windows-x64` Job**：构建 `AI.Gauge_<version>_x64.portable.zip`。若配置了 Minisign 私钥与公钥则自动签名并产出 `.sig` 与指向 `ydfk/ai-gauge` 的 `latest.json`。
- **`macos-arm64` Job**：使用 Xcode 26 先编译 `libai_gauge_ffi.a` Release 静态库，再归档导出 `AI Gauge.app`（`com.ydfk.ai-gauge`），完成 Developer ID 签名、Apple `notarytool` 公证装订，生成 `AI-Gauge-<version>-macOS-arm64.dmg` 与 Sparkle `appcast.xml`；
- **`release` Job**：将双端产物聚合发布至同一个 GitHub Release。

---

## 七、分阶段实施路线图与验收标准（后续开发执行清单）

后续正式启动重构开发时，按以下 4 个阶段推进，**每完成一个阶段均保持仓库可编译、测试全绿并独立提交**：

### 阶段 0：跨平台工程基建与全新品牌对齐
- **改造内容**：
  1. 添加根 `.gitattributes` 并规范化仓库行尾；
  2. 建立根级 `Cargo.toml` Workspace，将 `tools/sign-update` 迁至根 `tools/`；
  3. 新增三端矩阵检查 `.github/workflows/ci.yml`。
- **验收标准**：`cargo test --workspace` 通过，Git 工作区无换行符脏差异。

### 阶段 1：构建 `ai-gauge-os` 与 `ai-gauge-core` 统一业务内核
- **改造内容**：
  1. 建立 `crates/ai-gauge-os`，实现三端目录解析、无窗/PATH 补全子进程执行器与 CLI 路径探测纯函数；
  2. 建立 `crates/ai-gauge-core`，落地 `QuotaProvider` 插件架构，迁入 Codex 与 Antigravity 采集器、统一 `AppConfig` / `StateDocument` 原子存储、`GaugeEngine` 并发退避调度器、Synology Chat 通知模块及 `DashboardViewModel` 展示层；
  3. 将原 macOS Swift 侧的所有边界回归测试合并至 `crates/ai-gauge-core` 单元测试与 `tests/fixtures/`。
- **验收标准**：`cargo test -p ai-gauge-os -p ai-gauge-core` 在 Windows、macOS、Linux 三端均 100% 通过，且无任何 GUI 依赖。

### 阶段 2：构建 `ai-gauge-ui-slint` 并完成 `apps/windows`（Win11 x64）切换
- **改造内容**：
  1. 建立 `crates/ai-gauge-ui-slint`，抽离 `.slint` 组件与 `DesktopWindowBackend` 回调接口；
  2. 建立 `apps/windows`（仅面向 `x86_64-pc-windows-msvc`），接入 `GaugeEngine` + `ai-gauge-ui-slint`，保留 Win32/DWM 置顶胶囊条、鼠标穿透悬浮卡与 Minisign 自更新（切换至 `AI.Gauge_<version>_x64.portable.zip` 与 `ydfk/ai-gauge` 更新地址）。
  3. 移除旧 `native-windows/` 目录。
- **验收标准**：Windows 11 x64 下状态条拖拽、置顶、穿透悬浮预览、主面板切换、托盘控制与自更新校验全部正常运行。

### 阶段 3：构建 `ai-gauge-ffi` 并完成 `apps/macos`（macOS 26.0+）切换
- **改造内容**：
  1. 建立 `crates/ai-gauge-ffi`（UniFFI）与 `apps/macos/scripts/build-rust-ffi.sh`；
  2. 建立全新 `apps/macos/AIGauge.xcodeproj`（`PRODUCT_NAME = "AI Gauge"`、`PRODUCT_BUNDLE_IDENTIFIER = "com.ydfk.ai-gauge"`、`MACOSX_DEPLOYMENT_TARGET = 26.0`）；
  3. 移除旧 macOS 15–25 材质降级代码与全部重复的 Swift `Core/`、`UsageService`、`AppStorage` 代码，将纯 Liquid Glass 视图绑定至 `GaugeCoreHandle`；
  4. 更新 `.github/workflows/release.yml`、根 `README.md` 及 `docs/{DESIGN,RELEASE,SECURITY}.md`，移除旧 `native-macos/` 目录。
- **验收标准**：macOS 26+ 下 `xcodebuild` 编译通过，菜单栏图标/短板摘要/悬停 Tooltip、Liquid Glass 弹出面板、登录自启与 Sparkle 2 公证打包脚本全部验证通过。

### 阶段 4（后续按需启动）：落地 `apps/linux` 客户端
- **改造内容**：激活 `apps/linux`，接入 `ai-gauge-core` + `ai-gauge-ui-slint` + `ksni` 托盘 + Wayland Layer-Shell / X11 置顶窗口后端，并在 `release.yml` 增加 Linux AppImage / `.deb` 打包任务。
- **验收标准**：主流 Linux 桌面（KDE Wayland / Hyprland / Ubuntu GNOME）可常驻显示配额并打开主面板。
