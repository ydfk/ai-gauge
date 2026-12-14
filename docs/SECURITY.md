# Security

AI Gauge 只在用户本机查询与展示已启用 AI 平台的配额用量，并由统一的 `ai-gauge-core` 执行全部认证文件读取与网络请求：
- **Codex**：优先使用本机 `codex app-server`，失败时才在后端内存中读取 Codex OAuth 登录状态并请求用量接口。
- **Antigravity**：优先静默调用本机 `agy usage --json`，不可用时才在后端内存中读取 `$GEMINI_CLI_HOME/oauth_creds.json` 或 `~/.gemini/oauth_creds.json` 中的访问凭据请求配额与订阅层级接口（`retrieveUserQuotaSummary` / `loadCodeAssist`）。

## 安全边界

- 不保存完整 `auth.json` 或 `oauth_creds.json`
- 不保存 `access_token`、`refresh_token`、Cookie 或认证请求头
- 不把认证字段跨 UniFFI 边界传给 macOS 外壳、Slint UI、配置文件、快照文件或日志
- 不记录 `app-server`、`agy` CLI 原始输出、账号邮箱或完整唯一 ID
- 不抓取网页或浏览器 Cookie
- 不上传账号、用量、配置、快照或日志
- 不调用 `account/rateLimitResetCredit/consume`

## 本地数据

各平台遵循统一 JSON Schema（`config.json` 与脱敏 `state.json`），存储路径遵循各自系统规范：

- **Windows 11**：`%APPDATA%\AIGauge\`（`config.json`、`state.json`、`update.log`）
- **macOS 26.0+**：`~/Library/Application Support/AI Gauge/`（`config.json`、`state.json`）
- **Linux（预留）**：`$XDG_CONFIG_HOME/ai-gauge/config.json`（默认 `~/.config/ai-gauge/`）与 `$XDG_STATE_HOME/ai-gauge/state.json`（默认 `~/.local/state/ai-gauge/`）

字段缺失、命令不存在或用户未登录时，客户端应显示未知或对应状态，不应崩溃，也不应把底层响应或 CLI 输出带入错误信息。

## 日志要求

日志不得包含 Token、Cookie、OAuth 凭据、Authorization 请求头、认证文件原文或服务端/CLI 原始响应。更新与请求错误只记录 `network`、`invalid_auth`、`manifest`、`signature_invalid` 等稳定类别。

## 报告问题

提交安全问题时请只提供复现步骤、版本、平台和脱敏错误类别。不要在 Issue、截图或附件中上传认证文件和任何凭据。
