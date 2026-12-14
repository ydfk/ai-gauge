pub mod agy_cli;
mod parser;

use ai_gauge_os::login_launcher;

use crate::{
    config::ProviderItemConfig,
    model::{ProviderId, ProviderSnapshot, SnapshotSource, SnapshotStatus},
    providers::{ProviderDescriptor, QuotaProvider},
};

use agy_cli::AgyCliError;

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
            fallback_source_label: "AGY CLI",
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
    let mut snapshot = match agy_cli::read_snapshot(&config.command) {
        Ok(snapshot) if snapshot.has_usage() => snapshot,
        Ok(_) | Err(AgyCliError::RequestFailed) => ProviderSnapshot::empty_for(
            ProviderId::Antigravity,
            SnapshotSource::AgyCli,
            SnapshotStatus::RequestFailed,
        ),
        Err(AgyCliError::NotLoggedIn) => ProviderSnapshot::empty_for(
            ProviderId::Antigravity,
            SnapshotSource::AgyCli,
            SnapshotStatus::NotLoggedIn,
        ),
        Err(AgyCliError::CommandNotFound) => ProviderSnapshot::empty_for(
            ProviderId::Antigravity,
            SnapshotSource::AgyCli,
            SnapshotStatus::NotInstalled,
        ),
    };
    snapshot.provider = ProviderId::Antigravity;
    snapshot.normalize();
    snapshot
}
