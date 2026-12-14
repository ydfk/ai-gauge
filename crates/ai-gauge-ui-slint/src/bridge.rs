use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use ai_gauge_core::{
    config::{AppConfig, DisplayMode},
    model::SourcePreference,
    presentation::{DashboardViewModel, ProviderDetailVM},
};
use slint::{ComponentHandle, LogicalSize, Model, ModelRc, Timer, VecModel, WindowSize};

use crate::{
    backend::DesktopWindowBackend, AppTray, CreditDisplay, GaugeData, HoverCardWindow,
    HoverProviderItem, PanelPage, PanelWindow, ProviderTab, TopMetricItem, TopWidget,
};

pub const TOP_HEIGHT: f32 = 22.0;
pub const HOVER_WIDTH: f32 = 304.0;
pub const PANEL_WIDTH: f32 = 376.0;
pub const PANEL_HEIGHT: f32 = 510.0;

#[derive(Clone)]
pub struct UiBridge {
    pub top: slint::Weak<TopWidget>,
    pub hover: slint::Weak<HoverCardWindow>,
    pub panel: slint::Weak<PanelWindow>,
    pub tray: slint::Weak<AppTray>,
    pub hover_seq: Arc<AtomicU64>,
    pub backend: Arc<dyn DesktopWindowBackend>,
}

impl UiBridge {
    pub fn apply_view_model(&self, vm: &DashboardViewModel, config: &AppConfig) {
        let enabled_count = config.enabled_providers().len();
        let data = to_gauge_data(&vm.active_detail);
        let metrics: Vec<TopMetricItem> = vm
            .top_metrics
            .iter()
            .map(|item| TopMetricItem {
                id: item.id.clone().into(),
                short_label: item.short_label.clone().into(),
                value_text: item.value_text.clone().into(),
                remaining: item.remaining,
                known: item.known,
            })
            .collect();
        let tabs: Vec<ProviderTab> = vm
            .provider_tabs
            .iter()
            .map(|tab| ProviderTab {
                id: tab.id.clone().into(),
                name: tab.name.clone().into(),
                badge_text: tab.badge_text.clone().into(),
                remaining: tab.remaining,
                known: tab.known,
                active: tab.active,
            })
            .collect();
        let hover_items: Vec<HoverProviderItem> = vm
            .hover_items
            .iter()
            .map(|item| HoverProviderItem {
                name: item.name.clone().into(),
                plan_text: item.plan_text.clone().into(),
                status_text: item.status_text.clone().into(),
                has_usage: item.has_usage,
                five_text: item.five_text.clone().into(),
                five_reset: item.five_reset.clone().into(),
                five_remaining: item.five_remaining,
                five_unlimited: item.five_unlimited,
                seven_text: item.seven_text.clone().into(),
                seven_reset: item.seven_reset.clone().into(),
                seven_remaining: item.seven_remaining,
            })
            .collect();

        if let Some(top) = self.top.upgrade() {
            top.set_metrics(ModelRc::new(VecModel::from(metrics)));
            let width = top_width(top.get_display_mode().as_str(), enabled_count);
            set_logical_size(top.window(), width, TOP_HEIGHT);
        }
        if let Some(hover) = self.hover.upgrade() {
            let count = hover_items.len();
            hover.set_items(ModelRc::new(VecModel::from(hover_items)));
            hover.set_panel_opacity(config.desktop.windows.opacity);
            set_logical_size(hover.window(), HOVER_WIDTH, hover_height(count));
        }
        if let Some(panel) = self.panel.upgrade() {
            panel.set_data(data);
            panel.set_provider_tabs(ModelRc::new(VecModel::from(tabs)));
            panel.set_version_text(vm.version_text.clone().into());
        }
        if let Some(tray) = self.tray.upgrade() {
            tray.set_status_tooltip(vm.tray_tooltip.clone().into());
        }
    }

    pub fn sync_chrome_config(&self, config: &AppConfig, app_version: &str) {
        let win_cfg = &config.desktop.windows;
        let mode_str = display_mode_str(win_cfg.top_bar_display);
        let enabled_count = config.enabled_providers().len();
        if let Some(top) = self.top.upgrade() {
            top.set_display_mode(mode_str.into());
            top.set_pinned(win_cfg.top_always_on_top);
            top.set_locked(win_cfg.top_lock_position);
            top.set_panel_opacity(win_cfg.opacity);
            style_top_later(top.as_weak(), enabled_count, Arc::clone(&self.backend));
        }
        if let Some(hover) = self.hover.upgrade() {
            hover.set_panel_opacity(win_cfg.opacity);
        }
        if let Some(tray) = self.tray.upgrade() {
            tray.set_top_pinned(win_cfg.top_always_on_top);
            tray.set_top_locked(win_cfg.top_lock_position);
            tray.set_version_text(app_version.into());
        }
        self.sync_visibility();
    }

    pub fn sync_config(&self, config: &AppConfig, app_version: &str) {
        let win_cfg = &config.desktop.windows;
        let mode_str = display_mode_str(win_cfg.top_bar_display);
        self.sync_chrome_config(config, app_version);
        if let Some(panel) = self.panel.upgrade() {
            panel.set_desktop_section_title(self.backend.desktop_section_title().into());
            panel.set_start_on_boot(config.start_on_boot);
            panel.set_show_top(win_cfg.show_top_on_startup);
            panel.set_top_pinned(win_cfg.top_always_on_top);
            panel.set_top_locked(win_cfg.top_lock_position);
            panel.set_oled_shift(win_cfg.oled_shift_enabled);
            panel.set_panel_opacity(win_cfg.opacity * 100.0);
            panel.set_display_mode(mode_str.into());
            panel.set_refresh_seconds(config.refresh_interval_seconds.to_string().into());
            panel.set_codex_enabled(config.providers.codex.enabled);
            panel.set_codex_command(config.providers.codex.command.clone().into());
            panel.set_provider(
                match config.providers.codex.preferred_source {
                    SourcePreference::Primary => "app-server",
                    SourcePreference::Fallback => "api",
                }
                .into(),
            );
            panel.set_gemini_enabled(config.providers.antigravity.enabled);
            panel.set_gemini_command(config.providers.antigravity.command.clone().into());
            panel.set_gemini_source(
                match config.providers.antigravity.preferred_source {
                    SourcePreference::Primary => "cli",
                    SourcePreference::Fallback => "api",
                }
                .into(),
            );
            panel.set_notification_enabled(config.quota_notification.enabled);
            panel.set_notification_bot_url(config.quota_notification.bot_url.clone().into());
            panel.set_notification_user_id(config.quota_notification.user_id.clone().into());
            panel.set_notification_five_threshold(
                config
                    .quota_notification
                    .five_hour_threshold
                    .to_string()
                    .into(),
            );
            panel.set_notification_seven_threshold(
                config
                    .quota_notification
                    .seven_day_threshold
                    .to_string()
                    .into(),
            );
            panel.set_update_on_start(config.update.check_on_startup);
            panel.set_update_endpoint(config.update.endpoint.clone().into());
            panel.set_version_text(format!("v{app_version}").into());
        }
    }

    pub fn sync_visibility(&self) {
        if let Some(tray) = self.tray.upgrade() {
            tray.set_top_visible(
                self.top
                    .upgrade()
                    .is_some_and(|window| window.window().is_visible()),
            );
        }
    }

    pub fn show_top(&self, enabled_count: usize) {
        if let Some(top) = self.top.upgrade() {
            let width = top_width(top.get_display_mode().as_str(), enabled_count);
            set_logical_size(top.window(), width, TOP_HEIGHT);
            let _ = top.show();
            style_top_later(top.as_weak(), enabled_count, Arc::clone(&self.backend));
        }
        self.sync_visibility();
    }

    pub fn set_top_hover(&self, hovered: bool) {
        let token = self.hover_seq.fetch_add(1, Ordering::AcqRel) + 1;
        if !hovered {
            self.hide_hover();
            return;
        }
        if self
            .panel
            .upgrade()
            .is_some_and(|panel| panel.window().is_visible())
        {
            return;
        }
        let ui = self.clone();
        Timer::single_shot(Duration::from_millis(180), move || {
            if ui.hover_seq.load(Ordering::Acquire) == token {
                ui.show_hover_now();
            }
        });
    }

    pub fn hide_hover(&self) {
        self.hover_seq.fetch_add(1, Ordering::AcqRel);
        if let Some(hover) = self.hover.upgrade() {
            self.backend.hide_native(hover.window());
            let _ = hover.hide();
        }
    }

    fn show_hover_now(&self) {
        let Some(top) = self
            .top
            .upgrade()
            .filter(|window| window.window().is_visible())
        else {
            return;
        };
        if self
            .panel
            .upgrade()
            .is_some_and(|panel| panel.window().is_visible())
        {
            return;
        }
        let Some(hover) = self.hover.upgrade() else {
            return;
        };
        let height = hover_height(hover.get_items().row_count());
        set_logical_size(hover.window(), HOVER_WIDTH, height);
        let _ = hover.show();
        let _ = self.backend.apply_hover_style(hover.window());
        self.backend.place_below(top.window(), hover.window());
        self.backend.show_no_activate(hover.window());

        let top_weak = self.top.clone();
        let hover_weak = self.hover.clone();
        let backend = Arc::clone(&self.backend);
        Timer::single_shot(Duration::from_millis(40), move || {
            if let (Some(top), Some(hover)) = (top_weak.upgrade(), hover_weak.upgrade()) {
                if hover.window().is_visible() {
                    let _ = backend.apply_hover_style(hover.window());
                    backend.place_below(top.window(), hover.window());
                }
            }
        });
    }

    pub fn show_panel(&self, page: PanelPage) {
        self.hide_hover();
        let Some(panel) = self.panel.upgrade() else {
            return;
        };
        panel.set_page(page);
        set_logical_size(panel.window(), PANEL_WIDTH, PANEL_HEIGHT);
        let _ = panel.show();
        style_later(
            panel.as_weak(),
            false,
            PANEL_WIDTH,
            PANEL_HEIGHT,
            Arc::clone(&self.backend),
        );

        let panel_weak = panel.as_weak();
        let top_weak = self.top.clone();
        let backend = Arc::clone(&self.backend);
        Timer::single_shot(Duration::from_millis(100), move || {
            let Some(panel) = panel_weak.upgrade() else {
                return;
            };
            if let Some(top) = top_weak.upgrade().filter(|top| top.window().is_visible()) {
                backend.place_below(top.window(), panel.window());
            } else {
                let (width, height) = backend.scaled_size(PANEL_WIDTH as i32, PANEL_HEIGHT as i32);
                let (x, y) = backend.default_main_position(width, height);
                backend.set_position(panel.window(), x, y);
            }
            backend.bring_to_front(panel.window());
        });
    }

    pub fn toggle_panel(&self) {
        self.hide_hover();
        if let Some(panel) = self.panel.upgrade() {
            if panel.window().is_visible() {
                let _ = panel.hide();
            } else {
                self.show_panel(PanelPage::Usage);
            }
        }
    }

    pub fn bring_visible_to_front(&self) {
        if let Some(top) = self
            .top
            .upgrade()
            .filter(|value| value.window().is_visible())
        {
            self.backend.bring_to_front(top.window());
        }
        if let Some(panel) = self
            .panel
            .upgrade()
            .filter(|value| value.window().is_visible())
        {
            self.backend.bring_to_front(panel.window());
        }
    }

    pub fn set_update_message(&self, message: &str) {
        if let Some(panel) = self.panel.upgrade() {
            panel.set_update_status_text(message.into());
        }
    }

    pub fn set_notification_message(&self, message: &str) {
        if let Some(panel) = self.panel.upgrade() {
            panel.set_notification_status_text(message.into());
            panel.set_notification_testing(false);
        }
    }

    pub fn set_notification_testing(&self, testing: bool) {
        if let Some(panel) = self.panel.upgrade() {
            panel.set_notification_testing(testing);
        }
    }

    pub fn set_login_message(&self, message: &str) {
        if let Some(panel) = self.panel.upgrade() {
            panel.set_login_action_text(message.into());
        }
    }

    pub fn set_update_state(&self, message: &str, label: &str, available: bool) {
        self.set_update_message(message);
        if let Some(panel) = self.panel.upgrade() {
            panel.set_update_action_label(label.into());
            panel.set_update_available(available);
        }
        if let Some(tray) = self.tray.upgrade() {
            tray.set_update_label(label.into());
            tray.set_update_available(available);
        }
    }
}

fn to_gauge_data(detail: &ProviderDetailVM) -> GaugeData {
    let items: Vec<CreditDisplay> = detail
        .detail_items
        .iter()
        .map(|item| CreditDisplay {
            title: item.title.clone().into(),
            status: item.status.clone().into(),
            expiry: item.subtitle.clone().into(),
            available: item.available,
        })
        .collect();
    GaugeData {
        provider_id: detail.provider_id.clone().into(),
        provider_name: detail.provider_name.clone().into(),
        has_enabled_providers: detail.has_enabled_providers,
        status_text: detail.status_text.clone().into(),
        login_needed: detail.login_needed,
        login_action_label: detail.login_action_label.clone().into(),
        plan_text: detail.plan_text.clone().into(),
        source_text: detail.source_text.clone().into(),
        five_used_text: detail.five_used_text.clone().into(),
        five_remaining_text: detail.five_remaining_text.clone().into(),
        five_reset_text: detail.five_reset_text.clone().into(),
        five_remaining: detail.five_remaining,
        five_visible: detail.five_visible,
        five_unlimited: detail.five_unlimited,
        seven_used_text: detail.seven_used_text.clone().into(),
        seven_remaining_text: detail.seven_remaining_text.clone().into(),
        seven_reset_text: detail.seven_reset_text.clone().into(),
        seven_remaining: detail.seven_remaining,
        extra_fact_label: detail.extra_fact_label.clone().into(),
        extra_fact_value: detail.extra_fact_value.clone().into(),
        credit_total_text: detail.detail_section_title.clone().into(),
        credit_items: ModelRc::new(VecModel::from(items)),
        updated_text: detail.updated_text.clone().into(),
    }
}

pub fn top_width(display_mode: &str, enabled_count: usize) -> f32 {
    if display_mode == "icon-only" || enabled_count == 0 {
        34.0
    } else {
        33.0 + (enabled_count as f32) * 43.0 + ((enabled_count - 1) as f32) * 10.0 + 8.0
    }
}

pub fn hover_height(item_count: usize) -> f32 {
    if item_count == 0 {
        54.0
    } else {
        16.0 + (item_count as f32) * 74.0 + ((item_count - 1) as f32) * 8.0
    }
}

pub fn display_mode_str(mode: DisplayMode) -> &'static str {
    match mode {
        DisplayMode::IconOnly => "icon-only",
        DisplayMode::Summary => "summary",
    }
}

fn style_top_later(
    weak: slint::Weak<TopWidget>,
    enabled_count: usize,
    backend: Arc<dyn DesktopWindowBackend>,
) {
    Timer::single_shot(Duration::from_millis(80), move || {
        if let Some(top) = weak.upgrade() {
            let width = top_width(top.get_display_mode().as_str(), enabled_count);
            set_logical_size(top.window(), width, TOP_HEIGHT);
            let _ = backend.apply_native_style(top.window(), top.get_pinned());
        }
    });
}

pub fn style_later<T>(
    weak: slint::Weak<T>,
    topmost: bool,
    width: f32,
    height: f32,
    backend: Arc<dyn DesktopWindowBackend>,
) where
    T: ComponentHandle + 'static,
{
    Timer::single_shot(Duration::from_millis(80), move || {
        if let Some(component) = weak.upgrade() {
            set_logical_size(component.window(), width, height);
            let _ = backend.apply_native_style(component.window(), topmost);
        }
    });
}

pub fn set_logical_size(window: &slint::Window, width: f32, height: f32) {
    window.set_size(WindowSize::Logical(LogicalSize::new(width, height)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_width_and_hover_height_adapt_to_counts() {
        assert_eq!(top_width("icon-only", 2), 34.0);
        assert_eq!(top_width("summary", 0), 34.0);
        assert_eq!(top_width("summary", 1), 84.0);
        assert_eq!(top_width("summary", 2), 137.0);

        assert_eq!(hover_height(0), 54.0);
        assert_eq!(hover_height(1), 90.0);
        assert_eq!(hover_height(2), 172.0);
    }
}
