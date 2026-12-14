# 使用 Xcode 在本机安装与更新

本文适用于只在自己的 Mac（macOS 26.0+ Apple Silicon）上使用 AI Gauge、不制作公开安装包的场景。

## 1. 第一次配置

确保本机已安装 Rust 工具链并添加 `aarch64-apple-darwin` 目标：

```bash
rustup target add aarch64-apple-darwin
```

在 `apps/macos` 目录打开工程：

```bash
open AIGauge.xcodeproj
```

Xcode 打开后：

1. 在左侧项目导航中选择蓝色的 `AIGauge` 工程。
2. 在 Targets 中选择 `AIGauge`。
3. 打开 **Signing & Capabilities**，勾选 **Automatically manage signing** 并选择自己的 Team。
4. 默认 Bundle Identifier 是 `com.ydfk.ai-gauge`。请不要随意修改它，否则 macOS 会将其视为不同应用并影响登录自启注册。

## 2. 开发和测试

在 Xcode 中按 `Command + R`，Build Phase 会自动执行 `scripts/build-rust-ffi.sh` 编译 Rust 静态内核并更新 Swift 绑定，然后启动纯 Liquid Glass 原生菜单栏应用。

命令行构建未签名 Debug 版本：

```bash
./apps/macos/scripts/build.sh
```

调试产物位于：

```text
apps/macos/DerivedData/Build/Products/Debug/AI Gauge.app
```

## 3. 生成本机长期使用的 Release 版并安装到 Applications

1. 在 Xcode 中选择 **Product → Archive**。
2. Archive 完成后在 Organizer 中点击 **Distribute App → Custom → Copy App** 导出 `AI Gauge.app`。
3. 退出当前正在运行的 AI Gauge，将新导出的 `AI Gauge.app` 拖入 `/Applications` 覆盖安装。
4. 本地配置与状态保存在 `~/Library/Application Support/AI Gauge/`，覆盖 `.app` 不会丢失设置。
