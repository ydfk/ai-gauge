use serde::{Deserialize, Serialize};

use crate::model::ProviderId;

const DEFAULT_UPDATE_ENDPOINT: &str =
    "https://github.com/ydfk/codex-gauge/releases/latest/download/latest.json";
const LEGACY_UPDATE_ENDPOINT: &str =
    "https://github.com/ydfk/codex-gauge/releases/download/native-latest/latest-native-windows.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct AppConfig {
    pub version: u32,
    pub start_on_boot: bool,
    pub show_top_on_startup: bool,
    pub top_bar_display: TopBarDisplay,
    pub top_always_on_top: bool,
    pub top_lock_position: bool,
    pub oled_shift_enabled: bool,
    pub opacity: f32,
    pub refresh_interval_seconds: u64,
    pub active_provider: ProviderId,
    pub providers: ProvidersConfig,
    pub update: UpdateConfig,
    pub windows: WindowPositions,
    pub quota_notification: crate::notifications::NotificationConfig,
    // 兼容旧版 v3 扁平字段，仅反序列化时读取并在 normalize 中迁移。
    #[serde(default, skip_serializing)]
    pub preferred_provider: Option<ProviderPreference>,
    #[serde(default, skip_serializing)]
    pub codex_command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct ProvidersConfig {
    pub codex: CodexProviderConfig,
    #[serde(alias = "gemini")]
    pub antigravity: AntigravityProviderConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct CodexProviderConfig {
    pub enabled: bool,
    pub command: String,
    pub preferred_source: ProviderPreference,
}

impl Default for CodexProviderConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            command: "codex".to_string(),
            preferred_source: ProviderPreference::AppServer,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct AntigravityProviderConfig {
    pub enabled: bool,
    pub command: String,
    pub preferred_source: GeminiSourcePreference,
}

impl Default for AntigravityProviderConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            command: "agy".to_string(),
            preferred_source: GeminiSourcePreference::Cli,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderPreference {
    AppServer,
    Api,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum GeminiSourcePreference {
    Cli,
    Api,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TopBarDisplay {
    Summary,
    FiveAndSeven,
    FiveHour,
    IconOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateConfig {
    pub check_on_startup: bool,
    pub endpoint: String,
    pub public_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WindowPositions {
    pub top_x: Option<i32>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: 4,
            start_on_boot: false,
            show_top_on_startup: true,
            top_bar_display: TopBarDisplay::Summary,
            top_always_on_top: true,
            top_lock_position: false,
            oled_shift_enabled: false,
            opacity: 0.92,
            refresh_interval_seconds: 60,
            active_provider: ProviderId::Codex,
            providers: ProvidersConfig::default(),
            update: UpdateConfig {
                check_on_startup: true,
                endpoint: DEFAULT_UPDATE_ENDPOINT.to_string(),
                public_key: option_env!("CODEX_GAUGE_UPDATER_PUBKEY")
                    .unwrap_or_default()
                    .to_string(),
            },
            windows: WindowPositions::default(),
            quota_notification: Default::default(),
            preferred_provider: None,
            codex_command: None,
        }
    }
}

impl AppConfig {
    pub fn normalize(&mut self) {
        if let Some(command) = self
            .codex_command
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            self.providers.codex.command = command.to_string();
        }
        if let Some(source) = self.preferred_provider {
            self.providers.codex.preferred_source = source;
        }
        self.codex_command = None;
        self.preferred_provider = None;
        self.version = 4;

        self.quota_notification.five_hour_threshold =
            self.quota_notification.five_hour_threshold.min(99);
        self.quota_notification.seven_day_threshold =
            self.quota_notification.seven_day_threshold.min(99);

        if matches!(
            self.top_bar_display,
            TopBarDisplay::FiveHour | TopBarDisplay::FiveAndSeven
        ) {
            self.top_bar_display = TopBarDisplay::Summary;
        }
        self.refresh_interval_seconds = self.refresh_interval_seconds.clamp(30, 3600);
        self.opacity = self.opacity.clamp(0.68, 1.0);

        if self.providers.codex.command.trim().is_empty() {
            self.providers.codex.command = "codex".to_string();
        } else {
            self.providers.codex.command = self.providers.codex.command.trim().to_string();
        }

        if self.providers.antigravity.command.trim().is_empty() {
            self.providers.antigravity.command = "agy".to_string();
        } else {
            self.providers.antigravity.command =
                self.providers.antigravity.command.trim().to_string();
        }

        let enabled = self.enabled_providers();
        if !enabled.is_empty() && !enabled.contains(&self.active_provider) {
            self.active_provider = enabled[0];
        }

        if self.update.endpoint.trim().is_empty() || self.update.endpoint == LEGACY_UPDATE_ENDPOINT
        {
            self.update.endpoint = DEFAULT_UPDATE_ENDPOINT.to_string();
        }
        if self.update.public_key.trim().is_empty() {
            self.update.public_key = option_env!("CODEX_GAUGE_UPDATER_PUBKEY")
                .unwrap_or_default()
                .to_string();
        }
    }

    pub fn enabled_providers(&self) -> Vec<ProviderId> {
        ProviderId::ALL
            .into_iter()
            .filter(|provider| self.is_enabled(*provider))
            .collect()
    }

    pub fn is_enabled(&self, provider: ProviderId) -> bool {
        match provider {
            ProviderId::Codex => self.providers.codex.enabled,
            ProviderId::Antigravity => self.providers.antigravity.enabled,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_v3_config_to_v4_preserving_codex_settings() {
        let mut config: AppConfig = serde_json::from_str(
            r#"{
                "version": 3,
                "topBarDisplay": "five-and-seven",
                "refreshIntervalSeconds": 120,
                "preferredProvider": "api",
                "codexCommand": "D:/Tools/codex.exe",
                "update": {
                    "checkOnStartup": true,
                    "endpoint": "https://example.com/latest.json",
                    "publicKey": ""
                },
                "windows": {"topX": 240}
            }"#,
        )
        .unwrap();

        config.normalize();

        assert_eq!(config.version, 4);
        assert_eq!(config.top_bar_display, TopBarDisplay::Summary);
        assert!(config.providers.codex.enabled);
        assert!(config.providers.antigravity.enabled);
        assert_eq!(config.providers.codex.command, "D:/Tools/codex.exe");
        assert_eq!(
            config.providers.codex.preferred_source,
            ProviderPreference::Api
        );
        assert_eq!(config.windows.top_x, Some(240));

        let serialized = serde_json::to_string(&config).unwrap();
        assert!(!serialized.contains("codexCommand"));
        assert!(!serialized.contains("preferredProvider"));
    }

    #[test]
    fn migrates_legacy_gemini_keys_to_antigravity() {
        let mut config: AppConfig = serde_json::from_str(
            r#"{
                "version": 4,
                "activeProvider": "gemini",
                "providers": {
                    "codex": { "enabled": true, "command": "codex", "preferredSource": "app-server" },
                    "gemini": { "enabled": false, "command": "custom-agy", "preferredSource": "api" }
                }
            }"#,
        )
        .unwrap();

        config.normalize();

        assert!(!config.providers.antigravity.enabled);
        assert_eq!(config.providers.antigravity.command, "custom-agy");
        assert_eq!(
            config.providers.antigravity.preferred_source,
            GeminiSourcePreference::Api
        );
        assert_eq!(config.active_provider, ProviderId::Codex);
    }

    #[test]
    fn switches_active_provider_when_current_is_disabled() {
        let mut config = AppConfig::default();
        config.providers.codex.enabled = false;
        config.active_provider = ProviderId::Codex;

        config.normalize();

        assert_eq!(config.active_provider, ProviderId::Antigravity);
        assert_eq!(config.enabled_providers(), vec![ProviderId::Antigravity]);
    }

    #[test]
    fn default_config_allows_top_bar_dragging() {
        let config = AppConfig::default();
        assert!(!config.top_lock_position);
    }

    #[test]
    fn migrates_legacy_update_endpoint() {
        let mut config = AppConfig::default();
        config.update.endpoint = LEGACY_UPDATE_ENDPOINT.to_string();

        config.normalize();

        assert_eq!(config.update.endpoint, DEFAULT_UPDATE_ENDPOINT);
    }
}
