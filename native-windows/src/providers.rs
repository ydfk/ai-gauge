use std::process::{Command, Stdio};

use crate::{
    codex,
    config::AppConfig,
    gemini,
    model::{ProviderId, ProviderSnapshot},
};

pub fn refresh_provider(provider: ProviderId, config: &AppConfig) -> ProviderSnapshot {
    match provider {
        ProviderId::Codex => codex::refresh_snapshot(&config.providers.codex),
        ProviderId::Antigravity => gemini::refresh_snapshot(&config.providers.antigravity),
    }
}

pub fn open_provider_login(provider: ProviderId, config: &AppConfig) -> &'static str {
    match provider {
        ProviderId::Codex => {
            let mut process = Command::new(&config.providers.codex.command);
            process
                .arg("login")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                process.creation_flags(0x0800_0000);
            }
            if process.spawn().is_ok() {
                "已打开 Codex 登录"
            } else {
                "无法打开 Codex 登录"
            }
        }
        ProviderId::Antigravity => {
            let executable =
                gemini::agy_cli::resolve_executable(&config.providers.antigravity.command)
                    .unwrap_or_else(|| config.providers.antigravity.command.clone());
            let spawned = {
                #[cfg(windows)]
                {
                    Command::new("cmd")
                        .args(["/C", "start", "", &executable])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .is_ok()
                }
                #[cfg(not(windows))]
                {
                    Command::new(&executable).spawn().is_ok()
                }
            };
            if spawned {
                "已打开 Antigravity (agy) 登录"
            } else {
                "无法打开 agy 登录，请在终端运行 agy"
            }
        }
    }
}
