use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

use slint::{ComponentHandle, Timer, TimerMode};

use crate::{
    config::{AppConfig, GeminiSourcePreference, ProviderPreference, TopBarDisplay},
    model::{ProviderId, ProviderSnapshot, SnapshotStatus},
    providers,
    storage::{AppStorage, ProviderRuntimeState, StateDocument},
    updater::UpdateInfo,
    windows, AppTray, HoverCardWindow, PanelPage, PanelWindow, TopWidget,
};

mod callbacks;
mod notification_flow;
mod ui_bridge;
mod update_flow;

use callbacks::wire_callbacks;
use ui_bridge::{
    display_mode, set_logical_size, style_later, top_width, UiBridge, PANEL_HEIGHT, PANEL_WIDTH,
    TOP_HEIGHT,
};
use update_flow::{start_update_check, start_update_install};

#[derive(Clone)]
struct Backend {
    config: Arc<Mutex<AppConfig>>,
    state: Arc<Mutex<StateDocument>>,
    storage: AppStorage,
    refreshing: Arc<Mutex<BTreeMap<ProviderId, bool>>>,
    next_refresh: Arc<Mutex<BTreeMap<ProviderId, Instant>>>,
    exiting: Arc<AtomicBool>,
    update: Arc<Mutex<Option<UpdateInfo>>>,
}

pub fn run() -> Result<(), slint::PlatformError> {
    let storage = AppStorage::new();
    let mut config = storage.load_config();
    config.start_on_boot = windows::autostart_enabled();
    let mut state = storage.load_state();
    if !config.quota_notification.enabled {
        for entry in state.providers.values_mut() {
            entry.quota_notification = Default::default();
        }
    }

    let top = TopWidget::new()?;
    let hover = HoverCardWindow::new()?;
    let panel = PanelWindow::new()?;
    let tray = AppTray::new()?;
    let bridge = UiBridge {
        top: top.as_weak(),
        hover: hover.as_weak(),
        panel: panel.as_weak(),
        tray: tray.as_weak(),
        hover_seq: Arc::new(AtomicU64::new(0)),
    };
    let backend = Backend {
        config: Arc::new(Mutex::new(config.clone())),
        state: Arc::new(Mutex::new(state.clone())),
        storage,
        refreshing: Arc::new(Mutex::new(BTreeMap::new())),
        next_refresh: Arc::new(Mutex::new(BTreeMap::new())),
        exiting: Arc::new(AtomicBool::new(false)),
        update: Arc::new(Mutex::new(None)),
    };

    let snapshots = state.snapshot_map();
    bridge.apply_all(&config, &snapshots);
    bridge.sync_config(&config);
    configure_initial_windows(&bridge, &config);
    wire_callbacks(&bridge, &backend);

    tray.show()?;
    style_later(panel.as_weak(), false, PANEL_WIDTH, PANEL_HEIGHT);
    if config.show_top_on_startup {
        bridge.show_top(config.enabled_providers().len());
    }
    let position_timer = start_position_persistence(bridge.clone(), backend.clone());
    let oled_timer = start_oled_shift(bridge.clone(), backend.clone());
    start_refresh_loop(bridge.clone(), backend.clone());
    if config.update.check_on_startup {
        start_update_check(bridge.clone(), backend.clone());
    }

    let result = slint::run_event_loop_until_quit();
    backend.exiting.store(true, Ordering::Release);
    drop(position_timer);
    drop(oled_timer);
    result
}

fn configure_initial_windows(bridge: &UiBridge, config: &AppConfig) {
    if let Some(top) = bridge.top.upgrade() {
        let logical_width = top_width(
            display_mode(config.top_bar_display),
            config.enabled_providers().len(),
        );
        set_logical_size(top.window(), logical_width, TOP_HEIGHT);
        let (physical_width, _) = windows::scaled_size(logical_width as i32, TOP_HEIGHT as i32);
        let default = windows::default_top_position(physical_width);
        let x = config
            .windows
            .top_x
            .filter(|x| windows::valid_saved_position(*x, 0))
            .unwrap_or(default.0);
        windows::set_position(top.window(), x, default.1);
        top.set_pinned(config.top_always_on_top);
        top.set_locked(config.top_lock_position);
        top.set_panel_opacity(config.opacity);
    }
    if let Some(panel) = bridge.panel.upgrade() {
        set_logical_size(panel.window(), PANEL_WIDTH, PANEL_HEIGHT);
        let (width, height) = windows::scaled_size(PANEL_WIDTH as i32, PANEL_HEIGHT as i32);
        let (x, y) = windows::default_main_position(width, height);
        windows::set_position(panel.window(), x, y);
    }
}

fn request_all_refresh(bridge: &UiBridge, backend: &Backend) {
    let enabled = lock(&backend.config).enabled_providers();
    for provider in enabled {
        request_provider_refresh(provider, bridge.clone(), backend.clone());
    }
}

fn request_provider_refresh(provider: ProviderId, bridge: UiBridge, backend: Backend) {
    {
        let mut refreshing = lock(&backend.refreshing);
        if refreshing.get(&provider).copied().unwrap_or(false) {
            return;
        }
        refreshing.insert(provider, true);
    }

    thread::spawn(move || {
        let config = lock(&backend.config).clone();
        if !config.is_enabled(provider) {
            lock(&backend.refreshing).insert(provider, false);
            return;
        }
        let current = providers::refresh_provider(provider, &config);
        let (snapshots, failures) = merge_with_last_success(provider, current.clone(), &backend);
        let delay = backoff_delay(failures, config.refresh_interval_seconds);
        lock(&backend.next_refresh).insert(provider, Instant::now() + Duration::from_secs(delay));

        let latest_config = lock(&backend.config).clone();
        let ui = bridge.clone();
        let _ = slint::invoke_from_event_loop(move || ui.apply_all(&latest_config, &snapshots));
        notification_flow::notify_recovery(&current, &bridge, &backend);
        lock(&backend.refreshing).insert(provider, false);
    });
}

fn merge_with_last_success(
    provider: ProviderId,
    mut snapshot: ProviderSnapshot,
    backend: &Backend,
) -> (BTreeMap<ProviderId, ProviderSnapshot>, u32) {
    let mut state = lock(&backend.state);
    let has_usage = snapshot.has_usage();
    let entry = state
        .providers
        .entry(provider)
        .or_insert_with(ProviderRuntimeState::default);

    if snapshot.status != SnapshotStatus::Ok && !has_usage {
        if let Some(last) = entry.last_snapshot.as_ref() {
            snapshot.primary_window = last.primary_window.clone();
            snapshot.primary_window_unlimited = last.primary_window_unlimited;
            snapshot.secondary_window = last.secondary_window.clone();
            snapshot.credits = snapshot.credits.or_else(|| last.credits.clone());
            snapshot.extra_section_title = snapshot
                .extra_section_title
                .or_else(|| last.extra_section_title.clone());
            if snapshot.extra_items.is_empty() {
                snapshot.extra_items = last.extra_items.clone();
            }
            snapshot.plan_type = snapshot.plan_type.or_else(|| last.plan_type.clone());
        }
        entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
    } else {
        entry.consecutive_failures = 0;
        entry.last_success_at = Some(snapshot.updated_at);
    }
    let failures = entry.consecutive_failures;
    entry.last_snapshot = Some(snapshot);
    let snapshot_map = state.snapshot_map();
    backend.storage.save_state(&state);
    (snapshot_map, failures)
}

fn backoff_delay(failures: u32, configured: u64) -> u64 {
    match failures {
        0 => configured,
        1 => 30,
        2 => 60,
        3 => 120,
        _ => 300,
    }
}

fn start_refresh_loop(bridge: UiBridge, backend: Backend) {
    request_all_refresh(&bridge, &backend);
    thread::spawn(move || {
        while !backend.exiting.load(Ordering::Acquire) {
            thread::sleep(Duration::from_secs(1));
            if backend.exiting.load(Ordering::Acquire) {
                break;
            }
            let enabled = lock(&backend.config).enabled_providers();
            let now = Instant::now();
            for provider in enabled {
                let due = lock(&backend.next_refresh)
                    .get(&provider)
                    .is_some_and(|next| now >= *next);
                if due {
                    request_provider_refresh(provider, bridge.clone(), backend.clone());
                }
            }
        }
    });
}

fn start_position_persistence(bridge: UiBridge, backend: Backend) -> Timer {
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(2), move || {
        let mut config = lock(&backend.config);
        let mut changed = false;
        if let Some(top) = bridge.top.upgrade() {
            if top.window().is_visible() {
                if let Some((x, _)) = windows::position(top.window()) {
                    if windows::valid_saved_position(x, 0) && config.windows.top_x != Some(x) {
                        config.windows.top_x = Some(x);
                        changed = true;
                    }
                }
            }
        }
        if changed {
            backend.storage.save_config(&config);
        }
    });
    timer
}

fn start_oled_shift(bridge: UiBridge, backend: Backend) -> Timer {
    let timer = Timer::default();
    let step = Arc::new(Mutex::new(0usize));
    timer.start(TimerMode::Repeated, Duration::from_secs(300), move || {
        if !lock(&backend.config).oled_shift_enabled {
            return;
        }
        let offsets = [(-1, 0), (1, 0)];
        let mut index = lock(&step);
        *index = (*index + 1) % offsets.len();
        let (dx, _) = offsets[*index];
        if let Some(top) = bridge.top.upgrade() {
            if let Some((x, _)) = windows::position(top.window()) {
                windows::set_position(top.window(), x + dx, 0);
            }
        }
    });
    timer
}

fn select_provider(provider_id: &str, bridge: &UiBridge, backend: &Backend) {
    let Some(provider) = ProviderId::from_id(provider_id) else {
        return;
    };
    let saved = {
        let mut config = lock(&backend.config);
        if !config.is_enabled(provider) || config.active_provider == provider {
            return;
        }
        config.active_provider = provider;
        backend.storage.save_config(&config);
        config.clone()
    };
    let snapshots = lock(&backend.state).snapshot_map();
    bridge.set_login_message("");
    bridge.apply_all(&saved, &snapshots);
}

fn save_settings(window: &PanelWindow, bridge: &UiBridge, backend: &Backend) {
    let mut config = lock(&backend.config);
    let previous_start_on_boot = config.start_on_boot;
    let previous_show_top = config.show_top_on_startup;
    let previous_codex_enabled = config.providers.codex.enabled;
    let previous_antigravity_enabled = config.providers.antigravity.enabled;
    let previous_interval = config.refresh_interval_seconds;
    let previous_notification = config.quota_notification.clone();

    config.start_on_boot = window.get_start_on_boot();
    config.show_top_on_startup = window.get_show_top();
    config.top_bar_display = match window.get_display_mode().as_str() {
        "icon-only" => TopBarDisplay::IconOnly,
        _ => TopBarDisplay::Summary,
    };
    config.top_always_on_top = window.get_top_pinned();
    config.top_lock_position = window.get_top_locked();
    config.oled_shift_enabled = window.get_oled_shift();
    config.opacity = (window.get_panel_opacity() / 100.0).clamp(0.68, 1.0);
    config.refresh_interval_seconds = window
        .get_refresh_seconds()
        .parse::<u64>()
        .unwrap_or(config.refresh_interval_seconds)
        .clamp(30, 3600);

    config.providers.codex.enabled = window.get_codex_enabled();
    config.providers.codex.command = window.get_codex_command().trim().to_string();
    config.providers.codex.preferred_source = if window.get_provider().eq_ignore_ascii_case("api") {
        ProviderPreference::Api
    } else {
        ProviderPreference::AppServer
    };

    config.providers.antigravity.enabled = window.get_gemini_enabled();
    config.providers.antigravity.command = window.get_gemini_command().trim().to_string();
    config.providers.antigravity.preferred_source =
        if window.get_gemini_source().eq_ignore_ascii_case("api") {
            GeminiSourcePreference::Api
        } else {
            GeminiSourcePreference::Cli
        };

    config.update.check_on_startup = window.get_update_on_start();
    config.update.endpoint = window.get_update_endpoint().trim().to_string();
    config.quota_notification.enabled = window.get_notification_enabled();
    config.quota_notification.bot_url = window.get_notification_bot_url().trim().to_string();
    config.quota_notification.user_id = window.get_notification_user_id().trim().to_string();
    config.quota_notification.five_hour_threshold = window
        .get_notification_five_threshold()
        .trim()
        .parse::<i32>()
        .unwrap_or(i32::from(config.quota_notification.five_hour_threshold))
        .clamp(0, 99) as u8;
    config.quota_notification.seven_day_threshold = window
        .get_notification_seven_threshold()
        .trim()
        .parse::<i32>()
        .unwrap_or(i32::from(config.quota_notification.seven_day_threshold))
        .clamp(0, 99) as u8;
    config.normalize();

    if previous_notification != config.quota_notification {
        let mut state = lock(&backend.state);
        for entry in state.providers.values_mut() {
            entry
                .quota_notification
                .reconfigure(&previous_notification, &config.quota_notification);
        }
        if backend.storage.save_state_checked(&state).is_err() {
            bridge.set_notification_message("通知状态保存失败，请检查配置目录写入权限");
        } else {
            bridge.set_notification_message("");
        }
    }

    let saved = config.clone();
    backend.storage.save_config(&saved);
    drop(config);

    if previous_start_on_boot != saved.start_on_boot {
        let _ = windows::set_autostart(saved.start_on_boot);
    }
    let snapshots = lock(&backend.state).snapshot_map();
    bridge.sync_config(&saved);
    bridge.apply_all(&saved, &snapshots);
    if previous_show_top != saved.show_top_on_startup {
        set_top_visible(bridge, backend, saved.show_top_on_startup);
    }

    if !previous_codex_enabled && saved.providers.codex.enabled {
        request_provider_refresh(ProviderId::Codex, bridge.clone(), backend.clone());
    }
    if !previous_antigravity_enabled && saved.providers.antigravity.enabled {
        request_provider_refresh(ProviderId::Antigravity, bridge.clone(), backend.clone());
    }
    if previous_interval != saved.refresh_interval_seconds {
        let now = Instant::now();
        let mut next = lock(&backend.next_refresh);
        for provider in saved.enabled_providers() {
            next.insert(
                provider,
                now + Duration::from_secs(saved.refresh_interval_seconds),
            );
        }
    }
}

fn open_settings(bridge: &UiBridge, backend: &Backend) {
    let config = lock(&backend.config).clone();
    bridge.sync_config(&config);
    bridge.show_panel(PanelPage::Settings);
}

fn open_usage(bridge: &UiBridge) {
    bridge.show_panel(PanelPage::Usage);
}

fn open_active_login(bridge: UiBridge, backend: Backend) {
    let config = lock(&backend.config).clone();
    let provider = config.active_provider;
    thread::spawn(move || {
        let message = providers::open_provider_login(provider, &config);
        let _ = slint::invoke_from_event_loop(move || bridge.set_login_message(message));
    });
}

fn set_top_visible(bridge: &UiBridge, backend: &Backend, visible: bool) {
    let enabled_count = {
        let mut config = lock(&backend.config);
        config.show_top_on_startup = visible;
        backend.storage.save_config(&config);
        config.enabled_providers().len()
    };
    if visible {
        bridge.show_top(enabled_count);
    } else {
        bridge.hide_hover();
        if let Some(top) = bridge.top.upgrade() {
            let _ = top.hide();
        }
    }
    bridge.sync_visibility();
}

fn toggle_top_pin(bridge: &UiBridge, backend: &Backend) {
    let mut config = lock(&backend.config);
    config.top_always_on_top = !config.top_always_on_top;
    backend.storage.save_config(&config);
    bridge.sync_config(&config);
}

fn toggle_top_lock(bridge: &UiBridge, backend: &Backend) {
    let mut config = lock(&backend.config);
    config.top_lock_position = !config.top_lock_position;
    backend.storage.save_config(&config);
    bridge.sync_config(&config);
}

fn quit(backend: &Backend) {
    backend.exiting.store(true, Ordering::Release);
    let _ = slint::quit_event_loop();
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}
