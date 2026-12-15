pub mod synology_chat;

use serde::{Deserialize, Serialize};

use crate::model::{ProviderSnapshot, SnapshotStatus};

pub const TEST_MESSAGE: &str = "🧪 AI Gauge 通知测试成功";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotificationConfig {
    pub enabled: bool,
    pub bot_url: String,
    pub user_id: String,
    pub five_hour_threshold: u8,
    pub seven_day_threshold: u8,
}

impl Default for NotificationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bot_url: String::new(),
            user_id: String::new(),
            five_hour_threshold: 3,
            seven_day_threshold: 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaPeriod {
    FiveHour,
    SevenDay,
}

impl QuotaPeriod {
    pub fn label(self) -> &'static str {
        match self {
            Self::FiveHour => "5h",
            Self::SevenDay => "7d",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recovery {
    pub period: QuotaPeriod,
}

/// 通知发送通道抽象，便于后续扩展系统通知或其他 Webhook
pub trait NotificationChannel: Send + Sync {
    fn send(&self, config: &NotificationConfig, text: &str) -> Result<(), &'static str>;
}

pub fn send(config: &NotificationConfig, text: &str) -> Result<(), &'static str> {
    synology_chat::SynologyChatChannel.send(config, text)
}

pub fn recovery_message(recoveries: &[Recovery], snapshot: &ProviderSnapshot) -> String {
    let periods = recoveries
        .iter()
        .map(|r| r.period.label())
        .collect::<Vec<_>>()
        .join(" / ");
    let five = if snapshot.primary_window_unlimited {
        "无限额".to_string()
    } else {
        remaining_text(
            snapshot
                .primary_window
                .as_ref()
                .and_then(|w| w.remaining_percent),
        )
    };
    let seven = remaining_text(
        snapshot
            .secondary_window
            .as_ref()
            .and_then(|w| w.remaining_percent),
    );
    format!(
        "✅ {} {periods} 额度恢复\n⏱️ 5h · {five}\n📅 7d · {seven}",
        snapshot.provider.display_name()
    )
}

fn remaining_text(remaining: Option<f64>) -> String {
    match remaining.filter(|v| v.is_finite() && (0.0..=100.0).contains(v)) {
        Some(value) => format!("剩余 {value:.1}%"),
        None => "未知".to_string(),
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct NotificationState {
    pub five_hour_armed: bool,
    pub seven_day_armed: bool,
}

impl NotificationState {
    pub fn reconfigure(&mut self, previous: &NotificationConfig, current: &NotificationConfig) {
        if previous.enabled != current.enabled
            || previous.bot_url != current.bot_url
            || previous.user_id != current.user_id
        {
            *self = Self::default();
            return;
        }
        if previous.five_hour_threshold != current.five_hour_threshold {
            self.five_hour_armed = false;
        }
        if previous.seven_day_threshold != current.seven_day_threshold {
            self.seven_day_armed = false;
        }
    }

    pub fn observe(
        &mut self,
        snapshot: &ProviderSnapshot,
        config: &NotificationConfig,
    ) -> Vec<Recovery> {
        if !config.enabled {
            *self = Self::default();
            return Vec::new();
        }
        // 只使用本次成功查询的数值，未知或失败的窗口保留等待状态。
        if snapshot.status != SnapshotStatus::Ok {
            return Vec::new();
        }
        let mut recoveries = Vec::new();
        if snapshot.primary_window_unlimited {
            self.five_hour_armed = false;
        } else if let Some(event) = observe_window(
            snapshot
                .primary_window
                .as_ref()
                .and_then(|w| w.remaining_percent),
            QuotaPeriod::FiveHour,
            config.five_hour_threshold,
            &mut self.five_hour_armed,
        ) {
            recoveries.push(event);
        }
        if let Some(event) = observe_window(
            snapshot
                .secondary_window
                .as_ref()
                .and_then(|w| w.remaining_percent),
            QuotaPeriod::SevenDay,
            config.seven_day_threshold,
            &mut self.seven_day_armed,
        ) {
            recoveries.push(event);
        }
        recoveries
    }

    /// 按当前快照补全已达阈值的等待状态（用于配置变更后保留既有的恢复监控）
    pub fn arm_from_snapshot(&mut self, snapshot: &ProviderSnapshot, config: &NotificationConfig) {
        if !config.enabled || snapshot.status != SnapshotStatus::Ok {
            return;
        }
        if !snapshot.primary_window_unlimited
            && is_at_or_below_threshold(
                snapshot
                    .primary_window
                    .as_ref()
                    .and_then(|w| w.remaining_percent),
                config.five_hour_threshold,
            )
        {
            self.five_hour_armed = true;
        }
        if is_at_or_below_threshold(
            snapshot
                .secondary_window
                .as_ref()
                .and_then(|w| w.remaining_percent),
            config.seven_day_threshold,
        ) {
            self.seven_day_armed = true;
        }
    }

    pub fn acknowledge(&mut self, period: QuotaPeriod) {
        match period {
            QuotaPeriod::FiveHour => self.five_hour_armed = false,
            QuotaPeriod::SevenDay => self.seven_day_armed = false,
        }
    }
}

fn is_at_or_below_threshold(remaining: Option<f64>, threshold: u8) -> bool {
    remaining
        .filter(|v| v.is_finite() && (0.0..=100.0).contains(v))
        .is_some_and(|value| value <= f64::from(threshold.min(99)))
}

fn observe_window(
    remaining: Option<f64>,
    period: QuotaPeriod,
    threshold: u8,
    armed: &mut bool,
) -> Option<Recovery> {
    let remaining = remaining.filter(|v| v.is_finite() && (0.0..=100.0).contains(v))?;
    if remaining <= f64::from(threshold.min(99)) {
        *armed = true;
        return None;
    }
    armed.then_some(Recovery { period })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ProviderId, SnapshotSource, UsageWindow};

    fn snapshot(five: Option<f64>, seven: Option<f64>) -> ProviderSnapshot {
        let window = |remaining, name: &str| UsageWindow {
            name: name.into(),
            used_percent: None,
            remaining_percent: Some(remaining),
            reset_at: None,
            window_duration_seconds: None,
        };
        let mut snapshot = ProviderSnapshot::empty_for(
            ProviderId::Codex,
            SnapshotSource::AppServer,
            SnapshotStatus::Ok,
        );
        snapshot.primary_window = five.map(|v| window(v, "5h"));
        snapshot.secondary_window = seven.map(|v| window(v, "weekly"));
        snapshot
    }

    fn enabled() -> NotificationConfig {
        NotificationConfig {
            enabled: true,
            ..Default::default()
        }
    }

    #[test]
    fn windows_arm_and_recover_independently() {
        let config = enabled();
        let mut state = NotificationState::default();
        assert!(state
            .observe(&snapshot(Some(100.0), Some(100.0)), &config)
            .is_empty());
        assert!(state
            .observe(&snapshot(Some(3.0), Some(1.0)), &config)
            .is_empty());
        let events = state.observe(&snapshot(Some(90.0), Some(1.0)), &config);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].period, QuotaPeriod::FiveHour);
        let message = recovery_message(&events, &snapshot(Some(90.0), Some(1.0)));
        assert!(message.contains("⏱️ 5h · 剩余 90.0%"));
        assert!(message.contains("📅 7d · 剩余 1.0%"));
        state.acknowledge(QuotaPeriod::FiveHour);
        assert!(state
            .observe(&snapshot(Some(90.0), Some(1.0)), &config)
            .is_empty());
        let events = state.observe(&snapshot(Some(90.0), Some(80.0)), &config);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].period, QuotaPeriod::SevenDay);
        state.acknowledge(QuotaPeriod::SevenDay);
        assert!(state
            .observe(&snapshot(Some(90.0), Some(80.0)), &config)
            .is_empty());
    }

    #[test]
    fn failed_delivery_survives_restart_and_retries() {
        let mut config = enabled();
        let mut state = NotificationState::default();
        state.observe(&snapshot(Some(0.0), Some(100.0)), &config);
        let mut state: NotificationState =
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        for _ in 0..2 {
            assert_eq!(
                state
                    .observe(&snapshot(Some(100.0), Some(100.0)), &config)
                    .len(),
                1
            );
        }
        config.enabled = false;
        assert!(state
            .observe(&snapshot(Some(100.0), Some(100.0)), &config)
            .is_empty());
        assert!(!state.five_hour_armed);
    }

    #[test]
    fn invalid_values_failures_and_unlimited_do_not_notify() {
        let config = enabled();
        let mut state = NotificationState::default();
        state.observe(&snapshot(Some(0.0), Some(3.0)), &config);
        let mut failed = snapshot(Some(100.0), Some(100.0));
        failed.status = SnapshotStatus::RequestFailed;
        for sample in [
            snapshot(None, None),
            snapshot(Some(f64::NAN), Some(101.0)),
            snapshot(Some(3.0), Some(3.0)),
            failed,
        ] {
            assert!(state.observe(&sample, &config).is_empty());
        }
        let mut unlimited = snapshot(None, Some(90.0));
        unlimited.primary_window_unlimited = true;
        let events = state.observe(&unlimited, &config);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].period, QuotaPeriod::SevenDay);
        assert!(!state.five_hour_armed);
    }

    #[test]
    fn threshold_changes_preserve_other_window() {
        let previous = enabled();
        let mut current = previous.clone();
        let mut state = NotificationState::default();
        state.observe(&snapshot(Some(2.0), Some(2.0)), &previous);
        current.five_hour_threshold = 5;
        state.reconfigure(&previous, &current);
        assert!(!state.five_hour_armed);
        assert!(state.seven_day_armed);
        let events = state.observe(&snapshot(Some(100.0), Some(100.0)), &current);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].period, QuotaPeriod::SevenDay);
        let mut recipient_change = current.clone();
        recipient_change.user_id = "6".into();
        state.reconfigure(&current, &recipient_change);
        assert!(!state.five_hour_armed && !state.seven_day_armed);
    }

    #[test]
    fn arm_from_snapshot_rearms_only_windows_at_or_below_threshold() {
        let mut config = enabled();
        config.five_hour_threshold = 5;
        config.seven_day_threshold = 3;

        let mut state = NotificationState {
            five_hour_armed: true,
            seven_day_armed: true,
        };
        let prev = enabled();
        state.reconfigure(&prev, &config);
        assert!(!state.five_hour_armed);
        assert!(state.seven_day_armed);

        // 5h 处于 4%（<= 5%）且 7d 处于 20%（> 3%），重算后应仅补全 5h 等待态
        let snap = snapshot(Some(4.0), Some(20.0));
        let mut fresh = NotificationState::default();
        fresh.arm_from_snapshot(&snap, &config);
        assert!(fresh.five_hour_armed);
        assert!(!fresh.seven_day_armed);
    }
}
