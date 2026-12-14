use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use slint::{ComponentHandle, LogicalSize, Model, ModelRc, Timer, VecModel, WindowSize};

use crate::{
    config::{AppConfig, GeminiSourcePreference, ProviderPreference, TopBarDisplay},
    model::{ProviderId, ProviderSnapshot},
    presentation, windows, AppTray, HoverCardWindow, PanelPage, PanelWindow, TopWidget,
};

pub(super) const TOP_HEIGHT: f32 = 22.0;
pub(super) const HOVER_WIDTH: f32 = 304.0;
pub(super) const PANEL_WIDTH: f32 = 376.0;
pub(super) const PANEL_HEIGHT: f32 = 510.0;

#[derive(Clone)]
pub(super) struct UiBridge {
    pub(super) top: slint::Weak<TopWidget>,
    pub(super) hover: slint::Weak<HoverCardWindow>,
    pub(super) panel: slint::Weak<PanelWindow>,
    pub(super) tray: slint::Weak<AppTray>,
    pub(super) hover_seq: Arc<AtomicU64>,
}

impl UiBridge {
    pub(super) fn apply_all(
        &self,
        config: &AppConfig,
        snapshots: &BTreeMap<ProviderId, ProviderSnapshot>,
    ) {
        let enabled_count = config.enabled_providers().len();
        let active_snapshot = snapshots.get(&config.active_provider);
        let data = presentation::gauge_data(config.active_provider, active_snapshot, enabled_count);
        let metrics = presentation::top_metrics(config, snapshots);
        let tabs = presentation::provider_tabs(config, snapshots);
        let hover_items = presentation::hover_items(config, snapshots);

        if let Some(top) = self.top.upgrade() {
            top.set_metrics(ModelRc::new(VecModel::from(metrics)));
            let width = top_width(top.get_display_mode().as_str(), enabled_count);
            set_logical_size(top.window(), width, TOP_HEIGHT);
        }
        if let Some(hover) = self.hover.upgrade() {
            let count = hover_items.len();
            hover.set_items(ModelRc::new(VecModel::from(hover_items)));
            hover.set_panel_opacity(config.opacity);
            set_logical_size(hover.window(), HOVER_WIDTH, hover_height(count));
        }
        if let Some(panel) = self.panel.upgrade() {
            panel.set_data(data);
            panel.set_provider_tabs(ModelRc::new(VecModel::from(tabs)));
            panel.set_version_text(format!("v{}", env!("CARGO_PKG_VERSION")).into());
        }
        if let Some(tray) = self.tray.upgrade() {
            tray.set_status_tooltip(presentation::tray_tooltip(config, snapshots).into());
        }
    }

    pub(super) fn sync_config(&self, config: &AppConfig) {
        let display_mode = display_mode(config.top_bar_display);
        let enabled_count = config.enabled_providers().len();
        if let Some(top) = self.top.upgrade() {
            top.set_display_mode(display_mode.into());
            top.set_pinned(config.top_always_on_top);
            top.set_locked(config.top_lock_position);
            top.set_panel_opacity(config.opacity);
            style_top_later(top.as_weak(), enabled_count);
        }
        if let Some(hover) = self.hover.upgrade() {
            hover.set_panel_opacity(config.opacity);
        }
        if let Some(panel) = self.panel.upgrade() {
            panel.set_start_on_boot(config.start_on_boot);
            panel.set_show_top(config.show_top_on_startup);
            panel.set_top_pinned(config.top_always_on_top);
            panel.set_top_locked(config.top_lock_position);
            panel.set_oled_shift(config.oled_shift_enabled);
            panel.set_panel_opacity(config.opacity * 100.0);
            panel.set_display_mode(display_mode.into());
            panel.set_refresh_seconds(config.refresh_interval_seconds.to_string().into());
            panel.set_codex_enabled(config.providers.codex.enabled);
            panel.set_codex_command(config.providers.codex.command.clone().into());
            panel.set_provider(
                match config.providers.codex.preferred_source {
                    ProviderPreference::AppServer => "app-server",
                    ProviderPreference::Api => "api",
                }
                .into(),
            );
            panel.set_gemini_enabled(config.providers.antigravity.enabled);
            panel.set_gemini_command(config.providers.antigravity.command.clone().into());
            panel.set_gemini_source(
                match config.providers.antigravity.preferred_source {
                    GeminiSourcePreference::Cli => "cli",
                    GeminiSourcePreference::Api => "api",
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
            panel.set_version_text(format!("v{}", env!("CARGO_PKG_VERSION")).into());
        }
        if let Some(tray) = self.tray.upgrade() {
            tray.set_top_pinned(config.top_always_on_top);
            tray.set_top_locked(config.top_lock_position);
            tray.set_version_text(env!("CARGO_PKG_VERSION").into());
        }
        self.sync_visibility();
    }

    pub(super) fn sync_visibility(&self) {
        if let Some(tray) = self.tray.upgrade() {
            tray.set_top_visible(
                self.top
                    .upgrade()
                    .is_some_and(|window| window.window().is_visible()),
            );
        }
    }

    pub(super) fn show_top(&self, enabled_count: usize) {
        if let Some(top) = self.top.upgrade() {
            let width = top_width(top.get_display_mode().as_str(), enabled_count);
            set_logical_size(top.window(), width, TOP_HEIGHT);
            let _ = top.show();
            style_top_later(top.as_weak(), enabled_count);
        }
        self.sync_visibility();
    }

    pub(super) fn set_top_hover(&self, hovered: bool) {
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

    pub(super) fn hide_hover(&self) {
        self.hover_seq.fetch_add(1, Ordering::AcqRel);
        if let Some(hover) = self.hover.upgrade() {
            windows::hide_native(hover.window());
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
        let _ = windows::apply_hover_style(hover.window());
        windows::place_below(top.window(), hover.window());
        windows::show_no_activate(hover.window());

        let top_weak = self.top.clone();
        let hover_weak = self.hover.clone();
        Timer::single_shot(Duration::from_millis(40), move || {
            if let (Some(top), Some(hover)) = (top_weak.upgrade(), hover_weak.upgrade()) {
                if hover.window().is_visible() {
                    let _ = windows::apply_hover_style(hover.window());
                    windows::place_below(top.window(), hover.window());
                }
            }
        });
    }

    pub(super) fn show_panel(&self, page: PanelPage) {
        self.hide_hover();
        let Some(panel) = self.panel.upgrade() else {
            return;
        };
        panel.set_page(page);
        set_logical_size(panel.window(), PANEL_WIDTH, PANEL_HEIGHT);
        let _ = panel.show();
        style_later(panel.as_weak(), false, PANEL_WIDTH, PANEL_HEIGHT);

        let panel_weak = panel.as_weak();
        let top_weak = self.top.clone();
        Timer::single_shot(Duration::from_millis(100), move || {
            let Some(panel) = panel_weak.upgrade() else {
                return;
            };
            if let Some(top) = top_weak.upgrade().filter(|top| top.window().is_visible()) {
                windows::place_below(top.window(), panel.window());
            } else {
                let (width, height) = windows::scaled_size(PANEL_WIDTH as i32, PANEL_HEIGHT as i32);
                let (x, y) = windows::default_main_position(width, height);
                windows::set_position(panel.window(), x, y);
            }
            windows::bring_to_front(panel.window());
        });
    }

    pub(super) fn toggle_panel(&self) {
        self.hide_hover();
        if let Some(panel) = self.panel.upgrade() {
            if panel.window().is_visible() {
                let _ = panel.hide();
            } else {
                self.show_panel(PanelPage::Usage);
            }
        }
    }

    pub(super) fn bring_visible_to_front(&self) {
        if let Some(top) = self
            .top
            .upgrade()
            .filter(|value| value.window().is_visible())
        {
            windows::bring_to_front(top.window());
        }
        if let Some(panel) = self
            .panel
            .upgrade()
            .filter(|value| value.window().is_visible())
        {
            windows::bring_to_front(panel.window());
        }
    }

    pub(super) fn set_update_message(&self, message: &str) {
        if let Some(panel) = self.panel.upgrade() {
            panel.set_update_status_text(message.into());
        }
    }

    pub(super) fn set_notification_message(&self, message: &str) {
        if let Some(panel) = self.panel.upgrade() {
            panel.set_notification_status_text(message.into());
        }
    }

    pub(super) fn set_login_message(&self, message: &str) {
        if let Some(panel) = self.panel.upgrade() {
            panel.set_login_action_text(message.into());
        }
    }

    pub(super) fn set_update_state(&self, message: &str, label: &str, available: bool) {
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

pub(super) fn top_width(display_mode: &str, enabled_count: usize) -> f32 {
    if display_mode == "icon-only" || enabled_count == 0 {
        34.0
    } else {
        33.0 + (enabled_count as f32) * 43.0 + ((enabled_count - 1) as f32) * 10.0 + 8.0
    }
}

pub(super) fn hover_height(item_count: usize) -> f32 {
    if item_count == 0 {
        54.0
    } else {
        16.0 + (item_count as f32) * 74.0 + ((item_count - 1) as f32) * 8.0
    }
}

pub(super) fn display_mode(mode: TopBarDisplay) -> &'static str {
    match mode {
        TopBarDisplay::IconOnly => "icon-only",
        TopBarDisplay::Summary | TopBarDisplay::FiveAndSeven | TopBarDisplay::FiveHour => "summary",
    }
}

fn style_top_later(weak: slint::Weak<TopWidget>, enabled_count: usize) {
    Timer::single_shot(Duration::from_millis(80), move || {
        if let Some(top) = weak.upgrade() {
            let width = top_width(top.get_display_mode().as_str(), enabled_count);
            set_logical_size(top.window(), width, TOP_HEIGHT);
            let _ = windows::apply_native_style(top.window(), top.get_pinned());
        }
    });
}

pub(super) fn style_later<T>(weak: slint::Weak<T>, topmost: bool, width: f32, height: f32)
where
    T: ComponentHandle + 'static,
{
    Timer::single_shot(Duration::from_millis(80), move || {
        if let Some(component) = weak.upgrade() {
            set_logical_size(component.window(), width, height);
            let _ = windows::apply_native_style(component.window(), topmost);
        }
    });
}

pub(super) fn set_logical_size(window: &slint::Window, width: f32, height: f32) {
    window.set_size(WindowSize::Logical(LogicalSize::new(width, height)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_width_adapts_to_enabled_provider_count() {
        assert_eq!(top_width("icon-only", 2), 34.0);
        assert_eq!(top_width("summary", 0), 34.0);
        assert_eq!(top_width("summary", 1), 84.0);
        assert_eq!(top_width("summary", 2), 137.0);
    }

    #[test]
    fn hover_height_adapts_to_item_count() {
        assert_eq!(hover_height(0), 54.0);
        assert_eq!(hover_height(1), 90.0);
        assert_eq!(hover_height(2), 172.0);
    }
}
