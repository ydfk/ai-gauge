use std::{fs, path::Path, time::Duration};

use ai_gauge_os::paths::resolve_codex_auth_path;
use chrono::{DateTime, Local, TimeZone, Utc};
use reqwest::{
    blocking::Client,
    header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION},
    StatusCode,
};
use serde_json::Value;

use crate::model::{
    ProviderId, ProviderSnapshot, ResetCreditItem, SnapshotSource, SnapshotStatus, UsageCredits,
    UsageWindow,
};

const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
const CREDITS_URL: &str = "https://chatgpt.com/backend-api/wham/rate-limit-reset-credits";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthJsonError {
    NotLoggedIn,
    InvalidAuth,
    RequestFailed,
}

impl AuthJsonError {
    pub fn status(self) -> SnapshotStatus {
        match self {
            Self::NotLoggedIn => SnapshotStatus::NotLoggedIn,
            Self::InvalidAuth => SnapshotStatus::InvalidAuth,
            Self::RequestFailed => SnapshotStatus::RequestFailed,
        }
    }
}

struct AuthInfo {
    access_token: String,
    account_id: Option<String>,
    plan_type: Option<String>,
}

pub fn read_snapshot() -> Result<ProviderSnapshot, AuthJsonError> {
    let auth = read_auth_info(&resolve_codex_auth_path())?;
    fetch_snapshot(&auth)
}

pub fn read_credits() -> Result<Option<UsageCredits>, AuthJsonError> {
    let auth = read_auth_info(&resolve_codex_auth_path())?;
    let client = build_client()?;
    let headers = build_headers(&auth)?;
    request_json(&client, CREDITS_URL, &headers).map(|value| parse_reset_credits(&value))
}

fn read_auth_info(path: &Path) -> Result<AuthInfo, AuthJsonError> {
    let content = fs::read_to_string(path).map_err(|_| AuthJsonError::NotLoggedIn)?;
    parse_auth_json(&content)
}

fn parse_auth_json(content: &str) -> Result<AuthInfo, AuthJsonError> {
    let value: Value = serde_json::from_str(content).map_err(|_| AuthJsonError::NotLoggedIn)?;
    let access_token = find_string(&value, &["access_token", "accessToken"])
        .filter(|token| !token.trim().is_empty())
        .ok_or(AuthJsonError::NotLoggedIn)?;

    Ok(AuthInfo {
        access_token,
        account_id: find_string(
            &value,
            &[
                "account_id",
                "accountId",
                "chatgpt_account_id",
                "chatgptAccountId",
            ],
        ),
        plan_type: find_string(&value, &["plan_type", "planType", "plan"]),
    })
}

fn fetch_snapshot(auth: &AuthInfo) -> Result<ProviderSnapshot, AuthJsonError> {
    let client = build_client()?;
    let headers = build_headers(auth)?;
    let usage = request_json(&client, USAGE_URL, &headers);
    let credits = request_json(&client, CREDITS_URL, &headers);

    if matches!(usage, Err(AuthJsonError::InvalidAuth))
        || matches!(credits, Err(AuthJsonError::InvalidAuth))
    {
        return Err(AuthJsonError::InvalidAuth);
    }

    let parsed_credits = credits.ok().as_ref().and_then(parse_reset_credits);
    let Ok(usage) = usage else {
        let mut snapshot = ProviderSnapshot::empty_for(
            ProviderId::Codex,
            SnapshotSource::AuthJson,
            SnapshotStatus::RequestFailed,
        );
        snapshot.credits = parsed_credits;
        snapshot.plan_type = auth.plan_type.clone();
        return Ok(snapshot);
    };

    let mut snapshot = parse_wham_usage(&usage);
    snapshot.credits = parsed_credits.or(snapshot.credits);
    snapshot.plan_type = snapshot.plan_type.or_else(|| auth.plan_type.clone());
    Ok(snapshot)
}

fn build_client() -> Result<Client, AuthJsonError> {
    Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| AuthJsonError::RequestFailed)
}

fn build_headers(auth: &AuthInfo) -> Result<HeaderMap, AuthJsonError> {
    let mut headers = HeaderMap::new();
    let value = HeaderValue::from_str(&format!("Bearer {}", auth.access_token))
        .map_err(|_| AuthJsonError::InvalidAuth)?;
    headers.insert(AUTHORIZATION, value);
    headers.insert(
        HeaderName::from_static("openai-beta"),
        HeaderValue::from_static("codex-1"),
    );
    headers.insert(
        HeaderName::from_static("originator"),
        HeaderValue::from_static("Codex Desktop"),
    );
    if let Some(account_id) = auth.account_id.as_deref() {
        if let Ok(value) = HeaderValue::from_str(account_id) {
            headers.insert("ChatGPT-Account-ID", value);
        }
    }
    Ok(headers)
}

fn request_json(client: &Client, url: &str, headers: &HeaderMap) -> Result<Value, AuthJsonError> {
    let response = client
        .get(url)
        .headers(headers.clone())
        .send()
        .map_err(|_| AuthJsonError::RequestFailed)?;
    if matches!(
        response.status(),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
    ) {
        return Err(AuthJsonError::InvalidAuth);
    }
    if !response.status().is_success() {
        return Err(AuthJsonError::RequestFailed);
    }
    response
        .json::<Value>()
        .map_err(|_| AuthJsonError::RequestFailed)
}

/// 解析 ChatGPT Wham 接口响应，仅读取主额度池并拒绝混入代码审查或附加模型额度
pub fn parse_wham_usage(value: &Value) -> ProviderSnapshot {
    let root = value.get("result").unwrap_or(value);
    let mut snapshot = ProviderSnapshot::empty_for(
        ProviderId::Codex,
        SnapshotSource::AuthJson,
        SnapshotStatus::Ok,
    );

    let limit_root = root
        .get("rate_limit")
        .or_else(|| root.get("rateLimit"))
        .or_else(|| root.get("limits"))
        .unwrap_or(root);

    let mut windows = Vec::new();
    collect_wham_windows(limit_root, &mut windows);
    for window in windows {
        match window.name.as_str() {
            "5h" if snapshot.primary_window.is_none() => snapshot.primary_window = Some(window),
            "weekly" if snapshot.secondary_window.is_none() => {
                snapshot.secondary_window = Some(window)
            }
            _ => {}
        }
    }

    let limit_reached = is_limit_exhausted(limit_root);
    if limit_reached {
        fill_exhausted_window(&mut snapshot.primary_window);
        fill_exhausted_window(&mut snapshot.secondary_window);
    }

    if snapshot.primary_window.is_none() && snapshot.secondary_window.is_none() {
        snapshot.status = SnapshotStatus::RequestFailed;
    }
    snapshot.plan_type = find_string(root, &["plan_type", "planType", "plan"]);
    snapshot.rate_limit_reached_type = find_string(root, &["rateLimitReachedType"]);
    if snapshot
        .rate_limit_reached_type
        .as_deref()
        .is_some_and(|kind| !kind.trim().is_empty())
    {
        fill_exhausted_window(&mut snapshot.primary_window);
        fill_exhausted_window(&mut snapshot.secondary_window);
    }
    snapshot.credits = parse_reset_credits(root);
    snapshot
}

fn is_limit_exhausted(value: &Value) -> bool {
    value
        .get("limit_reached")
        .or_else(|| value.get("limitReached"))
        .and_then(Value::as_bool)
        == Some(true)
        || value.get("allowed").and_then(Value::as_bool) == Some(false)
}

fn fill_exhausted_window(window: &mut Option<UsageWindow>) {
    if let Some(window) = window.as_mut() {
        if window.remaining_percent.is_none() {
            window.remaining_percent = Some(0.0);
            window.used_percent = Some(100.0);
        }
    }
}

pub fn parse_reset_credits(value: &Value) -> Option<UsageCredits> {
    let root = value.get("result").unwrap_or(value);
    let count_root = root.get("rateLimitResetCredits").unwrap_or(root);
    let mut items = collect_credit_items(root);
    if !std::ptr::eq(root, count_root) {
        items.extend(collect_credit_items(count_root));
    }
    let credits = UsageCredits {
        available_count: first_i64(
            count_root,
            &[
                "available_count",
                "availableCount",
                "available",
                "availableCredits",
                "resetCredits",
                "reset_credits",
                "remaining",
                "remainingCount",
            ],
        ),
        reset_at: first_timestamp(
            count_root,
            &["resetAt", "reset_at", "resetsAt", "resets_at"],
        ),
        items,
    };
    (credits.available_count.is_some() || credits.reset_at.is_some() || !credits.items.is_empty())
        .then_some(credits)
}

fn collect_credit_items(value: &Value) -> Vec<ResetCreditItem> {
    find_credit_array(value)
        .map(|items| items.iter().filter_map(parse_credit_item).collect())
        .unwrap_or_default()
}

fn find_credit_array(value: &Value) -> Option<&Vec<Value>> {
    if let Some(items) = value.as_array() {
        return Some(items);
    }
    let object = value.as_object()?;
    for key in ["credits", "items", "data", "resetCredits", "reset_credits"] {
        if let Some(items) = object.get(key).and_then(Value::as_array) {
            return Some(items);
        }
    }
    None
}

fn parse_credit_item(value: &Value) -> Option<ResetCreditItem> {
    let item = ResetCreditItem {
        status: first_string(value, &["status", "state"]),
        title: first_string(value, &["title", "displayTitle", "display_title", "name"]),
        granted_at: first_local_time(value, &["granted_at", "grantedAt", "created_at"]),
        expires_at: first_local_time(value, &["expires_at", "expiresAt", "expiration_at"]),
    };
    (item.status.is_some()
        || item.title.is_some()
        || item.granted_at.is_some()
        || item.expires_at.is_some())
    .then_some(item)
}

fn collect_wham_windows(value: &Value, output: &mut Vec<UsageWindow>) {
    if let Some(window) = parse_wham_window(value) {
        output.push(window);
        return;
    }
    if let Some(object) = value.as_object() {
        for (key, child) in object {
            // 显式排除代码审查和附加模型额度池
            if matches!(
                key.as_str(),
                "code_review_rate_limit"
                    | "codeReviewRateLimit"
                    | "additional_rate_limits"
                    | "additionalRateLimits"
            ) {
                continue;
            }
            collect_wham_windows(child, output);
        }
    } else if let Some(array) = value.as_array() {
        for child in array {
            collect_wham_windows(child, output);
        }
    }
}

fn parse_wham_window(value: &Value) -> Option<UsageWindow> {
    let duration = first_i64(
        value,
        &[
            "limit_window_seconds",
            "limitWindowSeconds",
            "windowDurationSeconds",
        ],
    );
    let name = match duration {
        Some(18_000) => "5h",
        Some(604_800) => "weekly",
        _ => return None,
    };
    // Wham 接口返回的 used_percent / remaining_percent 已是 0..100 百分数，不可把 <=1 的小数放大 100 倍。
    let raw_used =
        first_f64(value, &["usedPercent", "used_percent", "usagePercent"]).map(clamp_percent);
    let raw_remaining =
        first_f64(value, &["remainingPercent", "remaining_percent"]).map(clamp_percent);
    let mut used = raw_used.or_else(|| raw_remaining.map(|remaining| 100.0 - remaining));
    let mut remaining = raw_remaining.or_else(|| used.map(|value| 100.0 - value));
    if remaining.is_none() && is_limit_exhausted(value) {
        used = Some(100.0);
        remaining = Some(0.0);
    }

    Some(UsageWindow {
        name: name.to_string(),
        used_percent: used,
        remaining_percent: remaining,
        reset_at: first_timestamp(value, &["resetAt", "reset_at", "resetsAt", "expiresAt"]),
        window_duration_seconds: duration,
    })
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

fn first_value<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|key| value.get(*key))
}

fn first_string(value: &Value, keys: &[&str]) -> Option<String> {
    first_value(value, keys)?.as_str().map(ToString::to_string)
}

fn first_i64(value: &Value, keys: &[&str]) -> Option<i64> {
    let value = first_value(value, keys)?;
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|number| number as i64))
        .or_else(|| value.as_str()?.parse().ok())
}

fn first_f64(value: &Value, keys: &[&str]) -> Option<f64> {
    let value = first_value(value, keys)?;
    value
        .as_f64()
        .or_else(|| value.as_i64().map(|number| number as f64))
        .or_else(|| value.as_str()?.parse().ok())
}

fn first_timestamp(value: &Value, keys: &[&str]) -> Option<i64> {
    let timestamp = first_i64(value, keys)?;
    Some(normalize_epoch_seconds(timestamp))
}

fn normalize_epoch_seconds(timestamp: i64) -> i64 {
    if timestamp > 10_000_000_000 {
        timestamp / 1000
    } else {
        timestamp
    }
}

fn first_local_time(value: &Value, keys: &[&str]) -> Option<String> {
    let value = first_value(value, keys)?;
    let time = if let Some(timestamp) = value
        .as_i64()
        .or_else(|| value.as_f64().map(|num| num as i64))
    {
        Utc.timestamp_opt(normalize_epoch_seconds(timestamp), 0)
            .single()?
    } else {
        let text = value.as_str()?.trim();
        if let Ok(number) = text.parse::<i64>() {
            Utc.timestamp_opt(normalize_epoch_seconds(number), 0)
                .single()?
        } else {
            DateTime::parse_from_rfc3339(text).ok()?.with_timezone(&Utc)
        }
    };
    Some(
        time.with_timezone(&Local)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string(),
    )
}

fn clamp_percent(value: f64) -> f64 {
    value.clamp(0.0, 100.0)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn selects_wham_main_pool_and_ignores_code_review_or_additional() {
        let value = json!({
            "rate_limit": {
                "primary_window": {"used_percent": 45, "limit_window_seconds": 18000, "reset_at": 1790959614},
                "secondary_window": {"used_percent": 31, "limit_window_seconds": 604800, "reset_at": 1791463406}
            },
            "code_review_rate_limit": {"secondary_window": {"used_percent": 0, "limit_window_seconds": 604800, "reset_at": 1900000000}},
            "additional_rate_limits": [{"primary_window": {"used_percent": 0, "limit_window_seconds": 18000}}]
        });
        let snapshot = parse_wham_usage(&value);
        assert_eq!(snapshot.status, SnapshotStatus::Ok);
        assert_eq!(
            snapshot.primary_window.unwrap().remaining_percent,
            Some(55.0)
        );
        let secondary = snapshot.secondary_window.unwrap();
        assert_eq!(secondary.remaining_percent, Some(69.0));
        assert_eq!(secondary.reset_at, Some(1791463406));
        assert!(snapshot.credits.is_none());
    }

    #[test]
    fn preserves_small_percent_units_without_multiplying_by_100() {
        for used in [0.0, 0.75, 1.0] {
            let value = json!({
                "rate_limit": {
                    "primary_window": {"used_percent": used, "limit_window_seconds": 18000}
                }
            });
            let snapshot = parse_wham_usage(&value);
            let window = snapshot.primary_window.unwrap();
            assert_eq!(window.used_percent, Some(used));
            assert_eq!(window.remaining_percent, Some(100.0 - used));
        }
    }

    #[test]
    fn rejects_empty_or_null_main_rate_limit() {
        assert_eq!(
            parse_wham_usage(&json!({})).status,
            SnapshotStatus::RequestFailed
        );
        let value = json!({
            "rate_limit": null,
            "code_review_rate_limit": {"secondary_window": {"used_percent": 0, "limit_window_seconds": 604800}}
        });
        assert_eq!(
            parse_wham_usage(&value).status,
            SnapshotStatus::RequestFailed
        );
    }

    #[test]
    fn parses_fractional_utc_dates_and_millisecond_timestamps() {
        let value = json!({
            "available_count": 3,
            "credits": [
                {"status": "available", "title": "Full reset", "expires_at": "2026-10-04T22:03:26.066339Z"},
                {"status": "available", "expires_at": "2026-10-04T22:03:26Z"},
                {"status": "available", "expires_at": 1791151406066_i64}
            ]
        });
        let credits = parse_reset_credits(&value).expect("credits");
        assert_eq!(credits.available_reset_count(), Some(3));
        assert_eq!(credits.items.len(), 3);
        assert!(credits.items.iter().all(|item| item.expires_at.is_some()));
        assert_eq!(credits.items[0].expires_at, credits.items[1].expires_at);
    }

    #[test]
    fn parses_windows_and_reset_credits() {
        let value = json!({
            "rate_limits": {
                "primary": {"limit_window_seconds": 18000, "used_percent": 25},
                "secondary": {"limit_window_seconds": 604800, "used_percent": 70}
            },
            "available_count": 2
        });
        let snapshot = parse_wham_usage(&value);
        assert_eq!(
            snapshot.primary_window.unwrap().remaining_percent,
            Some(75.0)
        );
        assert_eq!(
            snapshot.secondary_window.unwrap().remaining_percent,
            Some(30.0)
        );
        assert_eq!(snapshot.credits.unwrap().available_count, Some(2));
    }

    #[test]
    fn errors_never_include_credentials() {
        for error in [
            AuthJsonError::NotLoggedIn,
            AuthJsonError::InvalidAuth,
            AuthJsonError::RequestFailed,
        ] {
            let text = format!("{error:?}");
            assert!(!text.contains("access_token"));
            assert!(!text.contains("Authorization"));
        }
    }

    #[test]
    fn fills_zero_remaining_when_wham_limit_exhausted() {
        let value = json!({
            "rate_limit": {
                "allowed": false,
                "limit_reached": true,
                "primary_window": {"limit_window_seconds": 18000, "reset_at": 1790959614},
                "secondary_window": {"limit_window_seconds": 604800, "used_percent": 50}
            }
        });
        let snapshot = parse_wham_usage(&value);
        assert_eq!(snapshot.status, SnapshotStatus::Ok);
        assert_eq!(
            snapshot.primary_window.unwrap().remaining_percent,
            Some(0.0)
        );
        assert_eq!(
            snapshot.secondary_window.unwrap().remaining_percent,
            Some(50.0)
        );
    }
}
