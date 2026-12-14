pub mod autostart;
pub mod cli_resolver;
pub mod login_launcher;
pub mod paths;
pub mod process;

use std::path::PathBuf;

/// 支持的目标操作系统枚举（用于跨平台纯函数逻辑与三端单元测试）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    Windows,
    MacOs,
    Linux,
}

impl TargetOs {
    /// 获取当前编译目标对应的操作系统
    pub fn current() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            Self::Linux
        }
    }
}

/// 可注入的环境变量快照，便于在任意主机上模拟多平台路径解析测试
#[derive(Debug, Clone, Default)]
pub struct EnvSnapshot {
    pub home: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
    pub xdg_config_home: Option<PathBuf>,
    pub xdg_state_home: Option<PathBuf>,
    pub path_var: Option<String>,
}

impl EnvSnapshot {
    /// 从当前进程真实环境读取快照
    pub fn from_env() -> Self {
        Self {
            home: dirs::home_dir(),
            app_data: std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .or_else(dirs::data_dir),
            local_app_data: std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
            xdg_config_home: std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
            xdg_state_home: std::env::var_os("XDG_STATE_HOME").map(PathBuf::from),
            path_var: std::env::var("PATH").ok(),
        }
    }
}
