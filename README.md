<p align="center">
  <img src="native-windows/assets/app-logo.png" width="88" alt="AI Gauge logo" />
</p>

# AI Gauge

AI Gauge（原 Codex Gauge）是一个轻量的本机多 AI 平台配额监控工具，首批支持 **Codex** 与 **Antigravity（5 小时 / 7 天限额体系）**。仓库包含 Windows 与 macOS 两套纯原生客户端，不需要 Node.js、WebView 或前端构建工具链。

## 平台

| 平台 | 技术 | 形态 | 状态 |
| --- | --- | --- | --- |
| Windows 10/11 x64 | Rust、Slint、windows-rs | 顶部状态条、无焦点悬浮预览浮窗、统一详情/设置面板、系统托盘 | 可开发与发布 |
| macOS 15+（Apple Silicon） | Swift、SwiftUI、AppKit | 菜单栏状态项（带悬停详情提示）与弹出面板 | 可开发与发布 |

两个客户端分别维护代码、配置和更新机制，但遵循相同的数据与安全边界：
- **Codex**：优先读取本机 `codex app-server`，不可用时才在后端内存中使用 Codex OAuth 登录状态查询用量；
- **Antigravity**：优先静默执行本机 `agy usage --json`，不可用时才在后端内存中读取 `~/.gemini/oauth_creds.json` 查询配额摘要与订阅层级（`Free` / `Plus` / `Pro` / `Ultra`）；
- 认证凭据与 Token 不会进入 UI、配置、快照或日志。

## 功能

- **多平台监控与独立开关**：支持 Codex 与 Antigravity，设置页可单独手动开启或关闭任一平台（关闭后停止后台轮询并隐藏展示）
- **5 小时与 7 天双窗口配额**：展示剩余比例、已用比例、重置时间（未激活的 100% 周期展示“待激活”）、套餐计划（如 `Plus` / `Pro` / `Ultra`）及附属详情（Codex 重置券 / Antigravity 其他模型组额度）
- **顶部精简状态条 + 悬浮预览**：状态条以平台图标 + 最低剩余短板紧凑并排展示；Windows 鼠标悬停在状态条上方时自动弹出无焦点置顶悬浮卡展示完整 5h/7d 明细，macOS 菜单栏悬停显示多行详情提示
- **独立刷新与故障退避**：各平台独立并发刷新、独立失败退避，互不阻塞
- **额度恢复通知（Synology Chat）**：支持各平台独立记录 5h/7d 阈值等待与恢复提醒
- **优雅降级与平滑迁移**：自动将旧版 `CodexGaugeNative` / `Codex Gauge Native` 配置、快照与自启项迁移至 `AIGauge` / `AI Gauge`

## Windows 开发

要求 Windows 10/11 与 Rust 1.85+：

```powershell
.\native-windows\scripts\dev.ps1
.\native-windows\scripts\check.ps1
.\native-windows\scripts\build.ps1
```

发布产物位于 `native-windows/dist/`。更多说明见 [native-windows/README.md](native-windows/README.md)。

## macOS 开发

要求 macOS 15+ 与 Xcode 26+：

```bash
cd native-macos
./scripts/build.sh
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer swift test
```

也可以直接打开 `native-macos/CodexGaugeNative.xcodeproj`。更多说明见 [native-macos/README.md](native-macos/README.md)。

## 自动更新

`v*.*.*` 标签会构建 Windows x64 与 macOS ARM64，更新源地址继续沿用 `ydfk/codex-gauge` 发布流。完整配置见 [发布说明](docs/RELEASE.md)和 [macOS GitHub Actions 配置指南](native-macos/docs/GITHUB_ACTIONS_RELEASE.md)。

## 安全

- 不保存 `access_token`、`refresh_token`、Cookie 或完整 `auth.json` / `oauth_creds.json`
- 不把认证字段传给 UI 或日志
- 不上传用量、配置、快照或诊断数据
- 不抓取网页或浏览器 Cookie
- 不调用重置次数消耗接口

详见 [安全说明](docs/SECURITY.md)。

## 目录

```text
codex-gauge/
├─ native-windows/          # Rust + Slint + windows-rs
├─ native-macos/            # SwiftUI + AppKit + Sparkle
├─ tests/fixtures/          # 跨端共享脱敏测试夹具
├─ .github/workflows/       # Windows x64 与 macOS ARM64 发布
├─ docs/                    # 设计、安全与发布说明
├─ README.md
├─ RELEASE.md
└─ SECURITY.md
```

## License

本仓库暂未声明开源许可证。在添加许可证前，默认保留全部权利。
