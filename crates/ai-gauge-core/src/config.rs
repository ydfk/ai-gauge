use serde::{Deserialize, Serialize};

use crate::{
    model::{format_plan_name, ProviderId, SourcePreference},
    notifications::NotificationConfig,
};

const DEFAULT_UPDATE_ENDPOINT: &str =
    "https://github.com/ydfk/ai-gauge/releases/latest/download/latest.json";

/// 统一跨平台应用配置（v1）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub version: u32,
    pub refresh_interval_seconds: u64,
    pub start_on_boot: bool,
    pub active_provider: ProviderId,
    pub providers: ProvidersConfig,
    pub quota_notification: NotificationConfig,
    pub update: UpdateConfig,
    pub desktop: DesktopConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProvidersConfig {
    pub codex: ProviderItemConfig,
    #[serde(alias = "gemini")]
    pub antigravity: ProviderItemConfig,
}

impl Default for ProvidersConfig {
    fn default() -> Self {
        Self {
            codex: ProviderItemConfig::default_for(ProviderId::Codex),
            antigravity: ProviderItemConfig::default_for(ProviderId::Antigravity),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProviderItemConfig {
    pub enabled: bool,
    pub command: String,
    pub preferred_source: SourcePreference,
    #[serde(default)]
    pub plan_override: String,
}

impl Default for ProviderItemConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            command: String::new(),
            preferred_source: SourcePreference::Primary,
            plan_override: String::new(),
        }
    }
}

impl ProviderItemConfig {
    pub fn default_for(provider: ProviderId) -> Self {
        match provider {
            ProviderId::Codex => Self {
                enabled: true,
                command: "codex".to_string(),
                preferred_source: SourcePreference::Primary,
                plan_override: String::new(),
            },
            ProviderId::Antigravity => Self {
                enabled: true,
                command: "agy".to_string(),
                preferred_source: SourcePreference::Primary,
                plan_override: String::new(),
            },
        }
    }
}

/// 状态条 / 菜单栏展示密度
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayMode {
    #[default]
    #[serde(alias = "five-and-seven", alias = "five-hour")]
    Summary,
    IconOnly,
}

/// 更新检查与公钥配置
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateConfig {
    pub check_on_startup: bool,
    pub endpoint: String,
    pub public_key: String,
}

impl UpdateConfig {
    fn bundled_public_key() -> &'static str {
        option_env!("AI_GAUGE_UPDATER_PUBKEY")
            .or(option_env!("CODEX_GAUGE_UPDATER_PUBKEY"))
            .unwrap_or_default()
            .trim()
    }

    pub fn verification_key(&self) -> &str {
        self.key_for_endpoint(Self::bundled_public_key())
    }

    fn key_for_endpoint<'a>(&'a self, bundled: &'a str) -> &'a str {
        // 旧配置可能保留其他更新源的公钥。官方源固定使用构建时内置的公钥，验签失败不换钥重试。
        if self.endpoint.trim() == DEFAULT_UPDATE_ENDPOINT && !bundled.is_empty() {
            bundled
        } else {
            self.public_key.trim()
        }
    }
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            check_on_startup: true,
            endpoint: DEFAULT_UPDATE_ENDPOINT.to_string(),
            public_key: Self::bundled_public_key().to_string(),
        }
    }
}

/// 分平台桌面外壳个性化设置
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopConfig {
    pub windows: WindowsDesktopConfig,
    pub macos: MacosDesktopConfig,
    pub linux: LinuxDesktopConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct WindowsDesktopConfig {
    pub show_top_on_startup: bool,
    pub top_bar_display: DisplayMode,
    pub top_always_on_top: bool,
    pub top_lock_position: bool,
    pub oled_shift_enabled: bool,
    pub opacity: f32,
    pub top_x: Option<i32>,
}

impl Default for WindowsDesktopConfig {
    fn default() -> Self {
        Self {
            show_top_on_startup: true,
            top_bar_display: DisplayMode::Summary,
            top_always_on_top: true,
            top_lock_position: false,
            oled_shift_enabled: false,
            opacity: 0.92,
            top_x: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct MacosDesktopConfig {
    pub menu_bar_display: DisplayMode,
}

impl Default for MacosDesktopConfig {
    fn default() -> Self {
        Self {
            menu_bar_display: DisplayMode::Summary,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LinuxDesktopConfig {
    pub show_top_on_startup: bool,
    pub top_bar_display: DisplayMode,
    pub top_always_on_top: bool,
    pub top_lock_position: bool,
    pub oled_shift_enabled: bool,
    pub opacity: f32,
    pub top_x: Option<i32>,
    pub prefer_layer_shell: bool,
}

impl Default for LinuxDesktopConfig {
    fn default() -> Self {
        Self {
            show_top_on_startup: true,
            top_bar_display: DisplayMode::Summary,
            top_always_on_top: true,
            top_lock_position: false,
            oled_shift_enabled: false,
            opacity: 0.92,
            top_x: None,
            prefer_layer_shell: true,
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: 1,
            refresh_interval_seconds: 60,
            start_on_boot: false,
            active_provider: ProviderId::Codex,
            providers: ProvidersConfig::default(),
            quota_notification: NotificationConfig::default(),
            update: UpdateConfig::default(),
            desktop: DesktopConfig::default(),
        }
    }
}

impl AppConfig {
    pub fn normalize(&mut self) {
        self.version = 1;
        self.refresh_interval_seconds = self.refresh_interval_seconds.clamp(30, 3600);
        self.quota_notification.five_hour_threshold =
            self.quota_notification.five_hour_threshold.min(99);
        self.quota_notification.seven_day_threshold =
            self.quota_notification.seven_day_threshold.min(99);
        self.desktop.windows.opacity = self.desktop.windows.opacity.clamp(0.68, 1.0);
        self.desktop.linux.opacity = self.desktop.linux.opacity.clamp(0.68, 1.0);

        normalize_command(&mut self.providers.codex.command, "codex");
        normalize_command(&mut self.providers.antigravity.command, "agy");
        normalize_plan_override(&mut self.providers.codex.plan_override);
        normalize_plan_override(&mut self.providers.antigravity.plan_override);
        // Antigravity 仅使用本机 AGY CLI 采集，不再提供旧版 OAuth API 数据源切换
        self.providers.antigravity.preferred_source = SourcePreference::Primary;

        let enabled = self.enabled_providers();
        if !enabled.is_empty() && !enabled.contains(&self.active_provider) {
            self.active_provider = enabled[0];
        }

        if self.update.endpoint.trim().is_empty() {
            self.update.endpoint = DEFAULT_UPDATE_ENDPOINT.to_string();
        } else {
            self.update.endpoint = self.update.endpoint.trim().to_string();
        }
        if self.update.public_key.trim().is_empty() {
            self.update.public_key = UpdateConfig::bundled_public_key().to_string();
        }
    }

    pub fn enabled_providers(&self) -> Vec<ProviderId> {
        ProviderId::ALL
            .into_iter()
            .filter(|provider| self.is_enabled(*provider))
            .collect()
    }

    pub fn is_enabled(&self, provider: ProviderId) -> bool {
        self.provider_config(provider).enabled
    }

    pub fn provider_config(&self, provider: ProviderId) -> &ProviderItemConfig {
        match provider {
            ProviderId::Codex => &self.providers.codex,
            ProviderId::Antigravity => &self.providers.antigravity,
        }
    }

    pub fn provider_config_mut(&mut self, provider: ProviderId) -> &mut ProviderItemConfig {
        match provider {
            ProviderId::Codex => &mut self.providers.codex,
            ProviderId::Antigravity => &mut self.providers.antigravity,
        }
    }
}

fn normalize_command(command: &mut String, default_value: &str) {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        *command = default_value.to_string();
    } else {
        *command = trimmed.to_string();
    }
}

fn normalize_plan_override(plan: &mut String) {
    let trimmed = plan.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") || trimmed == "自动" {
        plan.clear();
    } else {
        *plan = format_plan_name(trimmed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_updates_ignore_stale_keys_without_overwriting_custom_settings() {
        let mut update = UpdateConfig {
            public_key: "custom-key".into(),
            ..Default::default()
        };
        assert_eq!(update.key_for_endpoint("bundled-key"), "bundled-key");
        assert_eq!(update.public_key, "custom-key");
        update.endpoint = "https://example.com/latest.json".into();
        assert_eq!(update.key_for_endpoint("bundled-key"), "custom-key");
        update.endpoint = DEFAULT_UPDATE_ENDPOINT.into();
        assert_eq!(update.key_for_endpoint("bundled-key"), "bundled-key");
    }

    #[test]
    fn builds_without_bundled_key_keep_explicit_configuration() {
        let mut update = UpdateConfig {
            public_key: " configured-key\r\n".into(),
            ..Default::default()
        };
        assert_eq!(update.key_for_endpoint(""), "configured-key");
        update.public_key.clear();
        assert_eq!(update.key_for_endpoint(""), "");
    }

    #[test]
    fn normalizes_bounds_commands_and_active_provider() {
        let mut config = AppConfig {
            refresh_interval_seconds: 5,
            active_provider: ProviderId::Codex,
            ..Default::default()
        };
        config.providers.codex.enabled = false;
        config.providers.codex.command = "   ".to_string();
        config.desktop.windows.opacity = 0.2;
        config.quota_notification.five_hour_threshold = 150;

        config.normalize();

        assert_eq!(config.refresh_interval_seconds, 30);
        assert_eq!(config.providers.codex.command, "codex");
        assert_eq!(config.active_provider, ProviderId::Antigravity);
        assert_eq!(config.desktop.windows.opacity, 0.68);
        assert_eq!(config.quota_notification.five_hour_threshold, 99);
        assert_eq!(config.update.endpoint, DEFAULT_UPDATE_ENDPOINT);
    }

    #[test]
    fn supports_legacy_source_and_provider_aliases() {
        let mut config: AppConfig = serde_json::from_str(
            r#"{
                "activeProvider": "gemini",
                "providers": {
                    "codex": { "enabled": true, "command": "codex", "preferredSource": "api" },
                    "gemini": { "enabled": true, "command": "custom-agy", "preferredSource": "cli" }
                }
            }"#,
        )
        .unwrap();
        config.normalize();

        assert_eq!(config.active_provider, ProviderId::Antigravity);
        assert_eq!(
            config.providers.codex.preferred_source,
            SourcePreference::Fallback
        );
        assert_eq!(
            config.providers.antigravity.preferred_source,
            SourcePreference::Primary
        );
        assert_eq!(config.providers.antigravity.command, "custom-agy");
    }

    #[test]
    fn normalizes_plan_override_and_forces_antigravity_cli_source() {
        let mut config = AppConfig::default();
        config.providers.antigravity.preferred_source = SourcePreference::Fallback;
        config.providers.antigravity.plan_override = " pro ".to_string();
        config.providers.codex.plan_override = "auto".to_string();

        config.normalize();

        assert_eq!(
            config.providers.antigravity.preferred_source,
            SourcePreference::Primary
        );
        assert_eq!(config.providers.antigravity.plan_override, "Pro");
        assert_eq!(config.providers.codex.plan_override, "");

        config.providers.antigravity.plan_override = "自动".to_string();
        config.normalize();
        assert_eq!(config.providers.antigravity.plan_override, "");
    }
}
