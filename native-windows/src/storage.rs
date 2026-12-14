use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

use chrono::Local;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::{
    config::AppConfig,
    model::{ProviderId, ProviderSnapshot},
};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct ProviderRuntimeState {
    pub last_snapshot: Option<ProviderSnapshot>,
    pub consecutive_failures: u32,
    pub last_success_at: Option<i64>,
    pub quota_notification: crate::notifications::NotificationState,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct StateDocument {
    pub providers: BTreeMap<ProviderId, ProviderRuntimeState>,
    // 兼容旧版单快照文件，加载时自动归入 Codex。
    #[serde(default, skip_serializing)]
    pub last_snapshot: Option<ProviderSnapshot>,
    #[serde(default, skip_serializing)]
    pub consecutive_failures: u32,
    #[serde(default, skip_serializing)]
    pub last_success_at: Option<i64>,
    #[serde(default, skip_serializing)]
    pub quota_notification: Option<crate::notifications::NotificationState>,
}

impl StateDocument {
    pub fn normalize(&mut self) {
        if self.providers.is_empty()
            && (self.last_snapshot.is_some() || self.quota_notification.is_some())
        {
            self.providers.insert(
                ProviderId::Codex,
                ProviderRuntimeState {
                    last_snapshot: self.last_snapshot.take(),
                    consecutive_failures: self.consecutive_failures,
                    last_success_at: self.last_success_at,
                    quota_notification: self.quota_notification.take().unwrap_or_default(),
                },
            );
        }
        self.last_snapshot = None;
        self.consecutive_failures = 0;
        self.last_success_at = None;
        self.quota_notification = None;
    }

    #[cfg(test)]
    pub fn snapshot(&self, provider: ProviderId) -> Option<&ProviderSnapshot> {
        self.providers
            .get(&provider)
            .and_then(|state| state.last_snapshot.as_ref())
    }

    #[cfg(test)]
    pub fn failures(&self, provider: ProviderId) -> u32 {
        self.providers
            .get(&provider)
            .map(|state| state.consecutive_failures)
            .unwrap_or(0)
    }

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

#[derive(Debug, Clone)]
pub struct AppStorage {
    root: PathBuf,
}

impl AppStorage {
    pub fn new() -> Self {
        let data_dir = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
        let root = data_dir.join("AIGauge");
        let legacy_root = data_dir.join("CodexGaugeNative");
        migrate_legacy_dir_if_needed(&root, &legacy_root);
        let _ = fs::create_dir_all(&root);
        Self { root }
    }

    #[cfg(test)]
    pub fn with_root(root: PathBuf) -> Self {
        let _ = fs::create_dir_all(&root);
        Self { root }
    }

    pub fn load_config(&self) -> AppConfig {
        let mut config: AppConfig = read_json(&self.root.join("config.json")).unwrap_or_default();
        config.normalize();
        self.save_config(&config);
        config
    }

    pub fn save_config(&self, config: &AppConfig) {
        write_json(&self.root.join("config.json"), config);
    }

    pub fn load_state(&self) -> StateDocument {
        let mut state: StateDocument = read_json(&self.root.join("state.json")).unwrap_or_default();
        state.normalize();
        state
    }

    pub fn save_state(&self, state: &StateDocument) {
        write_json(&self.root.join("state.json"), state);
    }

    pub fn save_state_checked(&self, state: &StateDocument) -> std::io::Result<()> {
        try_write_json(&self.root.join("state.json"), state)
    }

    pub fn record_update_event(&self, method: &str, outcome: &str, category: &str) {
        let path = self.root.join("update.log");
        if fs::metadata(&path).is_ok_and(|metadata| metadata.len() > 256 * 1024) {
            let _ = fs::write(&path, "");
        }
        let timestamp = Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
        let line = format!("{timestamp} method={method} outcome={outcome} category={category}\n");
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

pub fn migrate_legacy_dir_if_needed(new_root: &Path, legacy_root: &Path) {
    if new_root.join("config.json").exists() || !legacy_root.join("config.json").exists() {
        return;
    }
    if fs::create_dir_all(new_root).is_err() {
        return;
    }
    for file in ["config.json", "state.json"] {
        let source = legacy_root.join(file);
        let target = new_root.join(file);
        if source.exists() && !target.exists() {
            let _ = fs::copy(source, target);
        }
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

fn write_json<T: Serialize>(path: &Path, value: &T) {
    let _ = try_write_json(path, value);
}

fn try_write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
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
    fn creates_isolated_default_config() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = AppStorage::with_root(temp.path().to_path_buf());
        let config = storage.load_config();

        assert!(config.top_always_on_top);
        assert_eq!(config.version, 4);
        assert!(temp.path().join("config.json").exists());
    }

    #[test]
    fn migrates_legacy_directory_and_state() {
        let temp = tempfile::tempdir().expect("temp dir");
        let legacy = temp.path().join("CodexGaugeNative");
        let current = temp.path().join("AIGauge");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(
            legacy.join("config.json"),
            r#"{"version":3,"codexCommand":"custom-codex","windows":{"topX":320}}"#,
        )
        .unwrap();
        fs::write(
            legacy.join("state.json"),
            r#"{"lastSnapshot":{"source":"app-server","status":"ok","updatedAt":123},"consecutiveFailures":2}"#,
        )
        .unwrap();

        migrate_legacy_dir_if_needed(&current, &legacy);
        let storage = AppStorage::with_root(current);
        let config = storage.load_config();
        let state = storage.load_state();

        assert_eq!(config.providers.codex.command, "custom-codex");
        assert_eq!(config.windows.top_x, Some(320));
        assert!(state.snapshot(ProviderId::Codex).is_some());
        assert_eq!(state.failures(ProviderId::Codex), 2);
    }

    #[test]
    fn notification_state_reports_write_failure() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = AppStorage::with_root(temp.path().to_path_buf());
        fs::create_dir(temp.path().join("state.json")).unwrap();
        assert!(storage
            .save_state_checked(&StateDocument::default())
            .is_err());
    }

    #[test]
    fn update_log_never_contains_payloads() {
        let temp = tempfile::tempdir().expect("temp dir");
        let storage = AppStorage::with_root(temp.path().to_path_buf());
        storage.record_update_event("check", "failed", "network");

        let log = fs::read_to_string(temp.path().join("update.log")).expect("update log");
        assert!(log.contains("category=network"));
        assert!(!log.contains("Authorization"));
    }
}
