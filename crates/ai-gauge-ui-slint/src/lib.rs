pub mod backend;
mod bridge;
mod update_checks;

use std::{
    sync::{atomic::AtomicU64, Arc, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

use ai_gauge_core::{
    config::{AppConfig, DisplayMode},
    model::SourcePreference,
    presentation::DashboardViewModel,
    scheduler::{EngineObserver, FeedbackKind, GaugeEngine},
};
use slint::{ComponentHandle, Timer, TimerMode};

use backend::{DesktopWindowBackend, UpdaterBackend};
use bridge::{
    display_mode_str, set_logical_size, style_later, top_width, UiBridge, PANEL_HEIGHT,
    PANEL_WIDTH, TOP_HEIGHT,
};
use update_checks::UpdateChecks;

slint::include_modules!();

struct SlintObserver {
    bridge: UiBridge,
}

impl EngineObserver for SlintObserver {
    fn on_state_changed(&self, vm: DashboardViewModel, config: AppConfig) {
        let bridge = self.bridge.clone();
        let _ = slint::invoke_from_event_loop(move || {
            bridge.apply_view_model(&vm, &config);
        });
    }

    fn on_feedback(&self, kind: FeedbackKind, message: String) {
        let bridge = self.bridge.clone();
        let _ = slint::invoke_from_event_loop(move || match kind {
            FeedbackKind::Login => bridge.set_login_message(&message),
            FeedbackKind::Notification => bridge.set_notification_message(&message),
            FeedbackKind::Config => bridge.set_notification_message(&message),
        });
    }
}

#[derive(Clone)]
struct AppRuntime {
    engine: Arc<GaugeEngine>,
    updater: Arc<dyn UpdaterBackend>,
    update_checks: Arc<Mutex<UpdateChecks>>,
    app_version: String,
}

pub fn run(
    app_version: &str,
    window_backend: Arc<dyn DesktopWindowBackend>,
    updater_backend: Arc<dyn UpdaterBackend>,
) -> Result<(), slint::PlatformError> {
    window_backend.initialize_dpi_awareness();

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
        backend: Arc::clone(&window_backend),
    };

    let observer = Arc::new(SlintObserver {
        bridge: bridge.clone(),
    });
    let engine = GaugeEngine::new(observer, app_version);
    let runtime = AppRuntime {
        engine: Arc::clone(&engine),
        updater: updater_backend,
        update_checks: Arc::default(),
        app_version: app_version.to_string(),
    };

    let (initial_vm, initial_config) = engine.current_state();
    bridge.apply_view_model(&initial_vm, &initial_config);
    bridge.sync_config(&initial_config, app_version);
    configure_initial_windows(&bridge, &initial_config);
    wire_callbacks(&bridge, &runtime);

    tray.show()?;
    style_later(
        panel.as_weak(),
        false,
        PANEL_WIDTH,
        PANEL_HEIGHT,
        Arc::clone(&window_backend),
    );
    if initial_config.desktop.windows.show_top_on_startup {
        bridge.show_top(initial_config.enabled_providers().len());
    }

    let position_timer = start_position_persistence(bridge.clone(), runtime.clone());
    let oled_timer = start_oled_shift(bridge.clone(), runtime.clone());
    engine.start();
    if initial_config.update.check_on_startup {
        start_update_check(bridge.clone(), runtime.clone());
    }

    let result = slint::run_event_loop_until_quit();
    engine.stop();
    drop(position_timer);
    drop(oled_timer);
    result
}

fn configure_initial_windows(bridge: &UiBridge, config: &AppConfig) {
    let win_cfg = &config.desktop.windows;
    if let Some(top) = bridge.top.upgrade() {
        let logical_width = top_width(
            display_mode_str(win_cfg.top_bar_display),
            config.enabled_providers().len(),
        );
        set_logical_size(top.window(), logical_width, TOP_HEIGHT);
        let (physical_width, _) = bridge
            .backend
            .scaled_size(logical_width as i32, TOP_HEIGHT as i32);
        let default = bridge.backend.default_top_position(physical_width);
        let x = win_cfg
            .top_x
            .filter(|x| bridge.backend.valid_saved_position(*x, 0))
            .unwrap_or(default.0);
        bridge.backend.set_position(top.window(), x, default.1);
        top.set_pinned(win_cfg.top_always_on_top);
        top.set_locked(win_cfg.top_lock_position);
        top.set_panel_opacity(win_cfg.opacity);
    }
    if let Some(panel) = bridge.panel.upgrade() {
        set_logical_size(panel.window(), PANEL_WIDTH, PANEL_HEIGHT);
        let (width, height) = bridge
            .backend
            .scaled_size(PANEL_WIDTH as i32, PANEL_HEIGHT as i32);
        let (x, y) = bridge.backend.default_main_position(width, height);
        bridge.backend.set_position(panel.window(), x, y);
    }
}

fn wire_callbacks(bridge: &UiBridge, runtime: &AppRuntime) {
    wire_top_callbacks(bridge, runtime);
    wire_panel_callbacks(bridge, runtime);
    wire_tray_callbacks(bridge, runtime);
}

fn wire_top_callbacks(bridge: &UiBridge, runtime: &AppRuntime) {
    let Some(top) = bridge.top.upgrade() else {
        return;
    };
    let engine = Arc::clone(&runtime.engine);
    top.on_refresh(move || engine.refresh_all());

    let last_click = Arc::new(Mutex::new(None::<Instant>));
    let ui = bridge.clone();
    top.on_toggle_panel(move || {
        let now = Instant::now();
        let mut last = lock(&last_click);
        if last.is_some_and(|value| now.duration_since(value) < Duration::from_millis(250)) {
            return;
        }
        *last = Some(now);
        ui.toggle_panel();
    });

    let ui = bridge.clone();
    top.on_hover_changed(move |hovered| ui.set_top_hover(hovered));

    let ui = bridge.clone();
    let rt = runtime.clone();
    top.on_hide_window(move || set_top_visible(&ui, &rt, false));

    let weak = top.as_weak();
    let panel_weak = bridge.panel.clone();
    let ui_drag = bridge.clone();
    let engine = Arc::clone(&runtime.engine);
    top.on_start_drag(move || {
        ui_drag.hide_hover();
        if !engine.config().desktop.windows.top_lock_position {
            if let Some(window) = weak.upgrade() {
                let panel = panel_weak
                    .upgrade()
                    .filter(|panel| panel.window().is_visible());
                ui_drag.backend.begin_horizontal_drag(
                    window.window(),
                    panel.as_ref().map(|panel| panel.window()),
                );
            }
        }
    });

    let ui = bridge.clone();
    let rt = runtime.clone();
    top.on_toggle_pin(move || toggle_top_pin(&ui, &rt));

    let ui = bridge.clone();
    let rt = runtime.clone();
    top.on_toggle_lock(move || toggle_top_lock(&ui, &rt));
}

fn wire_panel_callbacks(bridge: &UiBridge, runtime: &AppRuntime) {
    let Some(panel) = bridge.panel.upgrade() else {
        return;
    };
    let engine = Arc::clone(&runtime.engine);
    panel.on_refresh(move || engine.refresh_all());

    let weak = panel.as_weak();
    let ui = bridge.clone();
    let rt = runtime.clone();
    panel.on_close_window(move || {
        if let Some(window) = weak.upgrade() {
            save_settings(&window, &ui, &rt);
            let _ = window.hide();
        }
    });

    let engine = Arc::clone(&runtime.engine);
    panel.on_open_login(move || engine.trigger_active_login());

    let engine = Arc::clone(&runtime.engine);
    panel.on_select_provider(move |provider_id| engine.select_provider(provider_id.as_str()));

    let weak = panel.as_weak();
    let ui = bridge.clone();
    let rt = runtime.clone();
    panel.on_settings_changed(move || {
        if let Some(window) = weak.upgrade() {
            save_settings(&window, &ui, &rt);
        }
    });

    let weak = panel.as_weak();
    let ui = bridge.clone();
    let rt = runtime.clone();
    panel.on_test_notification(move || {
        if let Some(window) = weak.upgrade() {
            save_settings(&window, &ui, &rt);
            ui.set_notification_testing(true);
            rt.engine.send_test_notification();
        }
    });

    let ui = bridge.clone();
    let rt = runtime.clone();
    panel.on_update_endpoint_edited(move || {
        lock(&rt.update_checks).invalidate();
        ui.set_update_state("更新地址已修改，请重新检查", "检查更新", false);
    });

    let ui = bridge.clone();
    let rt = runtime.clone();
    panel.on_check_update(move || start_update_check(ui.clone(), rt.clone()));

    let ui = bridge.clone();
    let rt = runtime.clone();
    panel.on_install_update(move || start_update_install(ui.clone(), rt.clone()));

    let rt = runtime.clone();
    panel.on_quit_app(move || quit(&rt));
}

fn wire_tray_callbacks(bridge: &UiBridge, runtime: &AppRuntime) {
    let Some(tray) = bridge.tray.upgrade() else {
        return;
    };
    let last_click = Arc::new(Mutex::new(None::<Instant>));
    let ui = bridge.clone();
    tray.on_show_all(move || {
        let now = Instant::now();
        let mut last = lock(&last_click);
        if last.is_some_and(|value| now.duration_since(value) < Duration::from_millis(450)) {
            ui.bring_visible_to_front();
            *last = None;
        } else {
            *last = Some(now);
        }
    });

    let ui = bridge.clone();
    let rt = runtime.clone();
    tray.on_toggle_top(move || {
        let visible = ui
            .top
            .upgrade()
            .is_some_and(|window| window.window().is_visible());
        set_top_visible(&ui, &rt, !visible);
    });

    let ui = bridge.clone();
    tray.on_open_detail(move || ui.show_panel(PanelPage::Usage));

    let ui = bridge.clone();
    let rt = runtime.clone();
    tray.on_open_settings(move || {
        let config = rt.engine.config();
        ui.sync_config(&config, &rt.app_version);
        ui.show_panel(PanelPage::Settings);
    });

    let engine = Arc::clone(&runtime.engine);
    tray.on_refresh(move || engine.refresh_all());

    let ui = bridge.clone();
    let rt = runtime.clone();
    tray.on_toggle_top_pin(move || toggle_top_pin(&ui, &rt));

    let ui = bridge.clone();
    let rt = runtime.clone();
    tray.on_toggle_top_lock(move || toggle_top_lock(&ui, &rt));

    let ui = bridge.clone();
    let rt = runtime.clone();
    tray.on_update_action(move || {
        if lock(&rt.update_checks).available().is_some() {
            start_update_install(ui.clone(), rt.clone());
        } else {
            start_update_check(ui.clone(), rt.clone());
        }
    });

    let rt = runtime.clone();
    tray.on_quit_app(move || quit(&rt));
}

fn save_settings(window: &PanelWindow, bridge: &UiBridge, runtime: &AppRuntime) {
    let mut config = runtime.engine.config();
    let previous_show_top = config.desktop.windows.show_top_on_startup;

    config.start_on_boot = window.get_start_on_boot();
    config.desktop.windows.show_top_on_startup = window.get_show_top();
    config.desktop.windows.top_bar_display = match window.get_display_mode().as_str() {
        "icon-only" => DisplayMode::IconOnly,
        _ => DisplayMode::Summary,
    };
    config.desktop.windows.top_always_on_top = window.get_top_pinned();
    config.desktop.windows.top_lock_position = window.get_top_locked();
    config.desktop.windows.oled_shift_enabled = window.get_oled_shift();
    config.desktop.windows.opacity = (window.get_panel_opacity() / 100.0).clamp(0.68, 1.0);
    config.refresh_interval_seconds = window
        .get_refresh_seconds()
        .parse::<u64>()
        .unwrap_or(config.refresh_interval_seconds)
        .clamp(30, 3600);

    config.providers.codex.enabled = window.get_codex_enabled();
    config.providers.codex.command = window.get_codex_command().trim().to_string();
    config.providers.codex.preferred_source = if window.get_provider().eq_ignore_ascii_case("api") {
        SourcePreference::Fallback
    } else {
        SourcePreference::Primary
    };

    config.providers.antigravity.enabled = window.get_gemini_enabled();
    config.providers.antigravity.command = window.get_gemini_command().trim().to_string();
    config.providers.antigravity.preferred_source = SourcePreference::Primary;
    config.providers.antigravity.plan_override = window.get_gemini_plan().trim().to_string();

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

    let next_show_top = config.desktop.windows.show_top_on_startup;
    runtime.engine.update_config(config, true);
    let saved = runtime.engine.config();
    bridge.sync_chrome_config(&saved, &runtime.app_version);
    if previous_show_top != next_show_top {
        set_top_visible(bridge, runtime, next_show_top);
    }
}

fn set_top_visible(bridge: &UiBridge, runtime: &AppRuntime, visible: bool) {
    let mut config = runtime.engine.config();
    config.desktop.windows.show_top_on_startup = visible;
    let enabled_count = config.enabled_providers().len();
    runtime.engine.update_config(config, false);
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

fn toggle_top_pin(bridge: &UiBridge, runtime: &AppRuntime) {
    let mut config = runtime.engine.config();
    config.desktop.windows.top_always_on_top = !config.desktop.windows.top_always_on_top;
    runtime.engine.update_config(config.clone(), false);
    bridge.sync_config(&config, &runtime.app_version);
}

fn toggle_top_lock(bridge: &UiBridge, runtime: &AppRuntime) {
    let mut config = runtime.engine.config();
    config.desktop.windows.top_lock_position = !config.desktop.windows.top_lock_position;
    runtime.engine.update_config(config.clone(), false);
    bridge.sync_config(&config, &runtime.app_version);
}

fn start_position_persistence(bridge: UiBridge, runtime: AppRuntime) -> Timer {
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(2), move || {
        if let Some(top) = bridge.top.upgrade() {
            if top.window().is_visible() {
                if let Some((x, _)) = bridge.backend.position(top.window()) {
                    if bridge.backend.valid_saved_position(x, 0) {
                        runtime.engine.update_windows_top_x(x);
                    }
                }
            }
        }
    });
    timer
}

fn start_oled_shift(bridge: UiBridge, runtime: AppRuntime) -> Timer {
    let timer = Timer::default();
    let step = Arc::new(Mutex::new(0usize));
    timer.start(TimerMode::Repeated, Duration::from_secs(300), move || {
        if !runtime.engine.config().desktop.windows.oled_shift_enabled {
            return;
        }
        let offsets = [(-1, 0), (1, 0)];
        let mut index = lock(&step);
        *index = (*index + 1) % offsets.len();
        let (dx, _) = offsets[*index];
        if let Some(top) = bridge.top.upgrade() {
            if let Some((x, _)) = bridge.backend.position(top.window()) {
                bridge.backend.set_position(top.window(), x + dx, 0);
            }
        }
    });
    timer
}

fn start_update_check(bridge: UiBridge, runtime: AppRuntime) {
    // 粘贴后直接点击按钮不会触发输入框的 accepted，检查前单独同步更新地址。
    let mut config = runtime.engine.config();
    if let Some(panel) = bridge.panel.upgrade() {
        let input = panel.get_update_endpoint();
        if input.as_str() != config.update.endpoint {
            config.update.endpoint = input.to_string();
            runtime.engine.update_config(config, false);
            config = runtime.engine.config();
            panel.set_update_endpoint(config.update.endpoint.clone().into());
        }
    }
    let endpoint = config.update.endpoint;
    let request = lock(&runtime.update_checks).invalidate();
    bridge.set_update_state("正在检查更新…", "检查更新", false);
    thread::spawn(move || {
        let result = runtime.updater.check(&endpoint);
        let (message, label, release) = match result {
            Ok(Some(info)) => (
                format!("发现新版本 v{}，点击安装后自动更新", info.version),
                format!("安装 v{}", info.version),
                Some(info),
            ),
            Ok(None) => (
                format!("当前 v{}，更新源未提供更高版本", runtime.app_version),
                "检查更新".to_string(),
                None,
            ),
            Err(error) => {
                runtime
                    .engine
                    .storage()
                    .record_update_event("check", "failed", error.category());
                ("检查更新失败".to_string(), "检查更新".to_string(), None)
            }
        };
        let available = release.is_some();
        let _ = slint::invoke_from_event_loop(move || {
            if lock(&runtime.update_checks).complete(request, release) {
                bridge.set_update_state(&message, &label, available);
            }
        });
    });
}

fn start_update_install(bridge: UiBridge, runtime: AppRuntime) {
    let Some(release) = lock(&runtime.update_checks).available().cloned() else {
        bridge.set_update_message("请先检查更新");
        return;
    };
    let update = runtime.engine.config().update;
    bridge.set_update_message("正在下载并验证更新…");
    thread::spawn(move || {
        match runtime
            .updater
            .download_and_launch(&release, update.verification_key())
        {
            Ok(()) => {
                runtime
                    .engine
                    .storage()
                    .record_update_event("install", "started", "ok");
                let _ = slint::invoke_from_event_loop(move || quit(&runtime));
            }
            Err(error) => {
                runtime
                    .engine
                    .storage()
                    .record_update_event("install", "failed", error.category());
                let message = error.user_message();
                let _ = slint::invoke_from_event_loop(move || bridge.set_update_message(message));
            }
        }
    });
}

fn quit(runtime: &AppRuntime) {
    runtime.engine.stop();
    let _ = slint::quit_event_loop();
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}
