use std::sync::Arc;

use ai_gauge_core::{
    config::{AppConfig, DisplayMode, ProviderItemConfig},
    model::{ProviderId, RemainingLevel, SourcePreference},
    notifications::NotificationConfig,
    presentation::{
        DashboardViewModel, DetailItemVM, HoverProviderVM, ProviderDetailVM, ProviderTabVM,
    },
    scheduler::{EngineObserver, FeedbackKind, GaugeEngine},
};

uniffi::setup_scaffolding!();

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiProviderId {
    Codex,
    Antigravity,
}

impl From<ProviderId> for FfiProviderId {
    fn from(value: ProviderId) -> Self {
        match value {
            ProviderId::Codex => Self::Codex,
            ProviderId::Antigravity => Self::Antigravity,
        }
    }
}

impl From<FfiProviderId> for ProviderId {
    fn from(value: FfiProviderId) -> Self {
        match value {
            FfiProviderId::Codex => Self::Codex,
            FfiProviderId::Antigravity => Self::Antigravity,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiDisplayMode {
    Summary,
    IconOnly,
}

impl From<DisplayMode> for FfiDisplayMode {
    fn from(value: DisplayMode) -> Self {
        match value {
            DisplayMode::Summary => Self::Summary,
            DisplayMode::IconOnly => Self::IconOnly,
        }
    }
}

impl From<FfiDisplayMode> for DisplayMode {
    fn from(value: FfiDisplayMode) -> Self {
        match value {
            FfiDisplayMode::Summary => Self::Summary,
            FfiDisplayMode::IconOnly => Self::IconOnly,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiSourcePreference {
    Primary,
    Fallback,
}

impl From<SourcePreference> for FfiSourcePreference {
    fn from(value: SourcePreference) -> Self {
        match value {
            SourcePreference::Primary => Self::Primary,
            SourcePreference::Fallback => Self::Fallback,
        }
    }
}

impl From<FfiSourcePreference> for SourcePreference {
    fn from(value: FfiSourcePreference) -> Self {
        match value {
            FfiSourcePreference::Primary => Self::Primary,
            FfiSourcePreference::Fallback => Self::Fallback,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiRemainingLevel {
    Unknown,
    Empty,
    Critical,
    Low,
    Mid,
    Good,
    Full,
}

impl From<RemainingLevel> for FfiRemainingLevel {
    fn from(value: RemainingLevel) -> Self {
        match value {
            RemainingLevel::Unknown => Self::Unknown,
            RemainingLevel::Empty => Self::Empty,
            RemainingLevel::Critical => Self::Critical,
            RemainingLevel::Low => Self::Low,
            RemainingLevel::Mid => Self::Mid,
            RemainingLevel::Good => Self::Good,
            RemainingLevel::Full => Self::Full,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiFeedbackKind {
    Login,
    Notification,
    Config,
}

impl From<FeedbackKind> for FfiFeedbackKind {
    fn from(value: FeedbackKind) -> Self {
        match value {
            FeedbackKind::Login => Self::Login,
            FeedbackKind::Notification => Self::Notification,
            FeedbackKind::Config => Self::Config,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiProviderTab {
    pub id: String,
    pub name: String,
    pub badge_text: String,
    pub remaining: f32,
    pub level: FfiRemainingLevel,
    pub known: bool,
    pub active: bool,
}

impl From<ProviderTabVM> for FfiProviderTab {
    fn from(value: ProviderTabVM) -> Self {
        Self {
            id: value.id,
            name: value.name,
            badge_text: value.badge_text,
            remaining: value.remaining,
            level: value.level.into(),
            known: value.known,
            active: value.active,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiHoverProvider {
    pub id: String,
    pub name: String,
    pub plan_text: String,
    pub status_text: String,
    pub has_usage: bool,
    pub five_text: String,
    pub five_reset: String,
    pub five_remaining: f32,
    pub five_level: FfiRemainingLevel,
    pub five_unlimited: bool,
    pub seven_text: String,
    pub seven_reset: String,
    pub seven_remaining: f32,
    pub seven_level: FfiRemainingLevel,
}

impl From<HoverProviderVM> for FfiHoverProvider {
    fn from(value: HoverProviderVM) -> Self {
        Self {
            id: value.id,
            name: value.name,
            plan_text: value.plan_text,
            status_text: value.status_text,
            has_usage: value.has_usage,
            five_text: value.five_text,
            five_reset: value.five_reset,
            five_remaining: value.five_remaining,
            five_level: value.five_level.into(),
            five_unlimited: value.five_unlimited,
            seven_text: value.seven_text,
            seven_reset: value.seven_reset,
            seven_remaining: value.seven_remaining,
            seven_level: value.seven_level.into(),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiDetailItem {
    pub title: String,
    pub subtitle: String,
    pub status: String,
    pub available: bool,
}

impl From<DetailItemVM> for FfiDetailItem {
    fn from(value: DetailItemVM) -> Self {
        Self {
            title: value.title,
            subtitle: value.subtitle,
            status: value.status,
            available: value.available,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiProviderDetail {
    pub provider_id: String,
    pub provider_name: String,
    pub has_enabled_providers: bool,
    pub status_text: String,
    pub login_needed: bool,
    pub login_action_label: String,
    pub plan_text: String,
    pub source_text: String,
    pub five_used_text: String,
    pub five_remaining_text: String,
    pub five_reset_text: String,
    pub five_remaining: f32,
    pub five_level: FfiRemainingLevel,
    pub five_visible: bool,
    pub five_unlimited: bool,
    pub seven_used_text: String,
    pub seven_remaining_text: String,
    pub seven_reset_text: String,
    pub seven_remaining: f32,
    pub seven_level: FfiRemainingLevel,
    pub extra_fact_label: String,
    pub extra_fact_value: String,
    pub detail_section_title: String,
    pub detail_items: Vec<FfiDetailItem>,
    pub updated_text: String,
}

impl From<ProviderDetailVM> for FfiProviderDetail {
    fn from(value: ProviderDetailVM) -> Self {
        Self {
            provider_id: value.provider_id,
            provider_name: value.provider_name,
            has_enabled_providers: value.has_enabled_providers,
            status_text: value.status_text,
            login_needed: value.login_needed,
            login_action_label: value.login_action_label,
            plan_text: value.plan_text,
            source_text: value.source_text,
            five_used_text: value.five_used_text,
            five_remaining_text: value.five_remaining_text,
            five_reset_text: value.five_reset_text,
            five_remaining: value.five_remaining,
            five_level: value.five_level.into(),
            five_visible: value.five_visible,
            five_unlimited: value.five_unlimited,
            seven_used_text: value.seven_used_text,
            seven_remaining_text: value.seven_remaining_text,
            seven_reset_text: value.seven_reset_text,
            seven_remaining: value.seven_remaining,
            seven_level: value.seven_level.into(),
            extra_fact_label: value.extra_fact_label,
            extra_fact_value: value.extra_fact_value,
            detail_section_title: value.detail_section_title,
            detail_items: value.detail_items.into_iter().map(Into::into).collect(),
            updated_text: value.updated_text,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiDashboardViewModel {
    pub menu_bar_title: String,
    pub tray_tooltip: String,
    pub provider_tabs: Vec<FfiProviderTab>,
    pub hover_items: Vec<FfiHoverProvider>,
    pub active_detail: FfiProviderDetail,
    pub version_text: String,
    pub has_enabled_providers: bool,
    pub is_refreshing: bool,
}

impl From<DashboardViewModel> for FfiDashboardViewModel {
    fn from(value: DashboardViewModel) -> Self {
        Self {
            menu_bar_title: value.menu_bar_title,
            tray_tooltip: value.tray_tooltip,
            provider_tabs: value.provider_tabs.into_iter().map(Into::into).collect(),
            hover_items: value.hover_items.into_iter().map(Into::into).collect(),
            active_detail: value.active_detail.into(),
            version_text: value.version_text,
            has_enabled_providers: value.has_enabled_providers,
            is_refreshing: value.is_refreshing,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiProviderItemConfig {
    pub enabled: bool,
    pub command: String,
    pub preferred_source: FfiSourcePreference,
    pub plan_override: String,
}

impl From<ProviderItemConfig> for FfiProviderItemConfig {
    fn from(value: ProviderItemConfig) -> Self {
        Self {
            enabled: value.enabled,
            command: value.command,
            preferred_source: value.preferred_source.into(),
            plan_override: value.plan_override,
        }
    }
}

impl From<FfiProviderItemConfig> for ProviderItemConfig {
    fn from(value: FfiProviderItemConfig) -> Self {
        Self {
            enabled: value.enabled,
            command: value.command,
            preferred_source: value.preferred_source.into(),
            plan_override: value.plan_override,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiNotificationConfig {
    pub enabled: bool,
    pub bot_url: String,
    pub user_id: String,
    pub five_hour_threshold: u8,
    pub seven_day_threshold: u8,
}

impl From<NotificationConfig> for FfiNotificationConfig {
    fn from(value: NotificationConfig) -> Self {
        Self {
            enabled: value.enabled,
            bot_url: value.bot_url,
            user_id: value.user_id,
            five_hour_threshold: value.five_hour_threshold,
            seven_day_threshold: value.seven_day_threshold,
        }
    }
}

impl From<FfiNotificationConfig> for NotificationConfig {
    fn from(value: FfiNotificationConfig) -> Self {
        Self {
            enabled: value.enabled,
            bot_url: value.bot_url,
            user_id: value.user_id,
            five_hour_threshold: value.five_hour_threshold,
            seven_day_threshold: value.seven_day_threshold,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiAppConfig {
    pub refresh_interval_seconds: u32,
    pub start_on_boot: bool,
    pub active_provider: FfiProviderId,
    pub menu_bar_display: FfiDisplayMode,
    pub automatically_checks_for_updates: bool,
    pub codex: FfiProviderItemConfig,
    pub antigravity: FfiProviderItemConfig,
    pub quota_notification: FfiNotificationConfig,
}

impl From<AppConfig> for FfiAppConfig {
    fn from(value: AppConfig) -> Self {
        Self {
            refresh_interval_seconds: value.refresh_interval_seconds as u32,
            start_on_boot: value.start_on_boot,
            active_provider: value.active_provider.into(),
            menu_bar_display: value.desktop.macos.menu_bar_display.into(),
            automatically_checks_for_updates: value.update.check_on_startup,
            codex: value.providers.codex.into(),
            antigravity: value.providers.antigravity.into(),
            quota_notification: value.quota_notification.into(),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiStateSnapshot {
    pub vm: FfiDashboardViewModel,
    pub config: FfiAppConfig,
}

#[uniffi::export(callback_interface)]
pub trait GaugeEventListener: Send + Sync {
    fn on_state_changed(&self, vm: FfiDashboardViewModel, config: FfiAppConfig);
    fn on_feedback(&self, kind: FfiFeedbackKind, message: String);
}

struct FfiObserver {
    listener: Box<dyn GaugeEventListener>,
}

impl EngineObserver for FfiObserver {
    fn on_state_changed(&self, vm: DashboardViewModel, config: AppConfig) {
        self.listener.on_state_changed(vm.into(), config.into());
    }

    fn on_feedback(&self, kind: FeedbackKind, message: String) {
        self.listener.on_feedback(kind.into(), message);
    }
}

#[derive(uniffi::Object)]
pub struct GaugeCoreHandle {
    engine: Arc<GaugeEngine>,
}

#[uniffi::export]
impl GaugeCoreHandle {
    #[uniffi::constructor]
    pub fn new(listener: Box<dyn GaugeEventListener>, app_version: String) -> Arc<Self> {
        let observer = Arc::new(FfiObserver { listener });
        let engine = GaugeEngine::new(observer, app_version);
        Arc::new(Self { engine })
    }

    pub fn current_state(&self) -> FfiStateSnapshot {
        let (vm, config) = self.engine.current_state();
        FfiStateSnapshot {
            vm: vm.into(),
            config: config.into(),
        }
    }

    pub fn start(&self) {
        self.engine.start();
    }

    pub fn stop(&self) {
        self.engine.stop();
    }

    pub fn refresh_all(&self) {
        self.engine.refresh_all();
    }

    pub fn refresh_provider(&self, provider: FfiProviderId) {
        self.engine.refresh_provider(provider.into());
    }

    pub fn select_provider(&self, provider: FfiProviderId) {
        let id: ProviderId = provider.into();
        self.engine.select_provider(id.id());
    }

    pub fn update_config(&self, next: FfiAppConfig) {
        let mut config = self.engine.config();
        config.refresh_interval_seconds = u64::from(next.refresh_interval_seconds);
        config.start_on_boot = next.start_on_boot;
        config.active_provider = next.active_provider.into();
        config.desktop.macos.menu_bar_display = next.menu_bar_display.into();
        config.update.check_on_startup = next.automatically_checks_for_updates;
        config.providers.codex = next.codex.into();
        config.providers.antigravity = next.antigravity.into();
        config.quota_notification = next.quota_notification.into();
        self.engine.update_config(config, false);
    }

    pub fn trigger_active_login(&self) {
        self.engine.trigger_active_login();
    }

    pub fn send_test_notification(&self) {
        self.engine.send_test_notification();
    }
}

#[cfg(test)]
mod tests {
    use ai_gauge_os::paths::AppPaths;

    use super::*;

    struct TestListener;
    impl GaugeEventListener for TestListener {
        fn on_state_changed(&self, _vm: FfiDashboardViewModel, _config: FfiAppConfig) {}
        fn on_feedback(&self, _kind: FfiFeedbackKind, _message: String) {}
    }

    #[test]
    fn ffi_conversion_and_engine_smoke_test() {
        let temp = tempfile::tempdir().unwrap();
        let observer = Arc::new(FfiObserver {
            listener: Box::new(TestListener),
        });
        let engine =
            GaugeEngine::with_paths(AppPaths::fixed(temp.path()), observer, "0.2.0", false);
        let handle = GaugeCoreHandle { engine };

        let snap = handle.current_state();
        assert_eq!(snap.vm.version_text, "v0.2.0");
        assert!(snap.vm.has_enabled_providers);
        assert_eq!(snap.vm.hover_items.len(), 2);

        let mut updated = snap.config;
        updated.menu_bar_display = FfiDisplayMode::IconOnly;
        updated.antigravity.plan_override = "pro".to_string();
        handle.update_config(updated);
        let latest = handle.current_state();
        assert_eq!(latest.config.menu_bar_display, FfiDisplayMode::IconOnly);
        assert_eq!(latest.config.antigravity.plan_override, "Pro");
        handle.select_provider(FfiProviderId::Antigravity);
        let switched = handle.current_state();
        assert_eq!(switched.vm.active_detail.provider_id, "antigravity");
        assert_eq!(switched.vm.active_detail.plan_text, "Pro");
        assert!(switched
            .vm
            .provider_tabs
            .iter()
            .any(|tab| tab.id == "antigravity" && tab.active));
    }
}
