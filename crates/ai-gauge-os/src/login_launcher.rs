use std::process::{Command, Stdio};

use crate::{cli_resolver, process::configure_background_command};

/// 拉起本机 Codex 登录流程
pub fn launch_codex_login(configured_command: &str) -> &'static str {
    let executable = cli_resolver::codex_command_candidates(configured_command)
        .into_iter()
        .next()
        .unwrap_or_else(|| configured_command.to_string());

    let mut process = Command::new(&executable);
    process.arg("login");
    configure_background_command(&mut process);
    process.stdout(Stdio::null()).stderr(Stdio::null());

    if process.spawn().is_ok() {
        "已打开 Codex 登录"
    } else {
        "无法打开 Codex 登录"
    }
}

/// 拉起本机 Antigravity (`agy`) 登录引导
pub fn launch_antigravity_login(configured_command: &str) -> &'static str {
    let executable = cli_resolver::resolve_agy_executable(configured_command)
        .unwrap_or_else(|| configured_command.to_string());

    #[cfg(target_os = "windows")]
    let spawned = Command::new("cmd")
        .args(["/C", "start", "", &executable])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok();

    #[cfg(target_os = "macos")]
    let spawned = Command::new("/usr/bin/open")
        .args(["-a", "Terminal", &executable])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok();

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let spawned = Command::new(&executable)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok();

    if spawned {
        "已打开 Antigravity (agy) 登录"
    } else {
        "无法打开 agy 登录，请在终端运行 agy"
    }
}
