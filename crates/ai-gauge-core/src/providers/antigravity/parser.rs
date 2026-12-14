use chrono::{DateTime, Local, TimeZone, Utc};
use serde_json::Value;

use crate::model::{
    format_plan_name, ExtraDetailItem, ProviderId, ProviderSnapshot, SnapshotSource,
    SnapshotStatus, UsageWindow,
};

#[derive(Debug, Clone)]
struct ParsedBucket {
    window: Option<String>,
    bucket_id: Option<String>,
    display_name: Option<String>,
    remaining_percent: Option<f64>,
    reset_at: Option<i64>,
}

pub fn parse_quota_summary(value: &Value, source: SnapshotSource) -> ProviderSnapshot {
    let root = unwrap_data_root(value);
    let mut snapshot =
        ProviderSnapshot::empty_for(ProviderId::Antigravity, source, SnapshotStatus::Ok);
    snapshot.plan_type = find_string(
        root,
        &["tier", "planType", "plan_type", "subscriptionTier", "plan"],
    )
    .map(|raw| format_plan_name(&raw))
    .filter(|value| !value.is_empty());

    let Some(groups) = find_groups(root) else {
        snapshot.status = SnapshotStatus::RequestFailed;
        return snapshot;
    };
    if groups.is_empty() {
        snapshot.status = SnapshotStatus::RequestFailed;
        return snapshot;
    }

    let primary_index = select_gemini_group_index(groups).unwrap_or(0);
    if let Some(primary_group) = groups.get(primary_index) {
        let buckets = parse_group_buckets(primary_group);
        for bucket in buckets {
            match classify_window(&bucket) {
                Some("5h") => {
                    snapshot.primary_window = merge_window(
                        snapshot.primary_window.take(),
                        build_window("5h", 18_000, &bucket),
                    );
                }
                Some("weekly") => {
                    snapshot.secondary_window = merge_window(
                        snapshot.secondary_window.take(),
                        build_window("weekly", 604_800, &bucket),
                    );
                }
                _ => {}
            }
        }
    }

    let mut extra_items = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        if index == primary_index {
            continue;
        }
        let group_name = short_group_name(
            group
                .get("displayName")
                .or_else(|| group.get("display_name"))
                .or_else(|| group.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("其他模型"),
        );
        for bucket in parse_group_buckets(group) {
            let Some(remaining) = bucket.remaining_percent else {
                continue;
            };
            let window_label = match classify_window(&bucket) {
                Some("5h") => "5 小时".to_string(),
                Some("weekly") => "7 天".to_string(),
                _ => bucket
                    .display_name
                    .clone()
                    .unwrap_or_else(|| "配额".to_string()),
            };
            let subtitle = match bucket.reset_at.filter(|ts| *ts > 0) {
                Some(ts) => format!("重置 {}", format_local_reset(ts)),
                None => "暂未消耗".to_string(),
            };
            extra_items.push(ExtraDetailItem {
                title: format!("{group_name} · {window_label}"),
                subtitle,
                status: format!("剩 {:.0}%", remaining.clamp(0.0, 100.0)),
                available: remaining > 15.0,
            });
        }
    }

    if !extra_items.is_empty() {
        snapshot.extra_section_title = Some("其他模型组额度".to_string());
        snapshot.extra_items = extra_items;
    }

    if snapshot.primary_window.is_none() && snapshot.secondary_window.is_none() {
        snapshot.status = SnapshotStatus::RequestFailed;
    }
    snapshot
}

fn unwrap_data_root(value: &Value) -> &Value {
    if let Some(data) = value.get("command").and_then(|command| command.get("data")) {
        return data;
    }
    if let Some(result) = value.get("result") {
        return result;
    }
    if let Some(data) = value.get("data") {
        return data;
    }
    value
}

fn find_groups(value: &Value) -> Option<&Vec<Value>> {
    value.get("groups").and_then(Value::as_array).or_else(|| {
        value
            .get("quotaSummary")
            .and_then(|summary| summary.get("groups"))
            .and_then(Value::as_array)
    })
}

fn select_gemini_group_index(groups: &[Value]) -> Option<usize> {
    groups.iter().position(|group| {
        let name_matches = group
            .get("displayName")
            .or_else(|| group.get("display_name"))
            .or_else(|| group.get("name"))
            .and_then(Value::as_str)
            .is_some_and(|name| name.to_ascii_lowercase().contains("gemini"));
        let bucket_matches =
            group
                .get("buckets")
                .and_then(Value::as_array)
                .is_some_and(|buckets| {
                    buckets.iter().any(|bucket| {
                        bucket
                            .get("bucketId")
                            .or_else(|| bucket.get("bucket_id"))
                            .or_else(|| bucket.get("id"))
                            .and_then(Value::as_str)
                            .is_some_and(|id| id.to_ascii_lowercase().contains("gemini"))
                    })
                });
        name_matches || bucket_matches
    })
}

fn parse_group_buckets(group: &Value) -> Vec<ParsedBucket> {
    let Some(items) = group.get("buckets").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| {
            let window = first_string(item, &["window", "windowType", "window_type"]);
            let bucket_id = first_string(item, &["bucketId", "bucket_id", "id"]);
            let reset_at =
                first_timestamp(item, &["resetTime", "reset_time", "resetAt", "resetsAt"]);
            let remaining =
                parse_bucket_remaining(item, window.as_deref(), bucket_id.as_deref(), reset_at);
            ParsedBucket {
                window,
                bucket_id,
                display_name: first_string(item, &["displayName", "display_name", "name"]),
                remaining_percent: remaining,
                reset_at,
            }
        })
        .collect()
}

/// 解析单个额度桶剩余百分比，兼容 Proto3 零值省略与已耗尽标记
fn parse_bucket_remaining(
    item: &Value,
    window: Option<&str>,
    bucket_id: Option<&str>,
    reset_at: Option<i64>,
) -> Option<f64> {
    if let Some(remaining) = first_f64(item, &["remainingFraction", "remaining_fraction"])
        .map(normalize_fraction)
        .or_else(|| {
            first_f64(item, &["remainingPercent", "remaining_percent"])
                .map(|value| value.clamp(0.0, 100.0))
        })
    {
        return Some(remaining);
    }

    if let Some(used) = first_f64(item, &["usedFraction", "used_fraction"])
        .map(normalize_fraction)
        .or_else(|| {
            first_f64(item, &["usedPercent", "used_percent"]).map(|value| value.clamp(0.0, 100.0))
        })
    {
        return Some((100.0 - used).clamp(0.0, 100.0));
    }

    let explicitly_null = [
        "remainingFraction",
        "remaining_fraction",
        "remainingPercent",
        "remaining_percent",
    ]
    .iter()
    .any(|key| item.get(*key).is_some_and(Value::is_null));

    let exhausted = first_bool(
        item,
        &[
            "exhausted",
            "isExhausted",
            "is_exhausted",
            "limitReached",
            "limit_reached",
        ],
    ) == Some(true);

    let has_reset = reset_at.is_some_and(|ts| ts > 0);
    let has_identity = window.is_some_and(|text| !text.trim().is_empty())
        || bucket_id.is_some_and(|text| !text.trim().is_empty());

    if has_reset || exhausted || (!explicitly_null && has_identity) {
        Some(0.0)
    } else {
        None
    }
}

fn first_bool(value: &Value, keys: &[&str]) -> Option<bool> {
    keys.iter().find_map(|key| value.get(*key)?.as_bool())
}

fn classify_window(bucket: &ParsedBucket) -> Option<&'static str> {
    for raw in [
        bucket.window.as_deref(),
        bucket.bucket_id.as_deref(),
        bucket.display_name.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        let lower = raw.to_ascii_lowercase();
        if lower == "5h"
            || lower.contains("5h")
            || lower.contains("five_hour")
            || lower.contains("five hour")
            || lower.contains("five-hour")
        {
            return Some("5h");
        }
        if lower == "weekly"
            || lower == "7d"
            || lower.contains("weekly")
            || lower.contains("7d")
            || lower.contains("week")
        {
            return Some("weekly");
        }
    }
    None
}

fn build_window(name: &str, duration_seconds: i64, bucket: &ParsedBucket) -> UsageWindow {
    let remaining = bucket
        .remaining_percent
        .map(|value| value.clamp(0.0, 100.0));
    let used = remaining.map(|value| (100.0 - value).clamp(0.0, 100.0));
    UsageWindow {
        name: name.to_string(),
        used_percent: used,
        remaining_percent: remaining,
        reset_at: bucket.reset_at.filter(|timestamp| *timestamp > 0),
        window_duration_seconds: Some(duration_seconds),
    }
}

fn merge_window(current: Option<UsageWindow>, candidate: UsageWindow) -> Option<UsageWindow> {
    let Some(existing) = current else {
        return Some(candidate);
    };
    let pick_candidate = match (existing.remaining_percent, candidate.remaining_percent) {
        (Some(a), Some(b)) => b < a,
        (None, Some(_)) => true,
        _ => false,
    };
    Some(if pick_candidate { candidate } else { existing })
}

fn short_group_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.eq_ignore_ascii_case("Claude and GPT models") {
        return "Claude & GPT".to_string();
    }
    trimmed.to_string()
}

fn format_local_reset(timestamp: i64) -> String {
    Local
        .timestamp_opt(timestamp, 0)
        .single()
        .map(|time| time.format("%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "未知".to_string())
}

fn normalize_fraction(value: f64) -> f64 {
    if (0.0..=1.0).contains(&value) {
        (value * 100.0).clamp(0.0, 100.0)
    } else {
        value.clamp(0.0, 100.0)
    }
}

fn find_string(value: &Value, keys: &[&str]) -> Option<String> {
    if let Some(object) = value.as_object() {
        for key in keys {
            if let Some(text) = object
                .get(*key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
            {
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

fn first_string(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .map(ToString::to_string)
}

fn first_f64(value: &Value, keys: &[&str]) -> Option<f64> {
    let found = keys.iter().find_map(|key| value.get(*key))?;
    found
        .as_f64()
        .or_else(|| found.as_i64().map(|number| number as f64))
        .or_else(|| found.as_str()?.parse().ok())
}

fn first_timestamp(value: &Value, keys: &[&str]) -> Option<i64> {
    let found = keys.iter().find_map(|key| value.get(*key))?;
    if let Some(number) = found
        .as_i64()
        .or_else(|| found.as_f64().map(|value| value as i64))
    {
        return Some(if number > 10_000_000_000 {
            number / 1000
        } else {
            number
        });
    }
    let text = found.as_str()?.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(number) = text.parse::<i64>() {
        return Some(if number > 10_000_000_000 {
            number / 1000
        } else {
            number
        });
    }
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|dt| dt.with_timezone(&Utc).timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_shared_gemini_agy_fixture() {
        let raw = include_str!("../../../../../tests/fixtures/gemini-agy-usage.json");
        let value: Value = serde_json::from_str(raw).expect("valid fixture json");

        let mut snapshot = parse_quota_summary(&value, SnapshotSource::AgyCli);
        snapshot.normalize();

        assert_eq!(snapshot.provider, ProviderId::Antigravity);
        assert_eq!(snapshot.status, SnapshotStatus::Ok);
        assert_eq!(snapshot.plan_type.as_deref(), Some("Pro"));
        assert!(!snapshot.primary_window_unlimited);

        let five = snapshot.primary_window.expect("5h window");
        assert_eq!(five.remaining_percent, Some(78.0));
        assert_eq!(five.used_percent, Some(22.0));
        assert!(five.reset_at.is_some());

        let weekly = snapshot.secondary_window.expect("weekly window");
        assert_eq!(weekly.remaining_percent, Some(92.0));
        assert_eq!(weekly.used_percent, Some(8.0));
        assert!(weekly.reset_at.is_some());

        assert_eq!(
            snapshot.extra_section_title.as_deref(),
            Some("其他模型组额度")
        );
        assert_eq!(snapshot.extra_items.len(), 2);
        assert_eq!(snapshot.extra_items[0].title, "Claude & GPT · 5 小时");
        assert_eq!(snapshot.extra_items[0].subtitle, "暂未消耗");
        assert_eq!(snapshot.extra_items[0].status, "剩 100%");
        assert_eq!(snapshot.extra_items[1].status, "剩 85%");
    }

    #[test]
    fn picks_lowest_remaining_when_duplicate_windows_exist() {
        let value = serde_json::json!({
            "groups": [
                {
                    "displayName": "Gemini Models",
                    "buckets": [
                        { "window": "5h", "remaining_fraction": 0.90 },
                        { "window": "5h", "remaining_fraction": 0.35 },
                        { "window": "weekly", "remaining_fraction": 0.80 }
                    ]
                }
            ]
        });

        let snapshot = parse_quota_summary(&value, SnapshotSource::AgyCli);
        assert_eq!(
            snapshot.primary_window.unwrap().remaining_percent,
            Some(35.0)
        );
        assert_eq!(
            snapshot.secondary_window.unwrap().remaining_percent,
            Some(80.0)
        );
    }

    #[test]
    fn treats_omitted_zero_remaining_fraction_as_zero_percent() {
        let value = serde_json::json!({
            "groups": [
                {
                    "displayName": "Gemini Models",
                    "buckets": [
                        { "id": "gemini-5h", "window": "5h", "reset_time": "2026-12-14T18:00:00Z" },
                        { "id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0 }
                    ]
                },
                {
                    "displayName": "Claude and GPT models",
                    "buckets": [
                        { "id": "3p-5h", "window": "5h", "reset_time": "2026-12-14T19:00:00Z" },
                        { "id": "3p-weekly", "window": "weekly", "exhausted": true }
                    ]
                }
            ]
        });

        let snapshot = parse_quota_summary(&value, SnapshotSource::AgyCli);
        let five = snapshot.primary_window.expect("5h window");
        assert_eq!(five.remaining_percent, Some(0.0));
        assert_eq!(five.used_percent, Some(100.0));

        let weekly = snapshot.secondary_window.expect("weekly window");
        assert_eq!(weekly.remaining_percent, Some(0.0));
        assert_eq!(weekly.used_percent, Some(100.0));

        assert_eq!(snapshot.extra_items.len(), 2);
        assert_eq!(snapshot.extra_items[0].status, "剩 0%");
        assert!(!snapshot.extra_items[0].available);
        assert_eq!(snapshot.extra_items[1].status, "剩 0%");
        assert!(!snapshot.extra_items[1].available);
    }

    #[test]
    fn empty_bucket_is_not_treated_as_zero_percent() {
        let value = serde_json::json!({});
        assert_eq!(parse_bucket_remaining(&value, None, None, None), None);
    }
}
