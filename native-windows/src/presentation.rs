use std::collections::BTreeMap;

use chrono::{Local, TimeZone};
use slint::{ModelRc, VecModel};

use crate::{
    config::AppConfig,
    model::{
        format_plan_name, ExtraDetailItem, ProviderId, ProviderSnapshot, ResetCreditItem,
        SnapshotSource, SnapshotStatus, UsageWindow,
    },
    CreditDisplay, GaugeData, HoverProviderItem, ProviderTab, TopMetricItem,
};

pub fn gauge_data(
    provider: ProviderId,
    snapshot: Option<&ProviderSnapshot>,
    enabled_count: usize,
) -> GaugeData {
    let fallback = ProviderSnapshot::empty_for(
        provider,
        default_source(provider),
        SnapshotStatus::RequestFailed,
    );
    let has_snapshot = snapshot.is_some();
    let current = snapshot.unwrap_or(&fallback);
    let five = current.primary_window.as_ref();
    let seven = current.secondary_window.as_ref();
    let five_unlimited = current.primary_window_unlimited;

    let credit_items: Vec<CreditDisplay>;
    let credit_total_text: String;

    if provider == ProviderId::Codex {
        credit_items = current
            .credits
            .as_ref()
            .map(|credits| credits.items.iter().map(credit_display).collect())
            .unwrap_or_default();
        let total = current
            .credits
            .as_ref()
            .map(|credits| credits.items.len())
            .unwrap_or(0);
        credit_total_text = format!("重置券明细 · 共 {total} 张");
    } else {
        credit_items = current
            .extra_items
            .iter()
            .map(extra_detail_display)
            .collect();
        credit_total_text = current
            .extra_section_title
            .clone()
            .unwrap_or_else(|| "附加模型组额度".to_string());
    }

    let (extra_fact_label, extra_fact_value) = match provider {
        ProviderId::Codex => (
            "可用重置".to_string(),
            current
                .credits
                .as_ref()
                .and_then(|credits| credits.available_count)
                .map(|count| count.to_string())
                .unwrap_or_else(|| "未知".to_string()),
        ),
        ProviderId::Antigravity => (
            "模型范围".to_string(),
            if current.has_usage() {
                if current.extra_items.is_empty() {
                    "Gemini 组".to_string()
                } else {
                    "Gemini / 3P".to_string()
                }
            } else {
                "未知".to_string()
            },
        ),
    };

    let status_text = if enabled_count == 0 {
        "未启用任何监控平台".to_string()
    } else if !has_snapshot {
        format!("正在读取 {} 用量", provider.display_name())
    } else {
        status_text_for(provider, &current.status)
    };

    let login_needed = has_snapshot
        && matches!(
            current.status,
            SnapshotStatus::NotLoggedIn
                | SnapshotStatus::InvalidAuth
                | SnapshotStatus::NotInstalled
        );

    let login_action_label = match provider {
        ProviderId::Codex => "未检测到有效登录状态   打开 Codex 登录",
        ProviderId::Antigravity => "未检测到 Antigravity (agy) 登录   打开终端登录",
    };

    let plan_text = current
        .plan_type
        .as_deref()
        .map(format_plan_name)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "未知".to_string());

    GaugeData {
        provider_id: provider.id().into(),
        provider_name: provider.display_name().into(),
        has_enabled_providers: enabled_count > 0,
        status_text: status_text.into(),
        login_needed,
        login_action_label: login_action_label.into(),
        plan_text: plan_text.into(),
        source_text: if has_snapshot {
            source_text(&current.source)
        } else {
            "加载中"
        }
        .into(),
        five_used_text: if five_unlimited {
            "当前套餐不受限制".into()
        } else {
            used_text(five).into()
        },
        five_remaining_text: if five_unlimited {
            "无限".into()
        } else {
            percent(five.and_then(|value| value.remaining_percent)).into()
        },
        five_reset_text: if five_unlimited {
            "无需重置".into()
        } else {
            window_reset_text(provider, five).into()
        },
        five_remaining: five
            .and_then(|value| value.remaining_percent)
            .unwrap_or(if five_unlimited { 100.0 } else { 0.0 }) as f32,
        five_visible: !five_unlimited,
        five_unlimited,
        seven_used_text: used_text(seven).into(),
        seven_remaining_text: percent(seven.and_then(|value| value.remaining_percent)).into(),
        seven_reset_text: window_reset_text(provider, seven).into(),
        seven_remaining: seven
            .and_then(|value| value.remaining_percent)
            .unwrap_or(0.0) as f32,
        extra_fact_label: extra_fact_label.into(),
        extra_fact_value: extra_fact_value.into(),
        credit_total_text: credit_total_text.into(),
        credit_items: ModelRc::new(VecModel::from(credit_items)),
        updated_text: if has_snapshot {
            timestamp(current.updated_at).into()
        } else {
            "--:--:--".into()
        },
    }
}

pub fn top_metrics(
    config: &AppConfig,
    snapshots: &BTreeMap<ProviderId, ProviderSnapshot>,
) -> Vec<TopMetricItem> {
    config
        .enabled_providers()
        .into_iter()
        .map(|provider| {
            let bottleneck = snapshots
                .get(&provider)
                .and_then(ProviderSnapshot::bottleneck_remaining);
            TopMetricItem {
                id: provider.id().into(),
                short_label: provider.display_name().into(),
                value_text: percent(bottleneck).into(),
                remaining: bottleneck.unwrap_or(0.0) as f32,
                known: bottleneck.is_some(),
            }
        })
        .collect()
}

pub fn provider_tabs(
    config: &AppConfig,
    snapshots: &BTreeMap<ProviderId, ProviderSnapshot>,
) -> Vec<ProviderTab> {
    config
        .enabled_providers()
        .into_iter()
        .map(|provider| {
            let bottleneck = snapshots
                .get(&provider)
                .and_then(ProviderSnapshot::bottleneck_remaining);
            ProviderTab {
                id: provider.id().into(),
                name: provider.display_name().into(),
                badge_text: bottleneck
                    .map(|value| format!("{:.0}%", value.clamp(0.0, 100.0)))
                    .unwrap_or_else(|| "--".to_string())
                    .into(),
                remaining: bottleneck.unwrap_or(0.0) as f32,
                known: bottleneck.is_some(),
                active: config.active_provider == provider,
            }
        })
        .collect()
}

pub fn hover_items(
    config: &AppConfig,
    snapshots: &BTreeMap<ProviderId, ProviderSnapshot>,
) -> Vec<HoverProviderItem> {
    config
        .enabled_providers()
        .into_iter()
        .map(|provider| {
            let Some(snapshot) = snapshots.get(&provider) else {
                return HoverProviderItem {
                    name: provider.display_name().into(),
                    plan_text: "加载中".into(),
                    status_text: format!("正在读取 {} 用量", provider.display_name()).into(),
                    has_usage: false,
                    five_text: "未知".into(),
                    five_reset: "未知".into(),
                    five_remaining: 0.0,
                    five_unlimited: false,
                    seven_text: "未知".into(),
                    seven_reset: "未知".into(),
                    seven_remaining: 0.0,
                };
            };
            let five = snapshot.primary_window.as_ref();
            let seven = snapshot.secondary_window.as_ref();
            let has_usage = snapshot.has_usage();
            let five_unlimited = snapshot.primary_window_unlimited;
            HoverProviderItem {
                name: provider.display_name().into(),
                plan_text: snapshot
                    .plan_type
                    .as_deref()
                    .map(format_plan_name)
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "未知".to_string())
                    .into(),
                status_text: status_text_for(provider, &snapshot.status).into(),
                has_usage,
                five_text: if five_unlimited {
                    "无限".into()
                } else {
                    percent(five.and_then(|value| value.remaining_percent)).into()
                },
                five_reset: if five_unlimited {
                    "无需重置".into()
                } else {
                    hover_reset_text(provider, five).into()
                },
                five_remaining: five
                    .and_then(|value| value.remaining_percent)
                    .unwrap_or(if five_unlimited { 100.0 } else { 0.0 })
                    as f32,
                five_unlimited,
                seven_text: percent(seven.and_then(|value| value.remaining_percent)).into(),
                seven_reset: hover_reset_text(provider, seven).into(),
                seven_remaining: seven
                    .and_then(|value| value.remaining_percent)
                    .unwrap_or(0.0) as f32,
            }
        })
        .collect()
}

pub fn tray_tooltip(
    config: &AppConfig,
    snapshots: &BTreeMap<ProviderId, ProviderSnapshot>,
) -> String {
    let enabled = config.enabled_providers();
    if enabled.is_empty() {
        return "AI Gauge\n未启用监控平台".to_string();
    }
    let mut lines = vec!["AI Gauge".to_string()];
    for provider in enabled {
        let Some(snapshot) = snapshots.get(&provider) else {
            lines.push(format!("{}: 加载中", provider.display_name()));
            continue;
        };
        if !snapshot.has_usage() {
            lines.push(format!("{}: --", provider.display_name()));
            continue;
        }
        let five = if snapshot.primary_window_unlimited {
            "5h 无限".to_string()
        } else {
            format!(
                "5h {}",
                percent(
                    snapshot
                        .primary_window
                        .as_ref()
                        .and_then(|w| w.remaining_percent)
                )
            )
        };
        let seven = format!(
            "7d {}",
            percent(
                snapshot
                    .secondary_window
                    .as_ref()
                    .and_then(|w| w.remaining_percent)
            )
        );
        lines.push(format!("{}: {five} · {seven}", provider.display_name()));
    }
    lines.join("\n")
}

fn credit_display(item: &ResetCreditItem) -> CreditDisplay {
    let (status, available) = credit_status(item.status.as_deref());
    CreditDisplay {
        title: credit_title(item.title.as_deref()).into(),
        status: status.into(),
        expiry: item
            .expires_at
            .as_deref()
            .map(|value| format!("到期 {value}"))
            .unwrap_or_else(|| "未提供到期时间".to_string())
            .into(),
        available,
    }
}

fn extra_detail_display(item: &ExtraDetailItem) -> CreditDisplay {
    CreditDisplay {
        title: item.title.clone().into(),
        status: item.status.clone().into(),
        expiry: item.subtitle.clone().into(),
        available: item.available,
    }
}

fn credit_title(title: Option<&str>) -> String {
    match title {
        Some(value) if value.to_ascii_lowercase().contains("full reset") => {
            "完整重置（5h + 7d）".to_string()
        }
        Some(value) if !value.trim().is_empty() => value.to_string(),
        _ => "重置券".to_string(),
    }
}

fn credit_status(status: Option<&str>) -> (String, bool) {
    match status.map(str::to_ascii_lowercase).as_deref() {
        Some("available" | "active") => ("可用".to_string(), true),
        Some("used" | "consumed") => ("已使用".to_string(), false),
        Some("expired") => ("已过期".to_string(), false),
        Some(value) => (value.to_string(), false),
        None => ("未知".to_string(), false),
    }
}

fn used_text(window: Option<&UsageWindow>) -> String {
    match window.and_then(|value| value.used_percent) {
        Some(value) => format!("已用 {:.0}%", value.clamp(0.0, 100.0)),
        None => "已用 未知".to_string(),
    }
}

fn percent(value: Option<f64>) -> String {
    value
        .map(|value| format!("{:.0}%", value.clamp(0.0, 100.0)))
        .unwrap_or_else(|| "未知".to_string())
}

fn window_reset_text(provider: ProviderId, window: Option<&UsageWindow>) -> String {
    let Some(window) = window else {
        return "未知".to_string();
    };
    if let Some(ts) = window.reset_at.filter(|ts| *ts > 0) {
        return reset_time(Some(ts));
    }
    if provider == ProviderId::Antigravity
        && window
            .remaining_percent
            .is_some_and(|remaining| (remaining - 100.0).abs() < 0.01)
    {
        return "待激活".to_string();
    }
    "未知".to_string()
}

fn hover_reset_text(provider: ProviderId, window: Option<&UsageWindow>) -> String {
    let raw = window_reset_text(provider, window);
    if raw == "待激活" || raw == "未知" {
        raw
    } else {
        format!("重置 {raw}")
    }
}

fn reset_time(value: Option<i64>) -> String {
    value
        .and_then(|timestamp| Local.timestamp_opt(timestamp, 0).single())
        .map(|time| time.format("%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "未知".to_string())
}

fn timestamp(value: i64) -> String {
    Local
        .timestamp_opt(value, 0)
        .single()
        .map(|time| time.format("%H:%M:%S").to_string())
        .unwrap_or_else(|| "未知".to_string())
}

fn status_text_for(provider: ProviderId, status: &SnapshotStatus) -> String {
    let name = provider.display_name();
    match status {
        SnapshotStatus::Ok => "用量状态正常".to_string(),
        SnapshotStatus::NotInstalled => format!("未检测到 {name} CLI 或凭据"),
        SnapshotStatus::NotLoggedIn => format!("未检测到 {name} 登录状态"),
        SnapshotStatus::InvalidAuth => format!("{name} 凭据无效，请重新登录"),
        SnapshotStatus::RequestFailed => format!("{name} 用量查询失败"),
    }
}

fn source_text(source: &SnapshotSource) -> &'static str {
    match source {
        SnapshotSource::AppServer => "App Server",
        SnapshotSource::AuthJson => "AuthJson API",
        SnapshotSource::AgyCli => "AGY CLI",
        SnapshotSource::OAuthApi => "OAuth API",
    }
}

fn default_source(provider: ProviderId) -> SnapshotSource {
    match provider {
        ProviderId::Codex => SnapshotSource::AppServer,
        ProviderId::Antigravity => SnapshotSource::AgyCli,
    }
}

#[cfg(test)]
mod tests {
    use slint::Model;

    use super::*;
    use crate::model::UsageCredits;

    fn codex_snapshot() -> ProviderSnapshot {
        ProviderSnapshot {
            provider: ProviderId::Codex,
            source: SnapshotSource::AppServer,
            status: SnapshotStatus::Ok,
            plan_type: Some("plus".to_string()),
            primary_window: None,
            primary_window_unlimited: true,
            secondary_window: Some(UsageWindow {
                name: "weekly".to_string(),
                used_percent: Some(79.0),
                remaining_percent: Some(21.0),
                reset_at: None,
                window_duration_seconds: Some(604_800),
            }),
            credits: None,
            extra_section_title: None,
            extra_items: Vec::new(),
            rate_limit_reached_type: None,
            updated_at: 0,
        }
    }

    #[test]
    fn unknown_values_remain_unknown() {
        assert_eq!(percent(None), "未知");
        assert_eq!(reset_time(None), "未知");
    }

    #[test]
    fn percent_is_clamped() {
        assert_eq!(percent(Some(120.0)), "100%");
        assert_eq!(percent(Some(-2.0)), "0%");
    }

    #[test]
    fn unlimited_window_has_explicit_copy() {
        let data = gauge_data(ProviderId::Codex, Some(&codex_snapshot()), 1);
        assert!(data.five_unlimited);
        assert_eq!(data.five_remaining_text, "无限");
        assert_eq!(data.five_reset_text, "无需重置");
    }

    #[test]
    fn reset_count_is_raw_value_and_all_credit_items_are_preserved() {
        let mut value = codex_snapshot();
        value.credits = Some(UsageCredits {
            available_count: Some(4),
            reset_at: None,
            items: (1..=4)
                .map(|day| ResetCreditItem {
                    status: Some("available".to_string()),
                    title: Some("Full reset (Weekly + 5 hr)".to_string()),
                    granted_at: None,
                    expires_at: Some(format!("2026-11-{day:02} 12:00:00")),
                })
                .collect(),
        });

        let data = gauge_data(ProviderId::Codex, Some(&value), 1);

        assert_eq!(data.extra_fact_value, "4");
        assert_eq!(data.credit_total_text, "重置券明细 · 共 4 张");
        assert_eq!(data.credit_items.row_count(), 4);
        for index in 0..4 {
            assert_eq!(
                data.credit_items.row_data(index).unwrap().expiry,
                format!("到期 2026-11-{:02} 12:00:00", index + 1)
            );
        }
        assert_eq!(
            data.credit_items.row_data(0).unwrap().title,
            "完整重置（5h + 7d）"
        );
    }

    #[test]
    fn disabled_provider_is_hidden_from_top_tabs_and_hover() {
        let mut config = AppConfig::default();
        config.providers.antigravity.enabled = false;
        let mut snapshots = BTreeMap::new();
        snapshots.insert(ProviderId::Codex, codex_snapshot());
        snapshots.insert(
            ProviderId::Antigravity,
            ProviderSnapshot::empty_for(
                ProviderId::Antigravity,
                SnapshotSource::AgyCli,
                SnapshotStatus::Ok,
            ),
        );

        let metrics = top_metrics(&config, &snapshots);
        let tabs = provider_tabs(&config, &snapshots);
        let hover = hover_items(&config, &snapshots);

        assert_eq!(metrics.len(), 1);
        assert_eq!(metrics[0].id.as_str(), "codex");
        assert_eq!(tabs.len(), 1);
        assert_eq!(hover.len(), 1);
        assert_eq!(hover[0].name.as_str(), "Codex");
    }
}
