use std::time::Duration;

use ai_gauge_os::{
    cli_resolver,
    process::{run_command_with_timeout, ProcessError},
};
use serde_json::Value;

use crate::model::{ProviderSnapshot, SnapshotSource};

use super::parser;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgyCliError {
    CommandNotFound,
    NotLoggedIn,
    RequestFailed,
}

pub fn read_snapshot(command: &str) -> Result<ProviderSnapshot, AgyCliError> {
    let mut last_error = AgyCliError::CommandNotFound;
    for candidate in cli_resolver::agy_command_candidates(command) {
        match run_command_with_timeout(&candidate, &["usage", "--json"], Duration::from_secs(20)) {
            Ok(output) => {
                if let Some(value) = extract_json(&output.stdout) {
                    let snapshot = parser::parse_quota_summary(&value, SnapshotSource::AgyCli);
                    if snapshot.has_usage() {
                        return Ok(snapshot);
                    }
                }
                if indicates_not_logged_in(&output.stdout, &output.stderr) {
                    return Err(AgyCliError::NotLoggedIn);
                }
                last_error = AgyCliError::RequestFailed;
            }
            Err(ProcessError::NotFound) => continue,
            Err(ProcessError::Timeout | ProcessError::Failed) => {
                return Err(AgyCliError::RequestFailed);
            }
        }
    }
    Err(last_error)
}

fn extract_json(text: &str) -> Option<Value> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        return Some(value);
    }
    let start = trimmed.find('{')?;
    serde_json::from_str::<Value>(&trimmed[start..]).ok()
}

fn indicates_not_logged_in(stdout: &str, stderr: &str) -> bool {
    let combined = format!("{stdout}\n{stderr}").to_ascii_lowercase();
    [
        "not logged in",
        "not signed in",
        "sign in",
        "unauthenticated",
        "login",
        "api key",
    ]
    .iter()
    .any(|pattern| combined.contains(pattern))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_never_include_raw_output_or_credentials() {
        for error in [
            AgyCliError::CommandNotFound,
            AgyCliError::NotLoggedIn,
            AgyCliError::RequestFailed,
        ] {
            let text = format!("{error:?}");
            assert!(!text.contains("token"));
            assert!(!text.contains("Authorization"));
        }
    }

    #[test]
    fn extracts_json_with_leading_log_lines() {
        let value = extract_json("info: checking\n{\"groups\":[]}").unwrap();
        assert!(value.get("groups").is_some());
    }
}
