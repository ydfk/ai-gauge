use std::collections::{BTreeMap, BTreeSet};

use chrono::{Local, TimeZone};

use crate::{
    config::{AppConfig, DisplayMode, ProviderItemConfig},
    model::{
        format_plan_name, ExtraDetailItem, ProviderId, ProviderSnapshot, RemainingLevel,
        ResetCreditItem, SnapshotSource, SnapshotStatus, UsageWindow,
    },
};

/// 跨平台统一 UI 展示总模型（Win11 / macOS 26 / Linux 共用）
#[derive(Debug, Clone, PartialEq)]
pub struct DashboardViewModel {
    pub menu_bar_title: String,
    pub tray_tooltip: String,
    pub top_metrics: Vec<TopMetricVM>,
    pub provider_tabs: Vec<ProviderTabVM>,
    pub hover_items: Vec<HoverProviderVM>,
    pub active_detail: ProviderDetailVM,
    pub version_text: String,
    pub has_enabled_providers: bool,
    pub is_refreshing: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TopMetricVM {
    pub id: String,
    pub short_label: String,
    pub value_text: String,
    pub remaining: f32,
    pub level: RemainingLevel,
    pub known: bool,
    pub weekly_bar: Option<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProviderTabVM {
    pub id: String,
    pub name: String,
    pub badge_text: String,
    pub remaining: f32,
    pub level: RemainingLevel,
    pub known: bool,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HoverProviderVM {
    pub id: String,
    pub name: String,
    pub plan_text: String,
    pub status_text: String,
    pub has_usage: bool,
    pub five_text: String,
    pub five_reset: String,
    pub five_remaining: f32,
    pub five_level: RemainingLevel,
    pub five_unlimited: bool,
    pub seven_text: String,
    pub seven_reset: String,
    pub seven_remaining: f32,
    pub seven_level: RemainingLevel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DetailItemVM {
    pub title: String,
    pub subtitle: String,
    pub status: String,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProviderDetailVM {
    pub provider_id: String,
    pub provider_name: String,
    pub has_enabled_providers: bool,
    pub status_text: String,
    pub login_needed: bool,
    pub login_action_label: String,
    pub plan_text: String,
    pub source_text: String,
    pub five_used_text: String,
    pub five_remaining_text: String,
    pub five_reset_text: String,
    pub five_remaining: f32,
    pub five_level: RemainingLevel,
    pub five_visible: bool,
    pub five_unlimited: bool,
    pub seven_used_text: String,
    pub seven_remaining_text: String,
    pub seven_reset_text: String,
    pub seven_remaining: f32,
    pub seven_level: RemainingLevel,
    pub extra_fact_label: String,
    pub extra_fact_value: String,
    pub detail_section_title: String,
    pub detail_items: Vec<DetailItemVM>,
    pub updated_text: String,
}

pub fn build_dashboard_view_model(
    config: &AppConfig,
    snapshots: &BTreeMap<ProviderId, ProviderSnapshot>,
    refreshing_providers: &BTreeSet<ProviderId>,
    runtime_messages: &BTreeMap<ProviderId, String>,
    app_version: &str,
) -> DashboardViewModel {
    let enabled = config.enabled_providers();
    let enabled_count = enabled.len();
    let active_snapshot = snapshots.get(&config.active_provider);
    let override_status = runtime_messages
        .get(&config.active_provider)
        .map(String::as_str);

    DashboardViewModel {
        menu_bar_title: menu_bar_title(config.desktop.macos.menu_bar_display, &enabled, snapshots),
        tray_tooltip: tray_tooltip(config, &enabled, snapshots),
        top_metrics: top_metrics(&enabled, snapshots),
        provider_tabs: provider_tabs(&enabled, config.active_provider, snapshots),
        hover_items: hover_items(config, &enabled, snapshots),
        active_detail: provider_detail(
            config.active_provider,
            config.provider_config(config.active_provider),
            active_snapshot,
            enabled_count,
            override_status,
        ),
        version_text: format!("v{app_version}"),
        has_enabled_providers: enabled_count > 0,
        is_refreshing: !refreshing_providers.is_empty(),
    }
}

/// 解析最终展示的订阅层级：优先采用采集器自动识别的结果，缺失时回退到手动标注，均无则返回空字符串
pub fn effective_plan_text(
    snapshot: Option<&ProviderSnapshot>,
    item_config: &ProviderItemConfig,
) -> String {
    snapshot
        .and_then(|value| value.plan_type.as_deref())
        .map(format_plan_name)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            let override_plan = format_plan_name(&item_config.plan_override);
            (!override_plan.is_empty()).then_some(override_plan)
        })
        .unwrap_or_default()
}

/// 有 5h 限制时优先显示短周期，但周额度耗尽后，5h 余量也无法使用。
fn top_quota(snapshot: Option<&ProviderSnapshot>) -> (Option<f64>, Option<f32>) {
    let Some(snapshot) = snapshot else {
        return (None, None);
    };
    let remaining = |window: &UsageWindow| {
        window
            .remaining_percent
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(0.0, 100.0))
    };
    let weekly = snapshot.secondary_window.as_ref().and_then(remaining);
    if snapshot.primary_window_unlimited || snapshot.primary_window.is_none() {
        return (weekly, None);
    }
    let five = snapshot.primary_window.as_ref().and_then(remaining);
    if weekly == Some(0.0) {
        return (Some(0.0), Some(0.0));
    }
    (five, five.and(weekly).map(|value| value as f32))
}

fn top_value_text(main: Option<f64>, weekly_bar: Option<f32>) -> String {
    if weekly_bar == Some(0.0) {
        "周 0%".to_string()
    } else {
        main.map(|value| format!("{value:.0}%"))
            .unwrap_or_else(|| "--".to_string())
    }
}

pub fn menu_bar_title(
    mode: DisplayMode,
    enabled: &[ProviderId],
    snapshots: &BTreeMap<ProviderId, ProviderSnapshot>,
) -> String {
    if mode == DisplayMode::IconOnly || enabled.is_empty() {
        return String::new();
    }
    enabled
        .iter()
        .map(|provider| {
            let (main, weekly_bar) = top_quota(snapshots.get(provider));
            let value = top_value_text(main, weekly_bar);
            format!("{} {value}", provider.short_symbol())
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn tray_tooltip(
    config: &AppConfig,
    enabled: &[ProviderId],
    snapshots: &BTreeMap<ProviderId, ProviderSnapshot>,
) -> String {
    if enabled.is_empty() {
        return "AI Gauge\n未启用监控平台".to_string();
    }
    let mut lines = vec!["AI Gauge".to_string()];
    for provider in enabled {
        let Some(snapshot) = snapshots.get(provider) else {
            lines.push(format!("{}: 正在读取", provider.display_name()));
            continue;
        };
        if !snapshot.has_usage() {
            lines.push(format!(
                "{}: {}",
                provider.display_name(),
                status_text_for(*provider, &snapshot.status, false)
            ));
            continue;
        }
        let five = if snapshot.primary_window_unlimited {
            "5h 无限".to_string()
        } else {
            let pct = percent(
                snapshot
                    .primary_window
                    .as_ref()
                    .and_then(|w| w.remaining_percent),
            );
            let reset = window_reset_text(*provider, snapshot.primary_window.as_ref());
            format!("5h {pct} ({reset})")
        };
        let seven_pct = percent(
            snapshot
                .secondary_window
                .as_ref()
                .and_then(|w| w.remaining_percent),
        );
        let seven_reset = window_reset_text(*provider, snapshot.secondary_window.as_ref());
        let plan_value = effective_plan_text(Some(snapshot), config.provider_config(*provider));
        let plan = if plan_value.is_empty() {
            String::new()
        } else {
            format!(" [{plan_value}]")
        };
        lines.push(format!(
            "{}{plan}: {five} · 7d {seven_pct} ({seven_reset})",
            provider.display_name()
        ));
    }
    lines.join("\n")
}

pub fn top_metrics(
    enabled: &[ProviderId],
    snapshots: &BTreeMap<ProviderId, ProviderSnapshot>,
) -> Vec<TopMetricVM> {
    enabled
        .iter()
        .map(|provider| {
            let (main, weekly_bar) = top_quota(snapshots.get(provider));
            TopMetricVM {
                id: provider.id().to_string(),
                short_label: provider.display_name().to_string(),
                value_text: top_value_text(main, weekly_bar),
                remaining: main.unwrap_or(0.0) as f32,
                level: RemainingLevel::from_remaining(main),
                known: main.is_some(),
                weekly_bar,
            }
        })
        .collect()
}

pub fn provider_tabs(
    enabled: &[ProviderId],
    active_provider: ProviderId,
    snapshots: &BTreeMap<ProviderId, ProviderSnapshot>,
) -> Vec<ProviderTabVM> {
    enabled
        .iter()
        .map(|provider| {
            let bottleneck = snapshots
                .get(provider)
                .and_then(ProviderSnapshot::bottleneck_remaining);
            ProviderTabVM {
                id: provider.id().to_string(),
                name: provider.display_name().to_string(),
                badge_text: bottleneck
                    .map(|value| format!("{:.0}%", value.clamp(0.0, 100.0)))
                    .unwrap_or_else(|| "--".to_string()),
                remaining: bottleneck.unwrap_or(0.0) as f32,
                level: RemainingLevel::from_remaining(bottleneck),
                known: bottleneck.is_some(),
                active: active_provider == *provider,
            }
        })
        .collect()
}

pub fn hover_items(
    config: &AppConfig,
    enabled: &[ProviderId],
    snapshots: &BTreeMap<ProviderId, ProviderSnapshot>,
) -> Vec<HoverProviderVM> {
    enabled
        .iter()
        .map(|provider| {
            let Some(snapshot) = snapshots.get(provider) else {
                return HoverProviderVM {
                    id: provider.id().to_string(),
                    name: provider.display_name().to_string(),
                    plan_text: "加载中".to_string(),
                    status_text: format!("正在读取 {} 用量", provider.display_name()),
                    has_usage: false,
                    five_text: "未知".to_string(),
                    five_reset: "未知".to_string(),
                    five_remaining: 0.0,
                    five_level: RemainingLevel::Unknown,
                    five_unlimited: false,
                    seven_text: "未知".to_string(),
                    seven_reset: "未知".to_string(),
                    seven_remaining: 0.0,
                    seven_level: RemainingLevel::Unknown,
                };
            };
            let five = snapshot.primary_window.as_ref();
            let seven = snapshot.secondary_window.as_ref();
            let has_usage = snapshot.has_usage()
                || snapshot.primary_window.is_some()
                || snapshot.secondary_window.is_some();
            let five_unlimited = snapshot.primary_window_unlimited;
            let five_pct = five.and_then(|value| value.remaining_percent);
            let seven_pct = seven.and_then(|value| value.remaining_percent);

            HoverProviderVM {
                id: provider.id().to_string(),
                name: provider.display_name().to_string(),
                plan_text: effective_plan_text(Some(snapshot), config.provider_config(*provider)),
                status_text: status_text_for(*provider, &snapshot.status, has_usage),
                has_usage,
                five_text: if five_unlimited {
                    "无限".to_string()
                } else {
                    percent(five_pct)
                },
                five_reset: if five_unlimited {
                    "无需重置".to_string()
                } else {
                    hover_reset_text(*provider, five)
                },
                five_remaining: five_pct.unwrap_or(if five_unlimited { 100.0 } else { 0.0 }) as f32,
                five_level: if five_unlimited {
                    RemainingLevel::Full
                } else {
                    RemainingLevel::from_remaining(five_pct)
                },
                five_unlimited,
                seven_text: percent(seven_pct),
                seven_reset: hover_reset_text(*provider, seven),
                seven_remaining: seven_pct.unwrap_or(0.0) as f32,
                seven_level: RemainingLevel::from_remaining(seven_pct),
            }
        })
        .collect()
}

pub fn provider_detail(
    provider: ProviderId,
    item_config: &ProviderItemConfig,
    snapshot: Option<&ProviderSnapshot>,
    enabled_count: usize,
    override_status: Option<&str>,
) -> ProviderDetailVM {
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
    let has_cached_windows = five.is_some() || seven.is_some();

    let (detail_items, detail_section_title) = if provider == ProviderId::Codex {
        let items: Vec<DetailItemVM> = current
            .credits
            .as_ref()
            .map(|credits| credits.items.iter().map(credit_display).collect())
            .unwrap_or_default();
        let total = items.len();
        (items, format!("重置券明细 · 共 {total} 张"))
    } else {
        (
            current
                .extra_items
                .iter()
                .map(extra_detail_display)
                .collect(),
            current
                .extra_section_title
                .clone()
                .unwrap_or_else(|| "附加模型组额度".to_string()),
        )
    };

    let (extra_fact_label, extra_fact_value) = match provider {
        ProviderId::Codex => (
            "可用重置".to_string(),
            current
                .credits
                .as_ref()
                .and_then(|credits| credits.available_reset_count())
                .map(|count| count.to_string())
                .unwrap_or_else(|| "未知".to_string()),
        ),
        ProviderId::Antigravity => (
            "模型范围".to_string(),
            if current.has_usage() || has_cached_windows {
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
    } else if let Some(msg) = override_status.filter(|s| !s.is_empty()) {
        msg.to_string()
    } else if !has_snapshot {
        format!("正在读取 {} 用量", provider.display_name())
    } else {
        status_text_for(provider, &current.status, has_cached_windows)
    };

    let login_needed = has_snapshot
        && matches!(
            current.status,
            SnapshotStatus::NotLoggedIn
                | SnapshotStatus::InvalidAuth
                | SnapshotStatus::NotInstalled
        );

    let login_action_label = match provider {
        ProviderId::Codex => "未检测到有效登录状态   打开 Codex 登录".to_string(),
        ProviderId::Antigravity => "未检测到 Antigravity (agy) 登录   打开终端登录".to_string(),
    };

    let plan_text = effective_plan_text(snapshot, item_config);

    let five_pct = five.and_then(|value| value.remaining_percent);
    let seven_pct = seven.and_then(|value| value.remaining_percent);

    ProviderDetailVM {
        provider_id: provider.id().to_string(),
        provider_name: provider.display_name().to_string(),
        has_enabled_providers: enabled_count > 0,
        status_text,
        login_needed,
        login_action_label,
        plan_text,
        source_text: if has_snapshot {
            source_text(&current.source).to_string()
        } else {
            "加载中".to_string()
        },
        five_used_text: if five_unlimited {
            "当前套餐不受限制".to_string()
        } else {
            used_text(five)
        },
        five_remaining_text: if five_unlimited {
            "无限".to_string()
        } else {
            percent(five_pct)
        },
        five_reset_text: if five_unlimited {
            "无需重置".to_string()
        } else {
            window_reset_text(provider, five)
        },
        five_remaining: five_pct.unwrap_or(if five_unlimited { 100.0 } else { 0.0 }) as f32,
        five_level: if five_unlimited {
            RemainingLevel::Full
        } else {
            RemainingLevel::from_remaining(five_pct)
        },
        five_visible: !five_unlimited,
        five_unlimited,
        seven_used_text: used_text(seven),
        seven_remaining_text: percent(seven_pct),
        seven_reset_text: window_reset_text(provider, seven),
        seven_remaining: seven_pct.unwrap_or(0.0) as f32,
        seven_level: RemainingLevel::from_remaining(seven_pct),
        extra_fact_label,
        extra_fact_value,
        detail_section_title,
        detail_items,
        updated_text: if has_snapshot {
            timestamp(current.updated_at)
        } else {
            "--:--:--".to_string()
        },
    }
}

fn credit_display(item: &ResetCreditItem) -> DetailItemVM {
    let (status, available) = credit_status(item.status.as_deref());
    DetailItemVM {
        title: credit_title(item.title.as_deref()),
        status,
        subtitle: item
            .expires_at
            .as_deref()
            .map(|value| format!("到期 {value}"))
            .unwrap_or_else(|| "未提供到期时间".to_string()),
        available,
    }
}

fn extra_detail_display(item: &ExtraDetailItem) -> DetailItemVM {
    DetailItemVM {
        title: item.title.clone(),
        status: item.status.clone(),
        subtitle: item.subtitle.clone(),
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
        return "暂未消耗".to_string();
    }
    "未知".to_string()
}

fn hover_reset_text(provider: ProviderId, window: Option<&UsageWindow>) -> String {
    let raw = window_reset_text(provider, window);
    if raw == "暂未消耗" || raw == "未知" {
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

fn status_text_for(provider: ProviderId, status: &SnapshotStatus, has_cached: bool) -> String {
    let name = provider.display_name();
    match status {
        SnapshotStatus::Ok => "用量状态正常".to_string(),
        SnapshotStatus::NotInstalled => format!("未检测到 {name} CLI 或凭据"),
        SnapshotStatus::NotLoggedIn => format!("未检测到 {name} 登录状态"),
        SnapshotStatus::InvalidAuth => format!("{name} 凭据无效，请重新登录"),
        SnapshotStatus::RequestFailed if has_cached => {
            format!("{name} 刷新失败，当前显示上次记录")
        }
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
    fn unknown_and_clamping_rules_hold() {
        assert_eq!(percent(None), "未知");
        assert_eq!(reset_time(None), "未知");
        assert_eq!(percent(Some(120.0)), "100%");
        assert_eq!(percent(Some(-2.0)), "0%");
    }

    #[test]
    fn menu_bar_title_formats_multi_provider_and_icon_only() {
        let mut snapshots = BTreeMap::new();
        snapshots.insert(ProviderId::Codex, codex_snapshot());
        let enabled = vec![ProviderId::Codex, ProviderId::Antigravity];

        let summary = menu_bar_title(DisplayMode::Summary, &enabled, &snapshots);
        assert_eq!(summary, "◎ 21% · ✦ --");

        let icon_only = menu_bar_title(DisplayMode::IconOnly, &enabled, &snapshots);
        assert_eq!(icon_only, "");
    }

    #[test]
    fn top_quota_keeps_five_hour_number_and_separate_weekly_bar() {
        let mut codex = codex_snapshot();
        codex.primary_window_unlimited = false;
        codex.primary_window = Some(UsageWindow {
            name: "5h".to_string(),
            used_percent: Some(18.0),
            remaining_percent: Some(82.0),
            reset_at: None,
            window_duration_seconds: Some(18_000),
        });
        let enabled = [ProviderId::Codex];
        let snapshots = BTreeMap::from([(ProviderId::Codex, codex.clone())]);
        let metrics = top_metrics(&enabled, &snapshots);
        assert_eq!(metrics[0].value_text, "82%");
        assert_eq!(metrics[0].remaining, 82.0);
        assert_eq!(metrics[0].level, RemainingLevel::Full);
        assert_eq!(metrics[0].weekly_bar, Some(21.0));
        assert_eq!(
            menu_bar_title(DisplayMode::Summary, &enabled, &snapshots),
            "◎ 82%"
        );

        codex.secondary_window.as_mut().unwrap().remaining_percent = Some(100.0);
        assert_eq!(top_quota(Some(&codex)), (Some(82.0), Some(100.0)));
        codex.secondary_window = None;
        assert_eq!(top_quota(Some(&codex)), (Some(82.0), None));
    }

    #[test]
    fn empty_weekly_quota_blocks_full_five_hour_quota_until_recovery() {
        let mut codex = codex_snapshot();
        codex.primary_window_unlimited = false;
        codex.primary_window = Some(UsageWindow {
            name: "5h".to_string(),
            used_percent: Some(0.0),
            remaining_percent: Some(100.0),
            reset_at: None,
            window_duration_seconds: Some(18_000),
        });
        let weekly = codex.secondary_window.as_mut().unwrap();
        weekly.remaining_percent = Some(0.0);
        weekly.used_percent = Some(100.0);
        let enabled = [ProviderId::Codex];
        let mut snapshots = BTreeMap::from([(ProviderId::Codex, codex.clone())]);
        let metrics = top_metrics(&enabled, &snapshots);
        assert_eq!(metrics[0].value_text, "周 0%");
        assert_eq!(metrics[0].remaining, 0.0);
        assert_eq!(metrics[0].level, RemainingLevel::Empty);
        assert_eq!(metrics[0].weekly_bar, Some(0.0));
        assert_eq!(
            menu_bar_title(DisplayMode::Summary, &enabled, &snapshots),
            "◎ 周 0%"
        );
        let hover = hover_items(&AppConfig::default(), &enabled, &snapshots);
        assert_eq!(hover[0].five_text, "100%");
        assert_eq!(hover[0].seven_text, "0%");

        codex.secondary_window.as_mut().unwrap().remaining_percent = Some(0.2);
        snapshots.insert(ProviderId::Codex, codex);
        let restored = top_metrics(&enabled, &snapshots);
        assert_eq!(restored[0].value_text, "100%");
        assert_eq!(restored[0].weekly_bar, Some(0.2));
    }

    #[test]
    fn top_quota_uses_weekly_alone_without_a_five_hour_limit() {
        let mut codex = codex_snapshot();
        assert_eq!(top_quota(Some(&codex)), (Some(21.0), None));
        codex.primary_window_unlimited = false;
        assert_eq!(top_quota(Some(&codex)), (Some(21.0), None));
        assert_eq!(top_quota(None), (None, None));
    }

    #[test]
    fn unlimited_window_and_all_credit_items_are_preserved() {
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

        let detail = provider_detail(
            ProviderId::Codex,
            &ProviderItemConfig::default_for(ProviderId::Codex),
            Some(&value),
            1,
            None,
        );
        assert!(detail.five_unlimited);
        assert_eq!(detail.five_remaining_text, "无限");
        assert_eq!(detail.extra_fact_value, "4");
        assert_eq!(detail.detail_section_title, "重置券明细 · 共 4 张");
        assert_eq!(detail.detail_items.len(), 4);
        assert_eq!(detail.detail_items[0].title, "完整重置（5h + 7d）");
    }

    #[test]
    fn plan_text_prefers_auto_detected_then_manual_override_and_omits_unknown() {
        let mut config = AppConfig {
            active_provider: ProviderId::Antigravity,
            ..Default::default()
        };
        config.providers.codex.enabled = false;

        let mut antigravity_snapshot = ProviderSnapshot::empty_for(
            ProviderId::Antigravity,
            SnapshotSource::AgyCli,
            SnapshotStatus::Ok,
        );
        antigravity_snapshot.primary_window = Some(UsageWindow {
            name: "5h".to_string(),
            used_percent: Some(10.0),
            remaining_percent: Some(90.0),
            reset_at: Some(1_790_000_000),
            window_duration_seconds: Some(18_000),
        });

        let mut snapshots = BTreeMap::new();
        snapshots.insert(ProviderId::Antigravity, antigravity_snapshot.clone());
        let empty_set = BTreeSet::new();
        let empty_msgs = BTreeMap::new();

        // 1. 自动无值且手动为空：详情、悬浮卡均为空字符串，托盘提示不带 [未知]
        let vm1 = build_dashboard_view_model(&config, &snapshots, &empty_set, &empty_msgs, "0.2.0");
        assert_eq!(vm1.active_detail.plan_text, "");
        assert_eq!(vm1.hover_items[0].plan_text, "");
        assert!(!vm1.tray_tooltip.contains('['));

        // 2. 自动无值且手动标注为 Pro：详情、悬浮卡、托盘提示均展示 Pro
        config.providers.antigravity.plan_override = "Pro".to_string();
        let vm2 = build_dashboard_view_model(&config, &snapshots, &empty_set, &empty_msgs, "0.2.0");
        assert_eq!(vm2.active_detail.plan_text, "Pro");
        assert_eq!(vm2.hover_items[0].plan_text, "Pro");
        assert!(vm2.tray_tooltip.contains("Antigravity [Pro]:"));

        // 3. 自动检测到 Ultra 时覆盖手动标注 Pro
        antigravity_snapshot.plan_type = Some("Google AI Ultra".to_string());
        snapshots.insert(ProviderId::Antigravity, antigravity_snapshot);
        let vm3 = build_dashboard_view_model(&config, &snapshots, &empty_set, &empty_msgs, "0.2.0");
        assert_eq!(vm3.active_detail.plan_text, "Ultra");
        assert_eq!(vm3.hover_items[0].plan_text, "Ultra");
        assert!(vm3.tray_tooltip.contains("Antigravity [Ultra]:"));
    }

    #[test]
    fn zero_remaining_shows_zero_percent_while_missing_keeps_dashes() {
        let mut codex = codex_snapshot();
        codex.secondary_window = Some(UsageWindow {
            name: "weekly".to_string(),
            used_percent: Some(100.0),
            remaining_percent: Some(0.0),
            reset_at: Some(1_790_000_000),
            window_duration_seconds: Some(604_800),
        });
        let mut not_logged_in = ProviderSnapshot::empty_for(
            ProviderId::Antigravity,
            SnapshotSource::AgyCli,
            SnapshotStatus::NotLoggedIn,
        );
        not_logged_in.normalize();

        let mut snapshots = BTreeMap::new();
        snapshots.insert(ProviderId::Codex, codex);
        snapshots.insert(ProviderId::Antigravity, not_logged_in);

        let enabled = vec![ProviderId::Codex, ProviderId::Antigravity];
        assert_eq!(
            menu_bar_title(DisplayMode::Summary, &enabled, &snapshots),
            "◎ 0% · ✦ --"
        );

        let tabs = provider_tabs(&enabled, ProviderId::Codex, &snapshots);
        assert_eq!(tabs[0].badge_text, "0%");
        assert_eq!(tabs[0].level, RemainingLevel::Empty);
        assert_eq!(tabs[1].badge_text, "--");
        assert_eq!(tabs[1].level, RemainingLevel::Unknown);
    }
}
