# 使用 GitHub Actions 发布 macOS ARM64 DMG

本文说明如何配置 GitHub Actions，为 `apps/macos` 自动构建基于 macOS 26.0+ 与 Rust UniFFI 静态链接内核的 `arm64` 签名公证 DMG 与 Sparkle 更新流。

## 需要准备的 GitHub 配置

| 类型 | 名称 | 用途 |
| --- | --- | --- |
| Secret | `MACOS_CERTIFICATE_P12_BASE64` | Developer ID Application 证书与私钥导出的 `.p12`（Base64 编码） |
| Secret | `MACOS_CERTIFICATE_PASSWORD` | 导出 `.p12` 时设置的密码 |
| Secret | `APPLE_NOTARY_API_KEY_P8` | App Store Connect Team API Key 的 `.p8` 完整内容 |
| Secret | `SPARKLE_PRIVATE_KEY` | Sparkle 导出的 Ed25519 私钥 |
| Variable | `APPLE_TEAM_ID` | Apple Developer Team ID |
| Variable | `APPLE_NOTARY_KEY_ID` | App Store Connect Team API Key 的 Key ID |
| Variable | `APPLE_NOTARY_ISSUER_ID` | App Store Connect API 的 Issuer ID |
| Variable | `SPARKLE_PUBLIC_ED_KEY` | 与 Sparkle 私钥配对的 Ed25519 公钥 |

## 核心配置步骤

1. 在 Xcode 26 环境下先解析 Sparkle 依赖：
   ```bash
   DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer \
     xcodebuild \
     -project apps/macos/AIGauge.xcodeproj \
     -scheme AIGauge \
     -derivedDataPath apps/macos/DerivedData \
     -resolvePackageDependencies
   ```
2. 生成 Sparkle Ed25519 密钥对（以全新 Bundle ID `com.ydfk.ai-gauge` 为账户）：
   ```bash
   apps/macos/DerivedData/SourcePackages/artifacts/sparkle/Sparkle/bin/generate_keys \
     --account com.ydfk.ai-gauge
   ```
3. 将公钥写入仓库 Variable `SPARKLE_PUBLIC_ED_KEY`，私钥通过临时文件导入 Secret `SPARKLE_PRIVATE_KEY`。
4. 按 Apple 官方流程生成 `Developer ID Application` `.p12` 证书与 App Store Connect Team API Key `.p8` 并写入上述 Secrets/Variables。
5. 推送 `v*.*.*` 标签触发 `.github/workflows/release.yml`：
   ```bash
   git tag v0.2.0
   git push origin v0.2.0
   ```

## 产物验收

工作流最终在 GitHub Release 生成：
- `AI-Gauge-<version>-macOS-arm64.dmg`
- `appcast.xml`

安装后可通过以下命令校验静态链接架构与签名状态：

```bash
codesign --deep --strict --verify --verbose=2 "/Applications/AI Gauge.app"
spctl --assess --type execute --verbose=2 "/Applications/AI Gauge.app"
lipo -archs "/Applications/AI Gauge.app/Contents/MacOS/AIGauge"
```
