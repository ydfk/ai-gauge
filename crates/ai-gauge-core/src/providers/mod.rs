pub mod antigravity;
pub mod codex;

use crate::{
    config::{AppConfig, ProviderItemConfig},
    model::{ProviderId, ProviderSnapshot, SourcePreference},
};

/// 平台静态元数据
#[derive(Debug, Clone, Copy)]
pub struct ProviderDescriptor {
    pub id: ProviderId,
    pub display_name: &'static str,
    pub short_symbol: &'static str,
    pub default_command: &'static str,
    pub primary_source_label: &'static str,
    pub fallback_source_label: &'static str,
}

/// 所有 AI 配额监控平台实现的统一契约
pub trait QuotaProvider: Send + Sync {
    fn descriptor(&self) -> ProviderDescriptor;
    fn collect_snapshot(&self, config: &ProviderItemConfig) -> ProviderSnapshot;
    fn launch_login(&self, config: &ProviderItemConfig) -> &'static str;
}

/// 平台插件注册表（当前内置 Codex 与 Antigravity，后续扩展平台在此统一注册）
#[derive(Default)]
pub struct ProviderRegistry {
    codex: codex::CodexProvider,
    antigravity: antigravity::AntigravityProvider,
}

impl ProviderRegistry {
    pub fn builtin() -> Self {
        Self::default()
    }

    pub fn get(&self, provider: ProviderId) -> &dyn QuotaProvider {
        match provider {
            ProviderId::Codex => &self.codex,
            ProviderId::Antigravity => &self.antigravity,
        }
    }

    pub fn descriptors(&self) -> Vec<ProviderDescriptor> {
        ProviderId::ALL
            .into_iter()
            .map(|id| self.get(id).descriptor())
            .collect()
    }

    pub fn refresh_provider(&self, provider: ProviderId, config: &AppConfig) -> ProviderSnapshot {
        self.get(provider)
            .collect_snapshot(config.provider_config(provider))
    }

    pub fn launch_login(&self, provider: ProviderId, config: &AppConfig) -> &'static str {
        self.get(provider)
            .launch_login(config.provider_config(provider))
    }

    pub fn source_preference_label(provider: ProviderId, pref: SourcePreference) -> &'static str {
        let registry = Self::builtin();
        let desc = registry.get(provider).descriptor();
        match pref {
            SourcePreference::Primary => desc.primary_source_label,
            SourcePreference::Fallback => desc.fallback_source_label,
        }
    }
}
