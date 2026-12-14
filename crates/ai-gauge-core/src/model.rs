use chrono::Local;
use serde::{Deserialize, Serialize};

/// 支持监控的 AI 平台标识
#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord, Default,
)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderId {
    #[default]
    Codex,
    #[serde(rename = "antigravity", alias = "gemini")]
    Antigravity,
}

impl ProviderId {
    pub const ALL: [ProviderId; 2] = [ProviderId::Codex, ProviderId::Antigravity];

    pub fn id(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
        }
    }

    pub fn short_symbol(self) -> &'static str {
        match self {
            Self::Codex => "◎",
            Self::Antigravity => "✦",
        }
    }

    pub fn from_id(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "codex" => Some(Self::Codex),
            "antigravity" | "gemini" => Some(Self::Antigravity),
            _ => None,
        }
    }
}

/// 平台数据源优先级抽象（Primary 为本地 CLI / App Server，Fallback 为本机 OAuth / AuthJson API）
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SourcePreference {
    #[default]
    #[serde(alias = "app-server", alias = "cli")]
    Primary,
    #[serde(alias = "api")]
    Fallback,
}

/// 将原始套餐字段标准化为简洁层级名称
pub fn format_plan_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    for (needle, label) in [
        ("ultra", "Ultra"),
        ("pro", "Pro"),
        ("plus", "Plus"),
        ("free", "Free"),
        ("team", "Team"),
        ("enterprise", "Enterprise"),
        ("standard", "Standard"),
    ] {
        if lower.contains(needle) {
            return label.to_string();
        }
    }
    let mut chars = trimmed.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// 单个时间窗口的用量信息
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
    pub name: String,
    pub used_percent: Option<f64>,
    pub remaining_percent: Option<f64>,
    pub reset_at: Option<i64>,
    pub window_duration_seconds: Option<i64>,
}

/// 单张重置券信息（Codex）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ResetCreditItem {
    pub status: Option<String>,
    pub title: Option<String>,
    pub granted_at: Option<String>,
    pub expires_at: Option<String>,
}

/// 重置券聚合信息（Codex）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct UsageCredits {
    pub available_count: Option<i64>,
    pub reset_at: Option<i64>,
    pub items: Vec<ResetCreditItem>,
}

impl UsageCredits {
    /// 计算可用重置次数：优先使用接口显式计数字段，缺失时按可用条目数量推断
    pub fn available_reset_count(&self) -> Option<i64> {
        if let Some(count) = self.available_count {
            return Some(count);
        }
        let recognized: Vec<&str> = self
            .items
            .iter()
            .filter_map(|item| item.status.as_deref())
            .filter_map(|status| {
                if status.eq_ignore_ascii_case("available") {
                    Some("available")
                } else if status.eq_ignore_ascii_case("active") {
                    Some("active")
                } else if status.eq_ignore_ascii_case("consumed")
                    || status.eq_ignore_ascii_case("used")
                    || status.eq_ignore_ascii_case("expired")
                {
                    Some("inactive")
                } else {
                    None
                }
            })
            .collect();
        if recognized.is_empty() {
            None
        } else {
            let count = recognized
                .iter()
                .filter(|status| matches!(**status, "available" | "active"))
                .count();
            Some(count as i64)
        }
    }
}

/// 附属明细条目（Antigravity 其他模型组额度等）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtraDetailItem {
    pub title: String,
    pub subtitle: String,
    pub status: String,
    pub available: bool,
}

/// 数据采集来源
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SnapshotSource {
    AuthJson,
    AppServer,
    AgyCli,
    /// 保留用于反序列化历史 `state.json`，不再产生新的 OAuth API 快照
    #[serde(rename = "oauth-api")]
    OAuthApi,
}

/// 采集结果状态
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotStatus {
    Ok,
    NotInstalled,
    NotLoggedIn,
    InvalidAuth,
    RequestFailed,
}

/// 剩余额度视觉告警等级
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RemainingLevel {
    Unknown,
    Empty,
    Critical,
    Low,
    Mid,
    Good,
    Full,
}

impl RemainingLevel {
    pub fn from_remaining(remaining: Option<f64>) -> Self {
        let Some(value) = remaining.filter(|v| v.is_finite()) else {
            return Self::Unknown;
        };
        let clamped = value.clamp(0.0, 100.0);
        if clamped <= 5.0 {
            Self::Empty
        } else if clamped <= 15.0 {
            Self::Critical
        } else if clamped <= 30.0 {
            Self::Low
        } else if clamped <= 50.0 {
            Self::Mid
        } else if clamped <= 70.0 {
            Self::Good
        } else {
            Self::Full
        }
    }
}

/// 单个平台的标准化脱敏配额快照
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSnapshot {
    #[serde(default)]
    pub provider: ProviderId,
    pub source: SnapshotSource,
    pub status: SnapshotStatus,
    pub plan_type: Option<String>,
    pub primary_window: Option<UsageWindow>,
    #[serde(default)]
    pub primary_window_unlimited: bool,
    pub secondary_window: Option<UsageWindow>,
    pub credits: Option<UsageCredits>,
    #[serde(default)]
    pub extra_section_title: Option<String>,
    #[serde(default)]
    pub extra_items: Vec<ExtraDetailItem>,
    pub rate_limit_reached_type: Option<String>,
    pub updated_at: i64,
}

impl ProviderSnapshot {
    pub fn empty_for(provider: ProviderId, source: SnapshotSource, status: SnapshotStatus) -> Self {
        Self {
            provider,
            source,
            status,
            plan_type: None,
            primary_window: None,
            primary_window_unlimited: false,
            secondary_window: None,
            credits: None,
            extra_section_title: None,
            extra_items: Vec::new(),
            rate_limit_reached_type: None,
            updated_at: Local::now().timestamp(),
        }
    }

    pub fn normalize(&mut self) {
        self.updated_at = Local::now().timestamp();
        normalize_window_reset(&mut self.primary_window);
        normalize_window_reset(&mut self.secondary_window);
        self.primary_window_unlimited = self.provider == ProviderId::Codex
            && self.status == SnapshotStatus::Ok
            && self.primary_window.is_none()
            && self.secondary_window.is_some();
        if let Some(plan) = self.plan_type.as_deref() {
            let formatted = format_plan_name(plan);
            self.plan_type = (!formatted.is_empty()).then_some(formatted);
        }
    }

    pub fn has_usage(&self) -> bool {
        self.status == SnapshotStatus::Ok
            && (self.primary_window.is_some() || self.secondary_window.is_some())
    }

    /// 提取当前平台所有有效且有限窗口中最低的剩余百分比（短板指标）
    pub fn bottleneck_remaining(&self) -> Option<f64> {
        let mut values = Vec::new();
        if !self.primary_window_unlimited {
            if let Some(remaining) = self
                .primary_window
                .as_ref()
                .and_then(|window| window.remaining_percent)
            {
                values.push(remaining.clamp(0.0, 100.0));
            }
        }
        if let Some(remaining) = self
            .secondary_window
            .as_ref()
            .and_then(|window| window.remaining_percent)
        {
            values.push(remaining.clamp(0.0, 100.0));
        }
        values.into_iter().reduce(f64::min)
    }
}

fn normalize_window_reset(window: &mut Option<UsageWindow>) {
    if let Some(window) = window.as_mut() {
        if window.reset_at.is_some_and(|timestamp| timestamp <= 0) {
            window.reset_at = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bottleneck_picks_lowest_remaining_and_ignores_unlimited() {
        let mut snapshot = ProviderSnapshot::empty_for(
            ProviderId::Codex,
            SnapshotSource::AppServer,
            SnapshotStatus::Ok,
        );
        snapshot.primary_window = Some(UsageWindow {
            name: "5h".to_string(),
            used_percent: Some(25.0),
            remaining_percent: Some(75.0),
            reset_at: Some(1_700_000_000),
            window_duration_seconds: Some(18_000),
        });
        snapshot.secondary_window = Some(UsageWindow {
            name: "weekly".to_string(),
            used_percent: Some(40.0),
            remaining_percent: Some(60.0),
            reset_at: Some(1_700_100_000),
            window_duration_seconds: Some(604_800),
        });
        assert_eq!(snapshot.bottleneck_remaining(), Some(60.0));

        snapshot.primary_window = None;
        snapshot.normalize();
        assert!(snapshot.primary_window_unlimited);
        assert_eq!(snapshot.bottleneck_remaining(), Some(60.0));
    }

    #[test]
    fn non_positive_reset_timestamp_is_normalized_to_none() {
        let mut snapshot = ProviderSnapshot::empty_for(
            ProviderId::Antigravity,
            SnapshotSource::AgyCli,
            SnapshotStatus::Ok,
        );
        snapshot.primary_window = Some(UsageWindow {
            name: "5h".to_string(),
            used_percent: Some(0.0),
            remaining_percent: Some(100.0),
            reset_at: Some(0),
            window_duration_seconds: Some(18_000),
        });
        snapshot.normalize();
        assert!(!snapshot.primary_window_unlimited);
        assert_eq!(snapshot.primary_window.unwrap().reset_at, None);
    }

    #[test]
    fn plan_names_and_legacy_gemini_id_normalize_properly() {
        assert_eq!(format_plan_name("plus"), "Plus");
        assert_eq!(format_plan_name("g1-pro-tier"), "Pro");
        assert_eq!(format_plan_name("Google AI Ultra"), "Ultra");
        assert_eq!(format_plan_name("free-tier"), "Free");

        let legacy: ProviderId = serde_json::from_str("\"gemini\"").unwrap();
        assert_eq!(legacy, ProviderId::Antigravity);
        assert_eq!(serde_json::to_string(&legacy).unwrap(), "\"antigravity\"");
    }

    #[test]
    fn remaining_level_thresholds_match_design_spec() {
        assert_eq!(
            RemainingLevel::from_remaining(None),
            RemainingLevel::Unknown
        );
        assert_eq!(
            RemainingLevel::from_remaining(Some(5.0)),
            RemainingLevel::Empty
        );
        assert_eq!(
            RemainingLevel::from_remaining(Some(15.0)),
            RemainingLevel::Critical
        );
        assert_eq!(
            RemainingLevel::from_remaining(Some(16.0)),
            RemainingLevel::Low
        );
        assert_eq!(
            RemainingLevel::from_remaining(Some(80.0)),
            RemainingLevel::Full
        );
    }
}
