pub mod agy_cli;
mod oauth_api;
mod parser;

use crate::{
    config::AntigravityProviderConfig,
    model::{ProviderId, ProviderSnapshot, SnapshotSource, SnapshotStatus},
};

use agy_cli::AgyCliError;
use oauth_api::OAuthApiError;

pub fn refresh_snapshot(config: &AntigravityProviderConfig) -> ProviderSnapshot {
    let mut snapshot = match config.preferred_source {
        crate::config::GeminiSourcePreference::Cli => match agy_cli::read_snapshot(&config.command)
        {
            Ok(snapshot) if snapshot.has_usage() => snapshot,
            Ok(_) => fallback_oauth(SnapshotStatus::RequestFailed),
            Err(AgyCliError::NotLoggedIn) => fallback_oauth(SnapshotStatus::NotLoggedIn),
            Err(AgyCliError::CommandNotFound) => fallback_oauth(SnapshotStatus::NotInstalled),
            Err(AgyCliError::RequestFailed) => fallback_oauth(SnapshotStatus::RequestFailed),
        },
        crate::config::GeminiSourcePreference::Api => match oauth_api::read_snapshot() {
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
