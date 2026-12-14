# 原生 macOS 发布

macOS 客户端通过 GitHub Actions 发布仅支持 Apple Silicon（macOS 26.0+）的 ARM64 DMG，并使用 Sparkle `appcast.xml` 提供应用内自动更新。

## 发布安全链路

- Developer ID Application 签名用于证明应用来自已验证的 Apple Developer 团队。
- Apple 公证扫描发布内容，并把可供 Gatekeeper 验证的票据装订到 DMG。
- Sparkle Ed25519 签名保护应用内更新包，防止更新资源被替换。

## GitHub Actions 发布

推送 `v*.*.*` 标签后，[release 工作流](../../../.github/workflows/release.yml)会：

1. 使用标签设置应用版本，使用 Actions 运行编号设置构建号。
2. 先调用 `scripts/build-rust-ffi.sh` 编译 `aarch64-apple-darwin` Release 静态库 `libai_gauge_ffi.a` 与 Swift 绑定。
3. 仅构建 `arm64` Release 归档（`AI Gauge.app`）。
4. 创建带 Applications 快捷方式的 APFS/LZFSE DMG。
5. 签名、公证并装订 DMG。
6. 使用 Sparkle 私钥签署 DMG 并生成 `appcast.xml`。
7. 将 macOS 与 Windows 产物发布到同一个 GitHub Release。

第一次配置 Apple Developer 证书、公证 API Key、Sparkle 密钥和 GitHub Secrets/Variables 时，请完整执行 [GitHub Actions macOS 发布配置指南](GITHUB_ACTIONS_RELEASE.md)。

## 本地执行发布脚本

CI 与本地共用 `apps/macos/scripts/release.sh`。脚本要求：

- 本机已安装 Rust 工具链与 `aarch64-apple-darwin` 编译目标。
- 本机钥匙串存在 Developer ID Application 证书及私钥。
- `Config/Local.xcconfig` 包含 Sparkle 公钥。
- 已设置 Apple Team ID、公证 Team API Key 路径、Key ID 和 Issuer ID。
- Sparkle 私钥存在于钥匙串，或通过 `SPARKLE_PRIVATE_KEY` 环境变量传入。

脚本生成：

```text
apps/macos/build/update/AI-Gauge-<version>-macOS-arm64.dmg
apps/macos/build/update/appcast.xml
```

稳定版本的 feed 固定为：

```text
https://github.com/ydfk/ai-gauge/releases/latest/download/appcast.xml
```

## 发布验收

```bash
xcrun stapler validate AI-Gauge-<version>-macOS-arm64.dmg

spctl --assess \
  --type open \
  --context context:primary-signature \
  --verbose=2 \
  AI-Gauge-<version>-macOS-arm64.dmg
```
