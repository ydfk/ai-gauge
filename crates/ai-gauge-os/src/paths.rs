use std::path::PathBuf;

use crate::{EnvSnapshot, TargetOs};

/// 应用各平台标准配置、状态与日志目录
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub state_dir: PathBuf,
    pub log_dir: PathBuf,
}

impl AppPaths {
    /// 解析当前运行操作系统的标准路径
    pub fn resolve() -> Self {
        Self::resolve_for_os(TargetOs::current(), &EnvSnapshot::from_env())
    }

    /// 供测试使用的固定目录构造器
    pub fn fixed(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            config_dir: root.clone(),
            state_dir: root.clone(),
            log_dir: root,
        }
    }

    /// 纯函数：按目标操作系统与环境变量快照解析标准目录
    pub fn resolve_for_os(os: TargetOs, env: &EnvSnapshot) -> Self {
        match os {
            TargetOs::Windows => {
                let base = env
                    .app_data
                    .clone()
                    .or_else(|| env.home.as_ref().map(|home| home.join("AppData/Roaming")))
                    .unwrap_or_else(|| PathBuf::from("."));
                let root = base.join("AIGauge");
                Self {
                    config_dir: root.clone(),
                    state_dir: root.clone(),
                    log_dir: root,
                }
            }
            TargetOs::MacOs => {
                let base = env
                    .home
                    .as_ref()
                    .map(|home| home.join("Library/Application Support"))
                    .unwrap_or_else(|| PathBuf::from("."));
                let root = base.join("AI Gauge");
                Self {
                    config_dir: root.clone(),
                    state_dir: root.clone(),
                    log_dir: root,
                }
            }
            TargetOs::Linux => {
                let home = env.home.clone().unwrap_or_else(|| PathBuf::from("."));
                let config_base = env
                    .xdg_config_home
                    .clone()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or_else(|| home.join(".config"));
                let state_base = env
                    .xdg_state_home
                    .clone()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or_else(|| home.join(".local/state"));
                let config_dir = config_base.join("ai-gauge");
                let state_dir = state_base.join("ai-gauge");
                Self {
                    config_dir,
                    state_dir: state_dir.clone(),
                    log_dir: state_dir,
                }
            }
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.json")
    }

    pub fn state_file(&self) -> PathBuf {
        self.state_dir.join("state.json")
    }

    pub fn update_log_file(&self) -> PathBuf {
        self.log_dir.join("update.log")
    }
}

/// 解析本机 Codex `auth.json` 路径
pub fn resolve_codex_auth_path() -> PathBuf {
    resolve_codex_auth_path_from(
        std::env::var_os("CODEX_HOME").map(PathBuf::from),
        dirs::home_dir(),
    )
}

pub fn resolve_codex_auth_path_from(codex_home: Option<PathBuf>, home: Option<PathBuf>) -> PathBuf {
    codex_home
        .filter(|path| !path.as_os_str().is_empty())
        .map(|path| path.join("auth.json"))
        .unwrap_or_else(|| {
            home.unwrap_or_else(|| PathBuf::from("."))
                .join(".codex/auth.json")
        })
}

/// 解析本机 Antigravity / Gemini `oauth_creds.json` 路径
pub fn resolve_gemini_oauth_path() -> PathBuf {
    resolve_gemini_oauth_path_from(
        std::env::var_os("GEMINI_CLI_HOME").map(PathBuf::from),
        dirs::home_dir(),
    )
}

pub fn resolve_gemini_oauth_path_from(
    gemini_home: Option<PathBuf>,
    home: Option<PathBuf>,
) -> PathBuf {
    gemini_home
        .filter(|path| !path.as_os_str().is_empty())
        .map(|path| path.join("oauth_creds.json"))
        .unwrap_or_else(|| {
            home.unwrap_or_else(|| PathBuf::from("."))
                .join(".gemini/oauth_creds.json")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_platform_standard_directories() {
        let win = AppPaths::resolve_for_os(
            TargetOs::Windows,
            &EnvSnapshot {
                app_data: Some(PathBuf::from("C:/Users/demo/AppData/Roaming")),
                ..Default::default()
            },
        );
        assert_eq!(
            win.config_file(),
            PathBuf::from("C:/Users/demo/AppData/Roaming/AIGauge/config.json")
        );

        let mac = AppPaths::resolve_for_os(
            TargetOs::MacOs,
            &EnvSnapshot {
                home: Some(PathBuf::from("/Users/demo")),
                ..Default::default()
            },
        );
        assert_eq!(
            mac.config_file(),
            PathBuf::from("/Users/demo/Library/Application Support/AI Gauge/config.json")
        );

        let linux = AppPaths::resolve_for_os(
            TargetOs::Linux,
            &EnvSnapshot {
                home: Some(PathBuf::from("/home/demo")),
                ..Default::default()
            },
        );
        assert_eq!(
            linux.config_file(),
            PathBuf::from("/home/demo/.config/ai-gauge/config.json")
        );
        assert_eq!(
            linux.state_file(),
            PathBuf::from("/home/demo/.local/state/ai-gauge/state.json")
        );
    }

    #[test]
    fn resolves_credential_paths_with_env_overrides() {
        assert_eq!(
            resolve_codex_auth_path_from(
                Some(PathBuf::from("/custom/codex")),
                Some(PathBuf::from("/home/demo")),
            ),
            PathBuf::from("/custom/codex/auth.json")
        );
        assert_eq!(
            resolve_gemini_oauth_path_from(
                Some(PathBuf::from("/custom/gemini")),
                Some(PathBuf::from("/home/demo")),
            ),
            PathBuf::from("/custom/gemini/oauth_creds.json")
        );
    }
}
