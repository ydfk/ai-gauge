use std::thread;

use crate::{model::ProviderSnapshot, notifications};

use super::{lock, Backend, UiBridge};

pub(super) fn notify_recovery(snapshot: &ProviderSnapshot, bridge: &UiBridge, backend: &Backend) {
    let provider = snapshot.provider;
    let settings = lock(&backend.config).quota_notification.clone();
    let recoveries = {
        let config = lock(&backend.config);
        if config.quota_notification != settings {
            return;
        }
        let mut state = lock(&backend.state);
        let entry = state.providers.entry(provider).or_default();
        let events = entry.quota_notification.observe(snapshot, &settings);
        if backend.storage.save_state_checked(&state).is_err() {
            let ui = bridge.clone();
            let _ = slint::invoke_from_event_loop(move || {
                ui.set_notification_message("通知状态保存失败，请检查配置目录写入权限");
            });
            return;
        }
        events
    };
    if recoveries.is_empty() || lock(&backend.config).quota_notification != settings {
        return;
    }
    let outcome = notifications::send(
        &settings,
        &notifications::recovery_message(&recoveries, snapshot),
    );
    let config = lock(&backend.config);
    if config.quota_notification != settings {
        return;
    }
    let message = match outcome {
        Ok(()) => {
            let mut state = lock(&backend.state);
            let entry = state.providers.entry(provider).or_default();
            for recovery in recoveries {
                entry.quota_notification.acknowledge(recovery.period);
            }
            if backend.storage.save_state_checked(&state).is_err() {
                "通知已发送，但状态保存失败，重启后可能重复提醒".to_string()
            } else {
                format!("{} 额度恢复通知已发送", provider.display_name())
            }
        }
        Err(error) => format!("{error}；后续刷新将重试"),
    };
    let ui = bridge.clone();
    let _ = slint::invoke_from_event_loop(move || ui.set_notification_message(&message));
}

pub(super) fn test_notification(bridge: UiBridge, backend: Backend) {
    let settings = lock(&backend.config).quota_notification.clone();
    if let Some(panel) = bridge.panel.upgrade() {
        if panel.get_notification_testing() {
            return;
        }
        panel.set_notification_testing(true);
    }
    bridge.set_notification_message("正在发送测试通知…");
    thread::spawn(move || {
        let message = match notifications::send(&settings, notifications::TEST_MESSAGE) {
            Ok(()) => "测试通知已发送",
            Err(error) => error,
        };
        let unchanged = lock(&backend.config).quota_notification == settings;
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(panel) = bridge.panel.upgrade() {
                panel.set_notification_testing(false);
            }
            if unchanged {
                bridge.set_notification_message(message);
            }
        });
    });
}
