use serde_json::Value;

use crate::model::{ProviderId, ProviderSnapshot, SnapshotSource, SnapshotStatus, UsageWindow};

use super::auth_json;

#[derive(Debug, Clone)]
pub struct ParsedRateLimits {
    pub five_hour: Option<UsageWindow>,
    pub weekly: Option<UsageWindow>,
    pub plan_type: Option<String>,
    pub rate_limit_reached_type: Option<String>,
}

pub fn parse_account_plan(value: &Value) -> Option<String> {
    let root = value.get("result").unwrap_or(value);
    find_string(root, &["planType", "plan_type", "plan"])
}

pub fn parse_app_server_snapshot(account: Option<&Value>, rate_limits: &Value) -> ProviderSnapshot {
    let root = rate_limits.get("result").unwrap_or(rate_limits);
    let parsed = parse_rate_limits(rate_limits);
    let mut snapshot = ProviderSnapshot::empty_for(
        ProviderId::Codex,
        SnapshotSource::AppServer,
        SnapshotStatus::Ok,
    );
    snapshot.primary_window = parsed.five_hour;
    snapshot.secondary_window = parsed.weekly;
    snapshot.plan_type = parsed
        .plan_type
        .or_else(|| account.and_then(parse_account_plan));
    snapshot.rate_limit_reached_type = parsed.rate_limit_reached_type;
    snapshot.credits = root
        .get("rateLimitResetCredits")
        .and_then(auth_json::parse_reset_credits);
    if snapshot
        .rate_limit_reached_type
        .as_deref()
        .is_some_and(|kind| !kind.trim().is_empty())
    {
        fill_exhausted_window(&mut snapshot.primary_window);
        fill_exhausted_window(&mut snapshot.secondary_window);
    }
    if snapshot.primary_window.is_none() && snapshot.secondary_window.is_none() {
        snapshot.status = SnapshotStatus::RequestFailed;
    }
    snapshot
}

fn fill_exhausted_window(window: &mut Option<UsageWindow>) {
    if let Some(window) = window.as_mut() {
        if window.remaining_percent.is_none() {
            window.remaining_percent = Some(0.0);
            window.used_percent = Some(100.0);
        }
    }
}

pub fn parse_rate_limits(value: &Value) -> ParsedRateLimits {
    let root = value.get("result").unwrap_or(value);
    let limit_root = select_limit_root(root);
    let mut windows = Vec::new();
    collect_windows_from_value(limit_root, &mut windows);
    let five_hour = take_named(&mut windows, "5h");
    let weekly = take_named(&mut windows, "weekly");

    ParsedRateLimits {
        five_hour,
        weekly,
        plan_type: find_string(limit_root, &["planType", "plan_type"])
            .or_else(|| find_string(root, &["planType", "plan_type"])),
        rate_limit_reached_type: find_string(root, &["rateLimitReachedType"]),
    }
}

/// 优先选择 `rateLimitsByLimitId["codex"]` 额度池，避免被其他模型池覆盖主额度
fn select_limit_root(root: &Value) -> &Value {
    if let Some(codex) = root
        .get("rateLimitsByLimitId")
        .and_then(|by_id| by_id.get("codex"))
        .filter(|value| value.is_object())
    {
        return codex;
    }
    if let Some(legacy) = root.get("rateLimits").filter(|value| !value.is_null()) {
        return legacy;
    }
    root
}

fn collect_windows_from_value(value: &Value, output: &mut Vec<UsageWindow>) {
    if let Some(window) = parse_usage_window(value) {
        output.push(window);
        return;
    }
    if let Some(nested) = value.get("rateLimits") {
        collect_windows_from_value(nested, output);
        return;
    }
    if let Some(object) = value.as_object() {
        // 如果直接在 rateLimitsByLimitId 回退遍历，仅接受条目自身直接是窗口对象的旧格式，跳过嵌套其他模型池
        if let Some(by_id) = object.get("rateLimitsByLimitId").and_then(Value::as_object) {
            for child in by_id.values() {
                if let Some(window) = parse_usage_window(child) {
                    output.push(window);
                }
            }
            return;
        }
        for child in object.values() {
            collect_windows_from_value(child, output);
        }
    } else if let Some(array) = value.as_array() {
        for child in array {
            collect_windows_from_value(child, output);
        }
    }
}

fn parse_usage_window(value: &Value) -> Option<UsageWindow> {
    let duration_mins = value.get("windowDurationMins").and_then(value_to_i64);
    let name = match duration_mins {
        Some(240..=360) => "5h",
        Some(9000..=11000) => "weekly",
        _ => return None,
    };
    let raw_used = value
        .get("usedPercent")
        .or_else(|| value.get("used_percent"))
        .and_then(value_to_f64)
        .map(|value| value.clamp(0.0, 100.0));
    let raw_remaining = value
        .get("remainingPercent")
        .or_else(|| value.get("remaining_percent"))
        .and_then(value_to_f64)
        .map(|value| value.clamp(0.0, 100.0));

    let exhausted = value
        .get("limitReached")
        .or_else(|| value.get("limit_reached"))
        .and_then(Value::as_bool)
        == Some(true)
        || value.get("allowed").and_then(Value::as_bool) == Some(false);

    let mut used_percent =
        raw_used.or_else(|| raw_remaining.map(|r| (100.0 - r).clamp(0.0, 100.0)));
    let mut remaining_percent =
        raw_remaining.or_else(|| used_percent.map(|u| (100.0 - u).clamp(0.0, 100.0)));

    if remaining_percent.is_none() && exhausted {
        used_percent = Some(100.0);
        remaining_percent = Some(0.0);
    }

    Some(UsageWindow {
        name: name.to_string(),
        used_percent,
        remaining_percent,
        reset_at: value.get("resetsAt").and_then(value_to_i64),
        window_duration_seconds: duration_mins.map(|minutes| minutes * 60),
    })
}

fn take_named(windows: &mut Vec<UsageWindow>, name: &str) -> Option<UsageWindow> {
    let index = windows.iter().position(|window| window.name == name)?;
    Some(windows.remove(index))
}

fn find_string(value: &Value, keys: &[&str]) -> Option<String> {
    if let Some(object) = value.as_object() {
        for key in keys {
            if let Some(text) = object.get(*key).and_then(Value::as_str) {
                return Some(text.to_string());
            }
        }
        for child in object.values() {
            if let Some(text) = find_string(child, keys) {
                return Some(text);
            }
        }
    } else if let Some(array) = value.as_array() {
        for child in array {
            if let Some(text) = find_string(child, keys) {
                return Some(text);
            }
        }
    }
    None
}

fn value_to_i64(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|value| value as i64))
}

fn value_to_f64(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_i64().map(|value| value as f64))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn selects_codex_pool_over_other_models() {
        let value = json!({
            "rateLimitsByLimitId": {
                "other-model": {"primary": {"usedPercent": 0, "windowDurationMins": 300, "resetsAt": 1900000000}},
                "codex": {
                    "primary": {"usedPercent": 43, "windowDurationMins": 300, "resetsAt": 1790959614},
                    "secondary": {"usedPercent": 31, "windowDurationMins": 10080, "resetsAt": 1791463406}
                }
            }
        });
        let snapshot = parse_app_server_snapshot(None, &value);
        assert_eq!(
            snapshot.primary_window.as_ref().unwrap().remaining_percent,
            Some(57.0)
        );
        assert_eq!(
            snapshot.primary_window.as_ref().unwrap().reset_at,
            Some(1790959614)
        );
        assert_eq!(
            snapshot
                .secondary_window
                .as_ref()
                .unwrap()
                .remaining_percent,
            Some(69.0)
        );
        assert_eq!(
            snapshot.secondary_window.as_ref().unwrap().reset_at,
            Some(1791463406)
        );
    }

    #[test]
    fn unknown_model_pool_does_not_override_legacy_rate_limits() {
        let value = json!({
            "rateLimitsByLimitId": {
                "other-model": {"primary": {"usedPercent": 0, "windowDurationMins": 300}}
            },
            "rateLimits": {"primary": {"usedPercent": 43, "windowDurationMins": 300}}
        });
        let snapshot = parse_app_server_snapshot(None, &value);
        assert_eq!(
            snapshot.primary_window.unwrap().remaining_percent,
            Some(57.0)
        );
    }

    #[test]
    fn parses_embedded_reset_credits() {
        let value = json!({
            "rateLimits": {"primary": {"usedPercent": 43, "windowDurationMins": 300}},
            "rateLimitResetCredits": {"availableCount": 3, "credits": [{"status": "available"}]}
        });
        let snapshot = parse_app_server_snapshot(None, &value);
        let credits = snapshot.credits.expect("embedded credits");
        assert_eq!(credits.available_reset_count(), Some(3));
        assert_eq!(credits.items.len(), 1);
    }

    #[test]
    fn fills_zero_remaining_when_limit_reached_and_percent_missing() {
        let value = json!({
            "rateLimitReachedType": "primary",
            "rateLimits": {
                "primary": {"windowDurationMins": 300, "resetsAt": 1790959614},
                "secondary": {"windowDurationMins": 10080, "limitReached": true}
            }
        });
        let snapshot = parse_app_server_snapshot(None, &value);
        assert_eq!(
            snapshot.primary_window.as_ref().unwrap().remaining_percent,
            Some(0.0)
        );
        assert_eq!(
            snapshot.primary_window.as_ref().unwrap().used_percent,
            Some(100.0)
        );
        assert_eq!(
            snapshot
                .secondary_window
                .as_ref()
                .unwrap()
                .remaining_percent,
            Some(0.0)
        );
    }
}
