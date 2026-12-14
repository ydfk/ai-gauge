pub mod agy_cli;
mod oauth_api;
mod parser;

use ai_gauge_os::login_launcher;

use crate::{
    config::ProviderItemConfig,
    model::{ProviderId, ProviderSnapshot, SnapshotSource, SnapshotStatus, SourcePreference},
    providers::{ProviderDescriptor, QuotaProvider},
};

use agy_cli::AgyCliError;
use oauth_api::OAuthApiError;

#[derive(Default)]
pub struct AntigravityProvider;

impl QuotaProvider for AntigravityProvider {
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            id: ProviderId::Antigravity,
            display_name: "Antigravity",
            short_symbol: "✦",
            default_command: "agy",
            primary_source_label: "AGY CLI",
            fallback_source_label: "OAuth API",
        }
    }

    fn collect_snapshot(&self, config: &ProviderItemConfig) -> ProviderSnapshot {
        refresh_snapshot(config)
    }

    fn launch_login(&self, config: &ProviderItemConfig) -> &'static str {
        login_launcher::launch_antigravity_login(&config.command)
    }
}

pub fn refresh_snapshot(config: &ProviderItemConfig) -> ProviderSnapshot {
    let mut snapshot = match config.preferred_source {
        SourcePreference::Primary => match agy_cli::read_snapshot(&config.command) {
            Ok(snapshot) if snapshot.has_usage() => snapshot,
            Ok(_) => fallback_oauth(SnapshotStatus::RequestFailed),
            Err(AgyCliError::NotLoggedIn) => fallback_oauth(SnapshotStatus::NotLoggedIn),
            Err(AgyCliError::CommandNotFound) => fallback_oauth(SnapshotStatus::NotInstalled),
            Err(AgyCliError::RequestFailed) => fallback_oauth(SnapshotStatus::RequestFailed),
        },
        SourcePreference::Fallback => match oauth_api::read_snapshot() {
            Ok(snapshot) if snapshot.has_usage() => snapshot,
            Ok(_) => fallback_cli(&config.command, SnapshotStatus::RequestFailed),
            Err(error) => fallback_cli(&config.command, error.status()),
        },
    };
    if snapshot.has_usage() && snapshot.plan_type.is_none() {
        snapshot.plan_type = oauth_api::read_plan_tier();
    }
    snapshot.provider = ProviderId::Antigravity;
    snapshot.normalize();
    snapshot
}

fn fallback_oauth(cli_status: SnapshotStatus) -> ProviderSnapshot {
    match oauth_api::read_snapshot() {
        Ok(snapshot) if snapshot.has_usage() => snapshot,
        Ok(_) => ProviderSnapshot::empty_for(
            ProviderId::Antigravity,
            SnapshotSource::OAuthApi,
            SnapshotStatus::RequestFailed,
        ),
        Err(OAuthApiError::NotFound) => {
            ProviderSnapshot::empty_for(ProviderId::Antigravity, SnapshotSource::AgyCli, cli_status)
        }
        Err(error) => ProviderSnapshot::empty_for(
            ProviderId::Antigravity,
            SnapshotSource::OAuthApi,
            error.status(),
        ),
    }
}

fn fallback_cli(command: &str, api_status: SnapshotStatus) -> ProviderSnapshot {
    match agy_cli::read_snapshot(command) {
        Ok(snapshot) if snapshot.has_usage() => snapshot,
        Ok(_) => ProviderSnapshot::empty_for(
            ProviderId::Antigravity,
            SnapshotSource::AgyCli,
            SnapshotStatus::RequestFailed,
        ),
        Err(AgyCliError::CommandNotFound) => ProviderSnapshot::empty_for(
            ProviderId::Antigravity,
            SnapshotSource::OAuthApi,
            api_status,
        ),
        Err(AgyCliError::NotLoggedIn) => ProviderSnapshot::empty_for(
            ProviderId::Antigravity,
            SnapshotSource::AgyCli,
            SnapshotStatus::NotLoggedIn,
        ),
        Err(AgyCliError::RequestFailed) => ProviderSnapshot::empty_for(
            ProviderId::Antigravity,
            SnapshotSource::AgyCli,
            SnapshotStatus::RequestFailed,
        ),
    }
}
