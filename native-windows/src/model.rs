use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderId {
    Codex,
    #[serde(rename = "antigravity", alias = "gemini")]
    Antigravity,
}

impl Default for ProviderId {
    fn default() -> Self {
        Self::Codex
    }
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

    pub fn from_id(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "codex" => Some(Self::Codex),
            "antigravity" | "gemini" => Some(Self::Antigravity),
            _ => None,
        }
    }
}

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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
    pub name: String,
    pub used_percent: Option<f64>,
    pub remaining_percent: Option<f64>,
    pub reset_at: Option<i64>,
    pub window_duration_seconds: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct UsageCredits {
    pub available_count: Option<i64>,
    pub reset_at: Option<i64>,
    pub items: Vec<ResetCreditItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ResetCreditItem {
    pub status: Option<String>,
    pub title: Option<String>,
    pub granted_at: Option<String>,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtraDetailItem {
    pub title: String,
    pub subtitle: String,
    pub status: String,
    pub available: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SnapshotSource {
    AuthJson,
    AppServer,
    AgyCli,
    #[serde(rename = "oauth-api")]
    OAuthApi,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotStatus {
    Ok,
    NotInstalled,
    NotLoggedIn,
    InvalidAuth,
    RequestFailed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

pub type CodexUsageSnapshot = ProviderSnapshot;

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
            updated_at: chrono::Local::now().timestamp(),
        }
    }

    pub fn empty(source: SnapshotSource, status: SnapshotStatus) -> Self {
        Self::empty_for(ProviderId::Codex, source, status)
    }

    pub fn normalize(&mut self) {
        self.updated_at = chrono::Local::now().timestamp();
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
    fn plan_names_are_normalized_and_legacy_gemini_id_deserializes() {
        assert_eq!(format_plan_name("plus"), "Plus");
        assert_eq!(format_plan_name("g1-pro-tier"), "Pro");
        assert_eq!(format_plan_name("Google AI Ultra"), "Ultra");
        assert_eq!(format_plan_name("free-tier"), "Free");

        let legacy: ProviderId = serde_json::from_str("\"gemini\"").unwrap();
        assert_eq!(legacy, ProviderId::Antigravity);
        assert_eq!(serde_json::to_string(&legacy).unwrap(), "\"antigravity\"");
    }
}
