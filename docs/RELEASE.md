# Release

Windows 与 macOS 共用 Rust 核心，但使用各自平台原生的打包、签名与更新链路。版本遵循 SemVer，两套更新清单不可互换。

## Windows 11 x64

本地检查与构建：

```powershell
.\scripts\check.ps1
.\apps\windows\scripts\build.ps1
```

推送 `v*.*.*` 标签会触发 `.github/workflows/release.yml`：

```powershell
git tag v0.2.0
git push origin v0.2.0
```

应用内更新签名为可选配置（同时兼容 `WINDOWS_*` 与历史 `NATIVE_WINDOWS_*` 变量名）：

| 类型 | 名称 | 用途 |
| --- | --- | --- |
| Secret | `WINDOWS_SIGNING_PRIVATE_KEY` | 完整 Minisign 私钥内容 |
| Secret | `WINDOWS_SIGNING_PRIVATE_KEY_PASSWORD` | 私钥密码；无密码时可留空 |
| Variable 或 Secret | `WINDOWS_UPDATER_PUBKEY` | 编译进客户端的 Minisign 公钥 |

可使用仓库内工具生成无密码密钥对：

```powershell
$keyDir = Join-Path $env:USERPROFILE ".ai-gauge\signing"
New-Item -ItemType Directory -Force $keyDir | Out-Null
cargo run --package sign-update --example generate-key --release --locked -- `
  "$keyDir\windows-updater.key" "$keyDir\windows-updater.pub"
```

未配置签名时，工作流仍会构建并发布 Windows x64 标准安装包与便携版 ZIP，但不会生成 `.sig` 和 `latest.json`，应用内更新暂不可用。

配置完整时，工作流使用 `tools/sign-update` 分别签名并发布：

- `AI.Gauge_<version>_x64-setup.exe` 与对应 `.sig`（每用户 Inno Setup 标准安装向导，免 UAC，支持静默升级并自动重启）
- `AI.Gauge_<version>_x64.portable.zip` 与对应 `.zip.sig`（签名覆盖整个压缩包，根目录只包含 `ai-gauge.exe`）
- `latest.json`（`windows-x86_64-installer` 指向安装包，`windows-x86_64-portable` 与兼容键 `windows-x86_64` 指向同一份 ZIP）

GitHub 最新正式 Release 保存更新清单。客户端在运行时通过同目录是否存在 `unins000.exe`（或 `.installed` 标记）自动识别安装版与便携版，请求 `releases/latest/download/latest.json` 并只安装通过 Minisign 签名校验的对应形态资产。

首次使用便携版时，解压到独立目录后运行 `ai-gauge.exe`。自动更新先验证 ZIP 签名，再提取根目录的主程序，替换当前可执行文件并重启。客户端仍兼容旧版 `.portable.exe` 更新包。

## macOS 26.0+ (ARM64)

macOS job 仅构建 Apple Silicon `arm64`，先编译 `libai_gauge_ffi.a` 静态库并生成 Swift 绑定，再归档生成带 Applications 快捷方式的 DMG。工作流使用 Developer ID Application 签名、Apple `notarytool` 公证并装订 DMG，再用 Sparkle Ed25519 私钥生成 `appcast.xml`。

macOS 发布要求以下 GitHub Actions 配置：

| 类型 | 名称 |
| --- | --- |
| Secret | `MACOS_CERTIFICATE_P12_BASE64` |
| Secret | `MACOS_CERTIFICATE_PASSWORD` |
| Secret | `APPLE_NOTARY_API_KEY_P8` |
| Secret | `SPARKLE_PRIVATE_KEY` |
| Variable | `APPLE_TEAM_ID` |
| Variable | `APPLE_NOTARY_KEY_ID` |
| Variable | `APPLE_NOTARY_ISSUER_ID` |
| Variable | `SPARKLE_PUBLIC_ED_KEY` |

工作流生成：

- `AI-Gauge-<version>-macOS-arm64.dmg`
- `appcast.xml`

详细配置步骤见 [macOS GitHub Actions 发布配置指南](../apps/macos/docs/GITHUB_ACTIONS_RELEASE.md)。实现与验收边界见 [macOS 发布说明](../apps/macos/docs/RELEASE.md)。

## 发布验收

- Windows：从旧版本执行检查、下载、签名校验、替换和重启
- macOS：验证 `codesign`、`spctl`、公证状态，并从旧版本完成 Sparkle 更新
- Release 不包含私钥、认证文件、Token、Cookie、配置或本地日志
- 清单中的版本、平台和下载 URL 与实际资产一致
