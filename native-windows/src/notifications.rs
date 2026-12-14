use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::model::{CodexUsageSnapshot, SnapshotStatus};

pub const TEST_MESSAGE: &str = "🧪 Codex 通知测试成功";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Copy, PartialEq)]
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

pub struct Recovery {
    pub period: QuotaPeriod,
}

pub fn recovery_message(recoveries: &[Recovery], snapshot: &CodexUsageSnapshot) -> String {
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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
        snapshot: &CodexUsageSnapshot,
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

    pub fn acknowledge(&mut self, period: QuotaPeriod) {
        match period {
            QuotaPeriod::FiveHour => self.five_hour_armed = false,
            QuotaPeriod::SevenDay => self.seven_day_armed = false,
        }
    }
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

fn destination(config: &NotificationConfig) -> Result<(reqwest::Url, i64), &'static str> {
    let invalid = "请填写完整的 ChatBot HTTP(S) 地址和有效的数字用户 ID";
    let url = reqwest::Url::parse(config.bot_url.trim()).map_err(|_| invalid)?;
    let has_param = |key: &str, value: &str| url.query_pairs().any(|(k, v)| k == key && v == value);
    if !["http", "https"].contains(&url.scheme())
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || !has_param("api", "SYNO.Chat.External")
        || !has_param("method", "chatbot")
        || !url
            .query_pairs()
            .any(|(k, v)| k == "token" && !v.is_empty())
    {
        return Err(invalid);
    }
    let user_id = config.user_id.trim().parse::<i64>().map_err(|_| invalid)?;
    if user_id <= 0 {
        return Err(invalid);
    }
    Ok((url, user_id))
}

pub fn send(config: &NotificationConfig, text: &str) -> Result<(), &'static str> {
    let (url, user_id) = destination(config)?;
    let network = "通知发送失败，请检查网络与 ChatBot 地址";
    let rejected = "ChatBot 未确认发送成功，请检查 Token 和用户 ID";
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| network)?;
    let payload = serde_json::json!({ "text": text, "user_ids": [user_id] }).to_string();
    // 不回传原始网络错误，避免错误信息带出含 Token 的 URL。
    let response = client
        .post(url)
        .form(&[("payload", payload)])
        .send()
        .map_err(|_| network)?;
    if !response.status().is_success() {
        return Err(rejected);
    }
    let result: serde_json::Value = response.json().map_err(|_| rejected)?;
    if result.get("success").and_then(|v| v.as_bool()) != Some(true) {
        return Err(rejected);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SnapshotSource, UsageWindow};

    fn snapshot(five: Option<f64>, seven: Option<f64>) -> CodexUsageSnapshot {
        let window = |remaining, name: &str| UsageWindow {
            name: name.into(),
            used_percent: None,
            remaining_percent: Some(remaining),
            reset_at: None,
            window_duration_seconds: None,
        };
        let mut snapshot = CodexUsageSnapshot::empty(SnapshotSource::AppServer, SnapshotStatus::Ok);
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
        assert!(recovery_message(&events, &snapshot(Some(90.0), Some(80.0)))
            .contains("📅 7d · 剩余 80.0%"));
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
    fn custom_thresholds_are_independent() {
        let config = NotificationConfig {
            five_hour_threshold: 0,
            seven_day_threshold: 10,
            ..enabled()
        };
        let mut state = NotificationState::default();
        state.observe(&snapshot(Some(1.0), Some(10.0)), &config);
        assert!(!state.five_hour_armed);
        assert!(state.seven_day_armed);
        let events = state.observe(&snapshot(Some(100.0), Some(11.0)), &config);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].period, QuotaPeriod::SevenDay);
    }

    #[test]
    fn weekly_recovery_displays_unlimited_five_hour() {
        let config = enabled();
        let mut state = NotificationState::default();
        state.observe(&snapshot(Some(2.0), Some(1.0)), &config);
        let mut current = snapshot(None, Some(90.0));
        current.primary_window_unlimited = true;
        let events = state.observe(&current, &config);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].period, QuotaPeriod::SevenDay);
        assert!(!state.five_hour_armed);
        assert_eq!(
            recovery_message(&events, &current),
            "✅ Codex 7d 额度恢复\n⏱️ 5h · 无限额\n📅 7d · 剩余 90.0%"
        );
    }

    #[test]
    fn combined_recovery_and_unknown_values() {
        let config = enabled();
        let mut state = NotificationState::default();
        state.observe(&snapshot(Some(1.0), Some(1.0)), &config);
        let current = snapshot(Some(80.0), Some(90.0));
        let events = state.observe(&current, &config);
        assert_eq!(events.len(), 2);
        assert!(recovery_message(&events, &current).contains("Codex 5h / 7d 额度恢复"));
        for value in [None, Some(f64::NAN), Some(-1.0), Some(101.0)] {
            assert!(
                recovery_message(&events, &snapshot(Some(80.0), value)).contains("📅 7d · 未知")
            );
            assert!(
                recovery_message(&events, &snapshot(value, Some(90.0))).contains("⏱️ 5h · 未知")
            );
        }
        assert_eq!(state.observe(&current, &config).len(), 2);
        for event in events {
            state.acknowledge(event.period);
        }
        assert!(state.observe(&current, &config).is_empty());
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
    fn bot_response_and_form_encoding() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            thread,
        };
        for (status, body, success) in [
            (200, r#"{"success":true}"#, true),
            (200, r#"{"success":false}"#, false),
            (500, r#"{"success":true}"#, false),
            (200, "bad-json", false),
            (302, r#"{"success":true}"#, false),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let server = thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = Vec::new();
                let mut chunk = [0; 4096];
                loop {
                    let count = socket.read(&mut chunk).unwrap();
                    assert!(count > 0);
                    request.extend_from_slice(&chunk[..count]);
                    if let Some(header_end) = request.windows(4).position(|v| v == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&request[..header_end]);
                        let length: usize = headers
                            .lines()
                            .find_map(|line| {
                                let (name, value) = line.split_once(':')?;
                                name.eq_ignore_ascii_case("content-length")
                                    .then(|| value.trim().parse().unwrap())
                            })
                            .unwrap();
                        if request.len() >= header_end + 4 + length {
                            let form: Vec<_> = reqwest::Url::parse(&format!(
                                "http://local/?{}",
                                String::from_utf8_lossy(&request[header_end + 4..])
                            ))
                            .unwrap()
                            .query_pairs()
                            .map(|(k, v)| (k.into_owned(), v.into_owned()))
                            .collect();
                            let payload: serde_json::Value =
                                serde_json::from_str(&form[0].1).unwrap();
                            assert_eq!(form[0].0, "payload");
                            assert_eq!(payload["user_ids"], serde_json::json!([5]));
                            assert_eq!(payload["text"], "✅ 5h 恢复 & + 100%");
                            break;
                        }
                    }
                }
                write!(socket, "HTTP/1.1 {status} Result\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            });
            let config = NotificationConfig {
                bot_url: format!("http://{address}/webapi/entry.cgi?api=SYNO.Chat.External&method=chatbot&version=2&token=%22a%2Bb%22"),
                user_id: "5".into(), ..enabled()
            };
            let result = send(&config, "✅ 5h 恢复 & + 100%");
            assert_eq!(result.is_ok(), success);
            if let Err(message) = result {
                assert!(!message.contains(&config.bot_url));
            }
            server.join().unwrap();
        }
    }

    #[test]
    fn validates_destination_and_default_migration() {
        let mut config: crate::config::AppConfig =
            serde_json::from_str(r#"{"codexCommand":"custom"}"#).unwrap();
        config.normalize();
        assert_eq!(config.providers.codex.command, "custom");
        assert!(!config.quota_notification.enabled);
        assert_eq!(config.quota_notification.five_hour_threshold, 3);
        assert_eq!(config.quota_notification.seven_day_threshold, 3);
        let mut config = enabled();
        config.bot_url = "file:///tmp/test".into();
        config.user_id = "5".into();
        assert!(destination(&config).is_err());
        config.bot_url =
            "http://localhost/?api=SYNO.Chat.External&method=chatbot&token=secret".into();
        for user in ["name", "0", "-1", "", "5,6"] {
            config.user_id = user.into();
            assert!(destination(&config).is_err());
        }
    }
}
