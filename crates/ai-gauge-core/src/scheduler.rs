use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

use ai_gauge_os::{autostart, paths::AppPaths};

use crate::{
    config::AppConfig,
    model::{ProviderId, ProviderSnapshot, SnapshotStatus},
    notifications,
    presentation::{build_dashboard_view_model, DashboardViewModel},
    providers::ProviderRegistry,
    storage::{AppStorage, StateDocument},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackKind {
    Login,
    Notification,
    Config,
}

/// 宿主外壳观察者接口（Slint UI / macOS UniFFI SwiftUI 均实现此接口接收状态推送）
pub trait EngineObserver: Send + Sync + 'static {
    fn on_state_changed(&self, vm: DashboardViewModel, config: AppConfig);
    fn on_feedback(&self, kind: FeedbackKind, message: String);
}

/// 跨平台后台调度与状态引擎
pub struct GaugeEngine {
    config: Mutex<AppConfig>,
    state: Mutex<StateDocument>,
    storage: AppStorage,
    registry: ProviderRegistry,
    refreshing: Mutex<BTreeSet<ProviderId>>,
    next_refresh: Mutex<BTreeMap<ProviderId, Instant>>,
    runtime_messages: Mutex<BTreeMap<ProviderId, String>>,
    started: AtomicBool,
    exiting: AtomicBool,
    testing_notification: AtomicBool,
    app_version: String,
    observer: Arc<dyn EngineObserver>,
}

impl GaugeEngine {
    pub fn new(observer: Arc<dyn EngineObserver>, app_version: impl Into<String>) -> Arc<Self> {
        Self::with_paths(AppPaths::resolve(), observer, app_version, true)
    }

    pub fn with_paths(
        paths: AppPaths,
        observer: Arc<dyn EngineObserver>,
        app_version: impl Into<String>,
        sync_os_autostart: bool,
    ) -> Arc<Self> {
        let storage = AppStorage::with_paths(paths);
        let mut config = storage.load_config();
        if sync_os_autostart {
            #[cfg(not(target_os = "macos"))]
            {
                config.start_on_boot = autostart::is_enabled();
            }
        }
        let mut state = storage.load_state();
        if !config.quota_notification.enabled {
            for entry in state.providers.values_mut() {
                entry.notification = Default::default();
            }
        }

        Arc::new(Self {
            config: Mutex::new(config),
            state: Mutex::new(state),
            storage,
            registry: ProviderRegistry::builtin(),
            refreshing: Mutex::new(BTreeSet::new()),
            next_refresh: Mutex::new(BTreeMap::new()),
            runtime_messages: Mutex::new(BTreeMap::new()),
            started: AtomicBool::new(false),
            exiting: AtomicBool::new(false),
            testing_notification: AtomicBool::new(false),
            app_version: app_version.into(),
            observer,
        })
    }

    pub fn current_state(&self) -> (DashboardViewModel, AppConfig) {
        let config = lock(&self.config).clone();
        let snapshots = lock(&self.state).snapshot_map();
        let refreshing = lock(&self.refreshing).clone();
        let messages = lock(&self.runtime_messages).clone();
        let vm = build_dashboard_view_model(
            &config,
            &snapshots,
            &refreshing,
            &messages,
            &self.app_version,
        );
        (vm, config)
    }

    pub fn config(&self) -> AppConfig {
        lock(&self.config).clone()
    }

    pub fn storage(&self) -> &AppStorage {
        &self.storage
    }

    pub fn start(self: &Arc<Self>) {
        self.emit_state();
        if self.started.swap(true, Ordering::AcqRel) {
            return;
        }
        self.refresh_all();
        let engine = Arc::clone(self);
        thread::spawn(move || {
            while !engine.exiting.load(Ordering::Acquire) {
                thread::sleep(Duration::from_secs(1));
                if engine.exiting.load(Ordering::Acquire) {
                    break;
                }
                let enabled = lock(&engine.config).enabled_providers();
                let now = Instant::now();
                for provider in enabled {
                    let due = lock(&engine.next_refresh)
                        .get(&provider)
                        .is_some_and(|next| now >= *next);
                    if due {
                        engine.refresh_provider(provider);
                    }
                }
            }
        });
    }

    pub fn stop(&self) {
        self.exiting.store(true, Ordering::Release);
    }

    pub fn refresh_all(self: &Arc<Self>) {
        let enabled = lock(&self.config).enabled_providers();
        for provider in enabled {
            self.refresh_provider(provider);
        }
    }

    pub fn refresh_provider(self: &Arc<Self>, provider: ProviderId) {
        {
            let mut refreshing = lock(&self.refreshing);
            if !refreshing.insert(provider) {
                return;
            }
        }
        lock(&self.runtime_messages).remove(&provider);
        self.emit_state();

        let engine = Arc::clone(self);
        thread::spawn(move || {
            let config = lock(&engine.config).clone();
            if !config.is_enabled(provider) {
                lock(&engine.refreshing).remove(&provider);
                engine.emit_state();
                return;
            }
            let current = engine.registry.refresh_provider(provider, &config);
            let failures = engine.merge_and_save_snapshot(provider, &current);
            let delay = backoff_delay(failures, config.refresh_interval_seconds);
            lock(&engine.next_refresh)
                .insert(provider, Instant::now() + Duration::from_secs(delay));

            engine.process_recovery_notification(&current);
            lock(&engine.refreshing).remove(&provider);
            engine.emit_state();
        });
    }

    pub fn select_provider(&self, provider_id: &str) {
        let Some(provider) = ProviderId::from_id(provider_id) else {
            return;
        };
        {
            let mut config = lock(&self.config);
            if !config.is_enabled(provider) || config.active_provider == provider {
                return;
            }
            config.active_provider = provider;
            self.storage.save_config(&config);
        }
        self.observer
            .on_feedback(FeedbackKind::Login, String::new());
        self.emit_state();
    }

    pub fn update_config(self: &Arc<Self>, mut next: AppConfig, apply_os_autostart: bool) {
        next.normalize();
        let (previous, newly_enabled) = {
            let mut current = lock(&self.config);
            let prev = current.clone();
            if prev == next {
                return;
            }
            let mut enabled_diff = Vec::new();
            for provider in ProviderId::ALL {
                if !prev.is_enabled(provider) && next.is_enabled(provider) {
                    enabled_diff.push(provider);
                }
            }
            *current = next.clone();
            if self.storage.save_config_checked(&current).is_err() {
                self.observer
                    .on_feedback(FeedbackKind::Config, "设置保存失败，请检查权限".to_string());
            }
            (prev, enabled_diff)
        };

        if previous.quota_notification != next.quota_notification {
            let mut state = lock(&self.state);
            for entry in state.providers.values_mut() {
                entry
                    .notification
                    .reconfigure(&previous.quota_notification, &next.quota_notification);
                if let Some(last) = entry.last_snapshot.as_ref() {
                    entry
                        .notification
                        .arm_from_snapshot(last, &next.quota_notification);
                }
            }
            let msg = if self.storage.save_state_checked(&state).is_err() {
                "通知状态保存失败，请检查配置目录写入权限".to_string()
            } else {
                String::new()
            };
            self.observer.on_feedback(FeedbackKind::Notification, msg);
        }

        if apply_os_autostart && previous.start_on_boot != next.start_on_boot {
            let _ = autostart::set_enabled(next.start_on_boot);
        }

        if previous.refresh_interval_seconds != next.refresh_interval_seconds {
            let now = Instant::now();
            let mut next_map = lock(&self.next_refresh);
            for provider in next.enabled_providers() {
                next_map.insert(
                    provider,
                    now + Duration::from_secs(next.refresh_interval_seconds),
                );
            }
        }

        self.emit_state();
        for provider in newly_enabled {
            self.refresh_provider(provider);
        }
    }

    pub fn update_windows_top_x(&self, top_x: i32) {
        let mut config = lock(&self.config);
        if config.desktop.windows.top_x != Some(top_x) {
            config.desktop.windows.top_x = Some(top_x);
            self.storage.save_config(&config);
        }
    }

    pub fn trigger_active_login(self: &Arc<Self>) {
        let config = lock(&self.config).clone();
        let provider = config.active_provider;
        let engine = Arc::clone(self);
        thread::spawn(move || {
            let message = engine.registry.launch_login(provider, &config);
            engine
                .observer
                .on_feedback(FeedbackKind::Login, message.to_string());
        });
    }

    pub fn send_test_notification(self: &Arc<Self>) {
        if self.testing_notification.swap(true, Ordering::AcqRel) {
            return;
        }
        let settings = lock(&self.config).quota_notification.clone();
        self.observer
            .on_feedback(FeedbackKind::Notification, "正在发送测试通知…".to_string());
        let engine = Arc::clone(self);
        thread::spawn(move || {
            let message = match notifications::send(&settings, notifications::TEST_MESSAGE) {
                Ok(()) if settings.enabled => "测试通知已发送",
                Ok(()) => "测试通知已发送（提示：尚未开启“启用恢复通知”开关）",
                Err(error) => error,
            };
            let unchanged = lock(&engine.config).quota_notification == settings;
            engine.testing_notification.store(false, Ordering::Release);
            if unchanged {
                engine
                    .observer
                    .on_feedback(FeedbackKind::Notification, message.to_string());
            }
        });
    }

    fn merge_and_save_snapshot(&self, provider: ProviderId, refreshed: &ProviderSnapshot) -> u32 {
        let mut state = lock(&self.state);
        let entry = state.providers.entry(provider).or_default();

        let mut merged = refreshed.clone();
        if merged.status != SnapshotStatus::Ok && !merged.has_usage() {
            if let Some(last) = entry.last_snapshot.as_ref() {
                merged.primary_window = last.primary_window.clone();
                merged.primary_window_unlimited = last.primary_window_unlimited;
                merged.secondary_window = last.secondary_window.clone();
                merged.credits = merged.credits.or_else(|| last.credits.clone());
                merged.extra_section_title = merged
                    .extra_section_title
                    .or_else(|| last.extra_section_title.clone());
                if merged.extra_items.is_empty() {
                    merged.extra_items = last.extra_items.clone();
                }
                merged.plan_type = merged.plan_type.or_else(|| last.plan_type.clone());
            }
            entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
        } else {
            entry.consecutive_failures = 0;
            entry.last_success_at = Some(merged.updated_at);
        }

        let failures = entry.consecutive_failures;
        entry.last_snapshot = Some(merged);
        self.storage.save_state(&state);
        failures
    }

    fn process_recovery_notification(&self, snapshot: &ProviderSnapshot) {
        let provider = snapshot.provider;
        let settings = lock(&self.config).quota_notification.clone();
        let recoveries = {
            if lock(&self.config).quota_notification != settings {
                return;
            }
            let mut state = lock(&self.state);
            let entry = state.providers.entry(provider).or_default();
            let events = entry.notification.observe(snapshot, &settings);
            if self.storage.save_state_checked(&state).is_err() {
                self.observer.on_feedback(
                    FeedbackKind::Notification,
                    "通知状态保存失败，请检查配置目录写入权限".to_string(),
                );
                return;
            }
            events
        };
        if recoveries.is_empty() || lock(&self.config).quota_notification != settings {
            return;
        }
        let periods = recoveries
            .iter()
            .map(|r| r.period.label())
            .collect::<Vec<_>>()
            .join("/");
        let outcome = notifications::synology_chat::send_with_diagnostics(
            &settings,
            &notifications::recovery_message(&recoveries, snapshot),
        );
        if lock(&self.config).quota_notification != settings {
            return;
        }
        let message = match outcome {
            Ok(()) => {
                self.storage
                    .record_notification_event(provider.id(), &periods, "ok", "sent");
                let mut state = lock(&self.state);
                let entry = state.providers.entry(provider).or_default();
                for recovery in recoveries {
                    entry.notification.acknowledge(recovery.period);
                }
                if self.storage.save_state_checked(&state).is_err() {
                    "通知已发送，但状态保存失败，重启后可能重复提醒".to_string()
                } else {
                    format!("{} 额度恢复通知已发送", provider.display_name())
                }
            }
            Err(failure) => {
                self.storage.record_notification_event(
                    provider.id(),
                    &periods,
                    "failed",
                    &failure.category,
                );
                format!("{}；后续刷新将重试", failure.user_message)
            }
        };
        self.observer
            .on_feedback(FeedbackKind::Notification, message);
    }

    fn emit_state(&self) {
        let (vm, config) = self.current_state();
        self.observer.on_state_changed(vm, config);
    }
}

pub fn backoff_delay(failures: u32, configured: u64) -> u64 {
    match failures {
        0 => configured.max(30),
        1 => 30,
        2 => 60,
        3 => 120,
        _ => 300,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SnapshotSource, UsageWindow};

    struct DummyObserver;
    impl EngineObserver for DummyObserver {
        fn on_state_changed(&self, _vm: DashboardViewModel, _config: AppConfig) {}
        fn on_feedback(&self, _kind: FeedbackKind, _message: String) {}
    }

    #[test]
    fn failure_preserves_previous_windows_and_increments_backoff() {
        let temp = tempfile::tempdir().unwrap();
        let engine = GaugeEngine::with_paths(
            AppPaths::fixed(temp.path()),
            Arc::new(DummyObserver),
            "0.2.0",
            false,
        );

        let mut ok = ProviderSnapshot::empty_for(
            ProviderId::Codex,
            SnapshotSource::AppServer,
            SnapshotStatus::Ok,
        );
        ok.primary_window = Some(UsageWindow {
            name: "5h".to_string(),
            used_percent: Some(20.0),
            remaining_percent: Some(80.0),
            reset_at: Some(1_790_000_000),
            window_duration_seconds: Some(18_000),
        });
        assert_eq!(engine.merge_and_save_snapshot(ProviderId::Codex, &ok), 0);

        let failed = ProviderSnapshot::empty_for(
            ProviderId::Codex,
            SnapshotSource::AppServer,
            SnapshotStatus::RequestFailed,
        );
        assert_eq!(
            engine.merge_and_save_snapshot(ProviderId::Codex, &failed),
            1
        );

        let (vm, _) = engine.current_state();
        assert_eq!(vm.active_detail.five_remaining_text, "80%");
        assert!(vm.active_detail.status_text.contains("刷新失败"));
        assert_eq!(backoff_delay(0, 60), 60);
        assert_eq!(backoff_delay(1, 60), 30);
        assert_eq!(backoff_delay(4, 60), 300);
    }

    #[test]
    fn updating_notification_config_rearms_from_existing_exhausted_snapshot() {
        let temp = tempfile::tempdir().unwrap();
        let engine = GaugeEngine::with_paths(
            AppPaths::fixed(temp.path()),
            Arc::new(DummyObserver),
            "0.3.1",
            false,
        );

        let mut exhausted = ProviderSnapshot::empty_for(
            ProviderId::Codex,
            SnapshotSource::AppServer,
            SnapshotStatus::Ok,
        );
        exhausted.secondary_window = Some(UsageWindow {
            name: "weekly".to_string(),
            used_percent: Some(100.0),
            remaining_percent: Some(0.0),
            reset_at: Some(1_790_000_000),
            window_duration_seconds: Some(604_800),
        });
        assert_eq!(
            engine.merge_and_save_snapshot(ProviderId::Codex, &exhausted),
            0
        );

        let mut next = engine.config();
        next.quota_notification.enabled = true;
        engine.update_config(next, false);

        let state = lock(&engine.state);
        assert!(
            state.providers[&ProviderId::Codex]
                .notification
                .seven_day_armed
        );
        drop(state);

        let mut recovered = exhausted;
        recovered
            .secondary_window
            .as_mut()
            .unwrap()
            .remaining_percent = Some(100.0);
        let mut state = lock(&engine.state);
        let events = state
            .providers
            .get_mut(&ProviderId::Codex)
            .unwrap()
            .notification
            .observe(&recovered, &engine.config().quota_notification);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].period, notifications::QuotaPeriod::SevenDay);
    }
}
