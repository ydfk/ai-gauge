use std::{collections::HashSet, path::PathBuf};

use crate::{EnvSnapshot, TargetOs};

/// 获取 Codex CLI 在当前系统下的可执行候选列表
pub fn codex_command_candidates(command: &str) -> Vec<String> {
    let env = EnvSnapshot::from_env();
    let raw = codex_command_candidates_for(TargetOs::current(), command, &env);
    prioritize_existing_plus_fallback(raw, command, "codex")
}

/// 纯函数：按目标系统与环境变量生成 Codex CLI 候选路径（保持顺序且去重）
pub fn codex_command_candidates_for(os: TargetOs, command: &str, env: &EnvSnapshot) -> Vec<String> {
    let trimmed = expand_tilde(os, command.trim(), env.home.as_ref());
    if !is_default_command(&trimmed, &["codex", "codex.exe"]) {
        return vec![trimmed];
    }

    let mut paths: Vec<String> = Vec::new();
    match os {
        TargetOs::Windows => {
            if let Some(local_app_data) = env.local_app_data.as_ref() {
                paths.push(join_for_os(
                    os,
                    local_app_data,
                    "OpenAI/Codex/bin/codex.exe",
                ));
                paths.push(join_for_os(
                    os,
                    local_app_data,
                    "Packages/OpenAI.Codex_2p2nqsd0c76g0/LocalCache/Local/OpenAI/Codex/bin/codex.exe",
                ));
            }
            if let Some(home) = env.home.as_ref() {
                paths.push(join_for_os(os, home, ".local/bin/codex.exe"));
                paths.push(join_for_os(os, home, ".volta/bin/codex.exe"));
            }
            append_path_entries(&mut paths, os, env.path_var.as_deref(), ';', "codex.exe");
        }
        TargetOs::MacOs => {
            for fixed in [
                "/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex",
                "/Applications/ChatGPT.app/Contents/Resources/codex",
                "/Applications/Codex.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex",
                "/Applications/Codex.app/Contents/Resources/codex",
                "/opt/homebrew/bin/codex",
                "/usr/local/bin/codex",
            ] {
                paths.push(fixed.to_string());
            }
            if let Some(home) = env.home.as_ref() {
                paths.push(join_for_os(os, home, ".local/bin/codex"));
                paths.push(join_for_os(os, home, ".volta/bin/codex"));
                paths.push(join_for_os(os, home, ".npm-global/bin/codex"));
            }
            append_path_entries(&mut paths, os, env.path_var.as_deref(), ':', "codex");
        }
        TargetOs::Linux => {
            if let Some(home) = env.home.as_ref() {
                paths.push(join_for_os(os, home, ".local/bin/codex"));
                paths.push(join_for_os(os, home, ".volta/bin/codex"));
                paths.push(join_for_os(os, home, ".npm-global/bin/codex"));
            }
            paths.push("/usr/local/bin/codex".to_string());
            paths.push("/usr/bin/codex".to_string());
            append_path_entries(&mut paths, os, env.path_var.as_deref(), ':', "codex");
        }
    }

    let fallback = if trimmed.is_empty() {
        "codex".to_string()
    } else {
        trimmed
    };
    dedup_paths_with_fallback(paths, fallback)
}

/// 获取 Antigravity (`agy`) CLI 在当前系统下的可执行候选列表
pub fn agy_command_candidates(command: &str) -> Vec<String> {
    let env = EnvSnapshot::from_env();
    let raw = agy_command_candidates_for(TargetOs::current(), command, &env);
    prioritize_existing_plus_fallback(raw, command, "agy")
}

/// 解析首选存在的 `agy` 可执行文件路径
pub fn resolve_agy_executable(command: &str) -> Option<String> {
    let trimmed = command.trim();
    if !is_default_command(trimmed, &["agy", "agy.exe"]) {
        return Some(expand_tilde(
            TargetOs::current(),
            trimmed,
            EnvSnapshot::from_env().home.as_ref(),
        ));
    }
    agy_command_candidates(trimmed).into_iter().next()
}

/// 纯函数：按目标系统与环境变量生成 Antigravity CLI 候选路径
pub fn agy_command_candidates_for(os: TargetOs, command: &str, env: &EnvSnapshot) -> Vec<String> {
    let trimmed = expand_tilde(os, command.trim(), env.home.as_ref());
    if !is_default_command(&trimmed, &["agy", "agy.exe"]) {
        return vec![trimmed];
    }

    let mut paths: Vec<String> = Vec::new();
    match os {
        TargetOs::Windows => {
            if let Some(home) = env.home.as_ref() {
                paths.push(join_for_os(os, home, ".gemini/bin/agy.exe"));
                paths.push(join_for_os(os, home, ".local/bin/agy.exe"));
            }
            if let Some(local_app_data) = env.local_app_data.as_ref() {
                paths.push(join_for_os(os, local_app_data, "agy/bin/agy.exe"));
                paths.push(join_for_os(
                    os,
                    local_app_data,
                    "Programs/Antigravity/bin/agy.exe",
                ));
            }
            append_path_entries(&mut paths, os, env.path_var.as_deref(), ';', "agy.exe");
        }
        TargetOs::MacOs => {
            if let Some(home) = env.home.as_ref() {
                paths.push(join_for_os(os, home, ".gemini/bin/agy"));
                paths.push(join_for_os(os, home, ".local/bin/agy"));
            }
            for fixed in [
                "/opt/homebrew/bin/agy",
                "/usr/local/bin/agy",
                "/Applications/Antigravity.app/Contents/Resources/app/bin/agy",
            ] {
                paths.push(fixed.to_string());
            }
            append_path_entries(&mut paths, os, env.path_var.as_deref(), ':', "agy");
        }
        TargetOs::Linux => {
            if let Some(home) = env.home.as_ref() {
                paths.push(join_for_os(os, home, ".gemini/bin/agy"));
                paths.push(join_for_os(os, home, ".local/bin/agy"));
            }
            for fixed in [
                "/opt/antigravity/bin/agy",
                "/usr/local/bin/agy",
                "/usr/bin/agy",
            ] {
                paths.push(fixed.to_string());
            }
            append_path_entries(&mut paths, os, env.path_var.as_deref(), ':', "agy");
        }
    }

    let fallback = if trimmed.is_empty() {
        "agy".to_string()
    } else {
        trimmed
    };
    dedup_paths_with_fallback(paths, fallback)
}

fn is_default_command(trimmed: &str, defaults: &[&str]) -> bool {
    trimmed.is_empty()
        || defaults
            .iter()
            .any(|candidate| trimmed.eq_ignore_ascii_case(candidate))
}

fn expand_tilde(os: TargetOs, raw: &str, home: Option<&PathBuf>) -> String {
    if raw == "~" {
        if let Some(home) = home {
            return home.to_string_lossy().into_owned();
        }
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        if let Some(home) = home {
            return join_for_os(os, home, rest);
        }
    }
    raw.to_string()
}

fn join_for_os(os: TargetOs, base: &std::path::Path, rel: &str) -> String {
    match os {
        TargetOs::Windows => base.join(rel).to_string_lossy().into_owned(),
        TargetOs::MacOs | TargetOs::Linux => {
            let base_str = base.to_string_lossy();
            let trimmed_base = base_str.trim_end_matches(['/', '\\']);
            let clean_rel = rel.trim_start_matches(['/', '\\']).replace('\\', "/");
            format!("{trimmed_base}/{clean_rel}")
        }
    }
}

fn append_path_entries(
    output: &mut Vec<String>,
    os: TargetOs,
    path_var: Option<&str>,
    sep: char,
    binary: &str,
) {
    let Some(path_var) = path_var else {
        return;
    };
    for dir in path_var.split(sep).filter(|part| !part.is_empty()) {
        output.push(join_for_os(os, std::path::Path::new(dir), binary));
    }
}

fn dedup_paths_with_fallback(paths: Vec<String>, fallback: String) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for text in paths {
        if seen.insert(text.clone()) {
            out.push(text);
        }
    }
    if seen.insert(fallback.clone()) {
        out.push(fallback);
    }
    out
}

fn prioritize_existing_plus_fallback(
    candidates: Vec<String>,
    raw_command: &str,
    default_name: &str,
) -> Vec<String> {
    let trimmed = raw_command.trim();
    let mut existing: Vec<String> = candidates
        .into_iter()
        .filter(|candidate| PathBuf::from(candidate).is_file())
        .collect();
    let bare = if trimmed.is_empty() {
        default_name.to_string()
    } else {
        trimmed.to_string()
    };
    if !existing.contains(&bare) {
        existing.push(bare);
    }
    existing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_candidates_for_all_platforms() {
        let env = EnvSnapshot {
            home: Some(PathBuf::from("/Users/demo")),
            local_app_data: Some(PathBuf::from("C:/Users/demo/AppData/Local")),
            path_var: Some("/custom/bin:/opt/homebrew/bin".to_string()),
            ..Default::default()
        };

        let mac_codex = codex_command_candidates_for(TargetOs::MacOs, "codex", &env);
        assert!(mac_codex
            .iter()
            .any(|p| p.contains("/opt/homebrew/bin/codex")));
        assert!(mac_codex
            .iter()
            .any(|p| p.contains("/Users/demo/.local/bin/codex")));
        assert_eq!(mac_codex.last().map(String::as_str), Some("codex"));

        let win_agy = agy_command_candidates_for(TargetOs::Windows, "agy", &env);
        assert!(win_agy
            .iter()
            .any(|p| p.ends_with("Programs/Antigravity/bin/agy.exe")
                || p.ends_with("Programs\\Antigravity\\bin\\agy.exe")));

        let linux_agy = agy_command_candidates_for(TargetOs::Linux, "agy", &env);
        assert!(linux_agy
            .iter()
            .any(|p| p.contains("/opt/antigravity/bin/agy")));
    }

    #[test]
    fn preserves_explicit_custom_command_and_expands_tilde() {
        let env = EnvSnapshot {
            home: Some(PathBuf::from("/home/demo")),
            ..Default::default()
        };
        let custom = codex_command_candidates_for(TargetOs::Linux, "~/bin/my-codex", &env);
        assert_eq!(custom, vec!["/home/demo/bin/my-codex".to_string()]);
    }
}
