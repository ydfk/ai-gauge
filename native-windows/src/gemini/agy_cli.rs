use std::{
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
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
    for candidate in agy_command_candidates(command) {
        match run_agy_usage(&candidate) {
            Ok((stdout, stderr, success)) => {
                if let Some(value) = extract_json(&stdout) {
                    let snapshot = parser::parse_quota_summary(&value, SnapshotSource::AgyCli);
                    if snapshot.has_usage() {
                        return Ok(snapshot);
                    }
                }
                if indicates_not_logged_in(&stdout, &stderr) {
                    return Err(AgyCliError::NotLoggedIn);
                }
                if !success {
                    last_error = AgyCliError::RequestFailed;
                    continue;
                }
                last_error = AgyCliError::RequestFailed;
            }
            Err(AgyCliError::CommandNotFound) => {
                continue;
            }
            Err(error) => return Err(error),
        }
    }
    Err(last_error)
}

pub fn resolve_executable(command: &str) -> Option<String> {
    let trimmed = command.trim();
    if trimmed != "agy" && trimmed != "agy.exe" {
        return Some(trimmed.to_string());
    }
    agy_command_candidates(trimmed).into_iter().next()
}

pub fn agy_command_candidates(command: &str) -> Vec<String> {
    let trimmed = command.trim();
    if trimmed != "agy" && trimmed != "agy.exe" && !trimmed.is_empty() {
        return vec![trimmed.to_string()];
    }

    let mut candidates = Vec::new();
    if let Some(home) = dirs::home_dir() {
        let path = home.join(".gemini/bin/agy.exe");
        if path.exists() {
            candidates.push(path.to_string_lossy().to_string());
        }
    }
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        let root = PathBuf::from(local_app_data);
        for path in [
            root.join("agy/bin/agy.exe"),
            root.join("Programs/Antigravity/bin/agy.exe"),
        ] {
            if path.exists() {
                candidates.push(path.to_string_lossy().to_string());
            }
        }
    }
    candidates.push(if trimmed.is_empty() {
        "agy".to_string()
    } else {
        trimmed.to_string()
    });
    candidates
}

fn run_agy_usage(executable: &str) -> Result<(String, String, bool), AgyCliError> {
    let mut command = Command::new(executable);
    command
        .args(["usage", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }

    let mut child = command.spawn().map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => {
            AgyCliError::CommandNotFound
        }
        _ => AgyCliError::RequestFailed,
    })?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let stdout = read_pipe(stdout_pipe);
        let stderr = read_pipe(stderr_pipe);
        let status = child.wait().ok().is_some_and(|exit| exit.success());
        let _ = sender.send((stdout, stderr, status));
    });

    match receiver.recv_timeout(Duration::from_secs(8)) {
        Ok(output) => Ok(output),
        Err(_) => Err(AgyCliError::RequestFailed),
    }
}

fn read_pipe<R: Read>(pipe: Option<R>) -> String {
    let Some(pipe) = pipe else {
        return String::new();
    };
    let mut buf = Vec::new();
    let _ = pipe.take(512 * 1024).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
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
