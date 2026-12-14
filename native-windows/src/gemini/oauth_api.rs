use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use reqwest::{
    blocking::Client,
    header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE},
    StatusCode,
};
use serde_json::{json, Value};

use crate::model::{format_plan_name, ProviderSnapshot, SnapshotSource, SnapshotStatus};

use super::parser;

const QUOTA_SUMMARY_URL: &str =
    "https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary";
const LOAD_CODE_ASSIST_URL: &str = "https://cloudcode-pa.googleapis.com/v1internal:loadCodeAssist";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OAuthApiError {
    NotFound,
    NotLoggedIn,
    InvalidAuth,
    RequestFailed,
}

impl OAuthApiError {
    pub fn status(self) -> SnapshotStatus {
        match self {
            Self::NotFound => SnapshotStatus::NotInstalled,
            Self::NotLoggedIn => SnapshotStatus::NotLoggedIn,
            Self::InvalidAuth => SnapshotStatus::InvalidAuth,
            Self::RequestFailed => SnapshotStatus::RequestFailed,
        }
    }
}

struct OAuthCreds {
    access_token: String,
    expiry_epoch_seconds: Option<i64>,
}

pub fn read_snapshot() -> Result<ProviderSnapshot, OAuthApiError> {
    let creds = read_valid_creds()?;
    let client = build_client(8)?;
    let headers = build_headers(&creds.access_token)?;

    let response = client
        .post(QUOTA_SUMMARY_URL)
        .headers(headers)
        .json(&json!({}))
        .send()
        .map_err(|_| OAuthApiError::RequestFailed)?;

    if matches!(
        response.status(),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
    ) {
        return Err(OAuthApiError::InvalidAuth);
    }
    if !response.status().is_success() {
        return Err(OAuthApiError::RequestFailed);
    }

    let value = response
        .json::<Value>()
        .map_err(|_| OAuthApiError::RequestFailed)?;
    let mut snapshot = parser::parse_quota_summary(&value, SnapshotSource::OAuthApi);
    if snapshot.plan_type.is_none() {
        snapshot.plan_type = fetch_plan_tier_with(&client, &creds.access_token);
    }
    Ok(snapshot)
}

pub fn read_plan_tier() -> Option<String> {
    let creds = read_valid_creds().ok()?;
    let client = build_client(5).ok()?;
    fetch_plan_tier_with(&client, &creds.access_token)
}

fn fetch_plan_tier_with(client: &Client, access_token: &str) -> Option<String> {
    let headers = build_headers(access_token).ok()?;
    let response = client
        .post(LOAD_CODE_ASSIST_URL)
        .headers(headers)
        .json(&json!({
            "metadata": {
                "ideType": "IDE_UNSPECIFIED",
                "platform": "PLATFORM_UNSPECIFIED",
                "pluginType": "GEMINI"
            }
        }))
        .send()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let value = response.json::<Value>().ok()?;
    parse_plan_tier(&value)
}

pub fn parse_plan_tier(value: &Value) -> Option<String> {
    let root = value.get("result").unwrap_or(value);
    for key in ["paidTier", "paid_tier", "currentTier", "current_tier"] {
        if let Some(tier) = root.get(key) {
            for field in ["name", "id", "tierId", "displayName"] {
                if let Some(raw) = tier.get(field).and_then(Value::as_str) {
                    let formatted = format_plan_name(raw);
                    if !formatted.is_empty() {
                        return Some(formatted);
                    }
                }
            }
        }
    }
    for field in ["tier", "planType", "plan_type", "subscriptionTier"] {
        if let Some(raw) = root.get(field).and_then(Value::as_str) {
            let formatted = format_plan_name(raw);
            if !formatted.is_empty() {
                return Some(formatted);
            }
        }
    }
    None
}

fn read_valid_creds() -> Result<OAuthCreds, OAuthApiError> {
    let path = resolve_oauth_path();
    let creds = read_oauth_creds(&path)?;
    if let Some(expiry) = creds.expiry_epoch_seconds {
        if expiry <= chrono::Utc::now().timestamp() {
            return Err(OAuthApiError::InvalidAuth);
        }
    }
    Ok(creds)
}

fn build_client(timeout_secs: u64) -> Result<Client, OAuthApiError> {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|_| OAuthApiError::RequestFailed)
}

fn build_headers(access_token: &str) -> Result<HeaderMap, OAuthApiError> {
    let mut headers = HeaderMap::new();
    let auth_value = HeaderValue::from_str(&format!("Bearer {access_token}"))
        .map_err(|_| OAuthApiError::InvalidAuth)?;
    headers.insert(AUTHORIZATION, auth_value);
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    Ok(headers)
}

fn resolve_oauth_path() -> PathBuf {
    resolve_oauth_path_from(
        std::env::var_os("GEMINI_CLI_HOME").map(PathBuf::from),
        dirs::home_dir(),
    )
}

fn resolve_oauth_path_from(gemini_home: Option<PathBuf>, home: Option<PathBuf>) -> PathBuf {
    gemini_home
        .map(|path| path.join("oauth_creds.json"))
        .unwrap_or_else(|| {
            home.unwrap_or_else(|| PathBuf::from("."))
                .join(".gemini/oauth_creds.json")
        })
}

fn read_oauth_creds(path: &Path) -> Result<OAuthCreds, OAuthApiError> {
    if !path.exists() {
        return Err(OAuthApiError::NotFound);
    }
    let content = fs::read_to_string(path).map_err(|_| OAuthApiError::NotLoggedIn)?;
    let value: Value = serde_json::from_str(&content).map_err(|_| OAuthApiError::NotLoggedIn)?;
    let access_token = ["access_token", "accessToken"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(ToString::to_string)
        .ok_or(OAuthApiError::NotLoggedIn)?;

    let expiry = ["expiry_date", "expiryDate"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_i64))
        .map(|raw| {
            if raw > 10_000_000_000 {
                raw / 1000
            } else {
                raw
            }
        });

    Ok(OAuthCreds {
        access_token,
        expiry_epoch_seconds: expiry,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gemini_home_overrides_default_oauth_path() {
        let path = resolve_oauth_path_from(
            Some(PathBuf::from("X:/GeminiHome")),
            Some(PathBuf::from("X:/Users/me")),
        );
        assert_eq!(path, PathBuf::from("X:/GeminiHome/oauth_creds.json"));
    }

    #[test]
    fn parses_paid_tier_before_current_tier() {
        let value = json!({
            "currentTier": { "id": "free-tier", "name": "Free" },
            "paidTier": { "id": "g1-pro-tier", "name": "Google AI Pro" }
        });
        assert_eq!(parse_plan_tier(&value).as_deref(), Some("Pro"));

        let ultra = json!({ "paidTier": { "id": "g1-ultra-tier" } });
        assert_eq!(parse_plan_tier(&ultra).as_deref(), Some("Ultra"));

        let plus = json!({ "currentTier": { "id": "g1-plus-tier" } });
        assert_eq!(parse_plan_tier(&plus).as_deref(), Some("Plus"));

        let free = json!({ "currentTier": { "id": "free-tier" } });
        assert_eq!(parse_plan_tier(&free).as_deref(), Some("Free"));
    }

    #[test]
    fn errors_never_include_credentials() {
        for error in [
            OAuthApiError::NotFound,
            OAuthApiError::NotLoggedIn,
            OAuthApiError::InvalidAuth,
            OAuthApiError::RequestFailed,
        ] {
            let text = format!("{error:?}");
            assert!(!text.contains("access_token"));
            assert!(!text.contains("Authorization"));
        }
    }
}
