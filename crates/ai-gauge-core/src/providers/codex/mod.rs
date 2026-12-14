mod app_server;
pub mod auth_json;
pub mod parser;
mod protocol;

use ai_gauge_os::login_launcher;
use serde_json::Value;

use crate::{
    config::ProviderItemConfig,
    model::{ProviderId, ProviderSnapshot, SnapshotSource, SourcePreference},
    providers::{ProviderDescriptor, QuotaProvider},
};

use app_server::CodexAppServer;

#[derive(Default)]
pub struct CodexProvider;

impl QuotaProvider for CodexProvider {
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            id: ProviderId::Codex,
            display_name: "Codex",
            short_symbol: "◎",
            default_command: "codex",
            primary_source_label: "App Server",
            fallback_source_label: "AuthJson API",
        }
    }

    fn collect_snapshot(&self, config: &ProviderItemConfig) -> ProviderSnapshot {
        refresh_snapshot(config)
    }

    fn launch_login(&self, config: &ProviderItemConfig) -> &'static str {
        login_launcher::launch_codex_login(&config.command)
    }
}

pub fn refresh_snapshot(config: &ProviderItemConfig) -> ProviderSnapshot {
    let mut snapshot = match config.preferred_source {
        SourcePreference::Primary => read_app_server(config)
            .filter(ProviderSnapshot::has_usage)
            .unwrap_or_else(read_auth_snapshot),
        SourcePreference::Fallback => {
            let api = read_auth_snapshot();
            if api.has_usage() {
                api
            } else {
                read_app_server(config)
                    .filter(ProviderSnapshot::has_usage)
                    .unwrap_or(api)
            }
        }
    };

    if snapshot.credits.is_none() {
        snapshot.credits = auth_json::read_credits().ok().flatten();
    }
    snapshot.provider = ProviderId::Codex;
    snapshot.normalize();
    snapshot
}

fn read_app_server(config: &ProviderItemConfig) -> Option<ProviderSnapshot> {
    let mut server = CodexAppServer::start(&config.command).ok()?;
    server.initialize().ok()?;
    let account = server.request("account/read").ok();
    let rate_limits = server.request("account/rateLimits/read").ok()?;
    Some(build_app_server_snapshot(account.as_ref(), &rate_limits))
}

fn build_app_server_snapshot(account: Option<&Value>, rate_limits: &Value) -> ProviderSnapshot {
    parser::parse_app_server_snapshot(account, rate_limits)
}

fn read_auth_snapshot() -> ProviderSnapshot {
    match auth_json::read_snapshot() {
        Err(error) => {
            ProviderSnapshot::empty_for(ProviderId::Codex, SnapshotSource::AuthJson, error.status())
        }
        Ok(snapshot) => snapshot,
    }
}

#[cfg(test)]
mod tests {
    use crate::model::{SnapshotStatus, UsageWindow};

    use super::*;

    #[test]
    fn successful_week_only_snapshot_marks_five_hour_unlimited() {
        let mut snapshot = ProviderSnapshot::empty_for(
            ProviderId::Codex,
            SnapshotSource::AppServer,
            SnapshotStatus::Ok,
        );
        snapshot.secondary_window = Some(UsageWindow {
            name: "weekly".to_string(),
            used_percent: Some(10.0),
            remaining_percent: Some(90.0),
            reset_at: None,
            window_duration_seconds: Some(604_800),
        });
        snapshot.normalize();
        assert!(snapshot.primary_window_unlimited);
    }
}
