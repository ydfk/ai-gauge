use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use ai_gauge_os::paths::AppPaths;
use chrono::Local;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::{
    config::AppConfig,
    model::{ProviderId, ProviderSnapshot},
    notifications::NotificationState,
};

/// 单个平台的持久化运行时状态
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProviderRuntimeState {
    pub last_snapshot: Option<ProviderSnapshot>,
    pub consecutive_failures: u32,
    pub last_success_at: Option<i64>,
    #[serde(alias = "quotaNotification")]
    pub notification: NotificationState,
}

/// 跨平台统一持久化状态文档
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StateDocument {
    pub version: u32,
    pub providers: BTreeMap<ProviderId, ProviderRuntimeState>,
}

impl Default for StateDocument {
    fn default() -> Self {
        Self {
            version: 1,
            providers: BTreeMap::new(),
        }
    }
}

impl StateDocument {
    pub fn snapshot_map(&self) -> BTreeMap<ProviderId, ProviderSnapshot> {
        self.providers
            .iter()
            .filter_map(|(provider, state)| {
                state
                    .last_snapshot
                    .as_ref()
                    .map(|snapshot| (*provider, snapshot.clone()))
            })
            .collect()
    }
}

/// 跨平台原子存储管理器
#[derive(Debug, Clone)]
pub struct AppStorage {
    paths: AppPaths,
}

impl Default for AppStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl AppStorage {
    pub fn new() -> Self {
        let paths = AppPaths::resolve();
        let _ = fs::create_dir_all(&paths.config_dir);
        let _ = fs::create_dir_all(&paths.state_dir);
        let _ = fs::create_dir_all(&paths.log_dir);
        Self { paths }
    }

    pub fn with_paths(paths: AppPaths) -> Self {
        let _ = fs::create_dir_all(&paths.config_dir);
        let _ = fs::create_dir_all(&paths.state_dir);
        let _ = fs::create_dir_all(&paths.log_dir);
        Self { paths }
    }

    pub fn load_config(&self) -> AppConfig {
        let mut config: AppConfig = read_json(&self.paths.config_file()).unwrap_or_default();
        config.normalize();
        self.save_config(&config);
        config
    }

    pub fn save_config(&self, config: &AppConfig) {
        let _ = try_write_json(&self.paths.config_file(), config);
    }

    pub fn save_config_checked(&self, config: &AppConfig) -> std::io::Result<()> {
        try_write_json(&self.paths.config_file(), config)
    }

    pub fn load_state(&self) -> StateDocument {
        let mut state: StateDocument = read_json(&self.paths.state_file()).unwrap_or_default();
        state.version = 1;
        state
    }

    pub fn save_state(&self, state: &StateDocument) {
        let _ = try_write_json(&self.paths.state_file(), state);
    }

    pub fn save_state_checked(&self, state: &StateDocument) -> std::io::Result<()> {
        try_write_json(&self.paths.state_file(), state)
    }

    /// 记录更新事件（仅写入脱敏操作与稳定错误分类，单文件上限 256KB）
    pub fn record_update_event(&self, method: &str, outcome: &str, category: &str) {
        let timestamp = Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
        let line = format!("{timestamp} method={method} outcome={outcome} category={category}\n");
        append_log_line(&self.paths.update_log_file(), &line);
    }

    /// 记录额度恢复通知事件（仅写入脱敏平台、周期、结果与错误分类，单文件上限 256KB）
    pub fn record_notification_event(
        &self,
        provider: &str,
        periods: &str,
        outcome: &str,
        category: &str,
    ) {
        let timestamp = Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
        let line = format!(
            "{timestamp} provider={provider} periods={periods} outcome={outcome} category={category}\n"
        );
        append_log_line(&self.paths.notification_log_file(), &line);
    }
}

fn append_log_line(path: &Path, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::metadata(path).is_ok_and(|metadata| metadata.len() > 256 * 1024) {
        let _ = fs::write(path, "");
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

fn try_write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let content = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
    let temp = path.with_extension("tmp");
    fs::write(&temp, content)?;
    if path.exists() {
        fs::remove_file(path)?;
    }
    if fs::rename(&temp, path).is_err() {
        fs::copy(&temp, path)?;
        fs::remove_file(temp)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_isolated_default_config_and_state() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = AppStorage::with_paths(AppPaths::fixed(temp.path()));
        let config = storage.load_config();

        assert!(config.desktop.windows.top_always_on_top);
        assert_eq!(config.version, 1);
        assert!(temp.path().join("config.json").exists());
    }

    #[test]
    fn reports_state_write_failure() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = AppStorage::with_paths(AppPaths::fixed(temp.path()));
        fs::create_dir(temp.path().join("state.json")).unwrap();
        assert!(storage
            .save_state_checked(&StateDocument::default())
            .is_err());
    }

    #[test]
    fn update_log_never_contains_payloads() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = AppStorage::with_paths(AppPaths::fixed(temp.path()));
        storage.record_update_event("check", "failed", "network");

        let log = fs::read_to_string(temp.path().join("update.log")).expect("update log");
        assert!(log.contains("category=network"));
        assert!(!log.contains("Authorization"));
    }

    #[test]
    fn notification_log_records_sanitized_events() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = AppStorage::with_paths(AppPaths::fixed(temp.path()));
        storage.record_notification_event("antigravity", "5h", "failed", "timeout");

        let log =
            fs::read_to_string(temp.path().join("notification.log")).expect("notification log");
        assert!(log.contains("provider=antigravity"));
        assert!(log.contains("periods=5h"));
        assert!(log.contains("outcome=failed"));
        assert!(log.contains("category=timeout"));
        assert!(!log.contains("token"));
    }
}
