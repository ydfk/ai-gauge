use std::{
    collections::HashMap,
    fs::{self, File},
    io::{Cursor, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use ai_gauge_ui_slint::backend::{UpdateBackendError, UpdateRelease, UpdaterBackend};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Manifest {
    version: String,
    #[serde(rename = "notes")]
    _notes: Option<String>,
    platforms: HashMap<String, PlatformAsset>,
}

#[derive(Debug, Deserialize)]
struct PlatformAsset {
    signature: String,
    url: String,
}

pub struct WindowsUpdater;

impl UpdaterBackend for WindowsUpdater {
    fn check(&self, endpoint: &str) -> Result<Option<UpdateRelease>, UpdateBackendError> {
        let client = client()?;
        let response = client
            .get(endpoint)
            .send()
            .map_err(|_| UpdateBackendError::Network)?;
        if !response.status().is_success() {
            return Err(UpdateBackendError::Network);
        }
        let manifest = response
            .json::<Manifest>()
            .map_err(|_| UpdateBackendError::Manifest)?;
        let remote = parse_version(&manifest.version)?;
        let current = parse_version(env!("CARGO_PKG_VERSION"))?;
        if remote <= current {
            return Ok(None);
        }
        let asset = manifest
            .platforms
            .get("windows-x86_64")
            .ok_or(UpdateBackendError::NoPlatformAsset)?;

        Ok(Some(UpdateRelease {
            version: manifest.version,
            url: asset.url.clone(),
            signature: asset.signature.clone(),
        }))
    }

    fn download_and_launch(
        &self,
        release: &UpdateRelease,
        public_key: &str,
    ) -> Result<(), UpdateBackendError> {
        let package = download(&release.url)?;
        verify(&package, &release.signature, public_key)?;

        let root = std::env::temp_dir().join("AIGauge").join(&release.version);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).map_err(|_| UpdateBackendError::Package)?;
        let installer = materialize_installer(&package, &release.url, &root)?;
        if release.url.to_ascii_lowercase().contains(".portable.exe") {
            launch_portable_replacer(&installer)
        } else {
            launch_installer(&installer)
        }
    }
}

pub fn run_replacement_helper() -> bool {
    let args = std::env::args_os().collect::<Vec<_>>();
    if args.get(1).and_then(|value| value.to_str()) != Some("--replace") {
        return false;
    }
    let Some(target) = args.get(2).map(PathBuf::from) else {
        return true;
    };

    let source = match std::env::current_exe() {
        Ok(path) => path,
        Err(_) => return true,
    };
    for _ in 0..120 {
        if fs::copy(&source, &target).is_ok() {
            let _ = Command::new(&target).spawn();
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    true
}

fn client() -> Result<reqwest::blocking::Client, UpdateBackendError> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| UpdateBackendError::Network)
}

fn parse_version(value: &str) -> Result<Version, UpdateBackendError> {
    Version::parse(value.trim_start_matches('v')).map_err(|_| UpdateBackendError::Manifest)
}

fn download(url: &str) -> Result<Vec<u8>, UpdateBackendError> {
    let mut response = client()?
        .get(url)
        .send()
        .map_err(|_| UpdateBackendError::Network)?;
    if !response.status().is_success() {
        return Err(UpdateBackendError::Network);
    }
    if response
        .content_length()
        .is_some_and(|size| size > 256 * 1024 * 1024)
    {
        return Err(UpdateBackendError::Package);
    }
    let mut bytes = Vec::new();
    response
        .read_to_end(&mut bytes)
        .map_err(|_| UpdateBackendError::Network)?;
    if bytes.is_empty() || bytes.len() > 256 * 1024 * 1024 {
        return Err(UpdateBackendError::Package);
    }
    Ok(bytes)
}

fn verify(package: &[u8], signature: &str, public_key: &str) -> Result<(), UpdateBackendError> {
    if public_key.trim().is_empty() || public_key.contains("TODO_") {
        return Err(UpdateBackendError::SignatureConfig);
    }
    let key = if public_key.contains('\n') {
        PublicKey::decode(public_key)
    } else {
        PublicKey::from_base64(public_key.trim())
    }
    .map_err(|_| UpdateBackendError::SignatureConfig)?;
    let signature =
        Signature::decode(signature).map_err(|_| UpdateBackendError::SignatureInvalid)?;
    key.verify(package, &signature, false)
        .map_err(|_| UpdateBackendError::SignatureInvalid)
}

fn materialize_installer(
    package: &[u8],
    url: &str,
    root: &Path,
) -> Result<PathBuf, UpdateBackendError> {
    let lower = url.to_ascii_lowercase();
    if lower.ends_with(".zip") {
        return extract_installer(package, root);
    }

    let extension = if lower.ends_with(".msi") {
        "msi"
    } else {
        "exe"
    };
    let path = root.join(format!("update.{extension}"));
    fs::write(&path, package).map_err(|_| UpdateBackendError::Package)?;
    Ok(path)
}

fn extract_installer(package: &[u8], root: &Path) -> Result<PathBuf, UpdateBackendError> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(package)).map_err(|_| UpdateBackendError::Package)?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| UpdateBackendError::Package)?;
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let extension = name
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if extension != "exe" && extension != "msi" {
            continue;
        }
        let output = root.join(format!("update.{extension}"));
        let mut file = File::create(&output).map_err(|_| UpdateBackendError::Package)?;
        std::io::copy(&mut entry, &mut file).map_err(|_| UpdateBackendError::Package)?;
        file.flush().map_err(|_| UpdateBackendError::Package)?;
        return Ok(output);
    }
    Err(UpdateBackendError::Package)
}

fn launch_installer(path: &Path) -> Result<(), UpdateBackendError> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let is_msi = path
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case("msi"));
    let mut command = if is_msi {
        let mut command = Command::new("msiexec.exe");
        command.args(["/i", &path.to_string_lossy(), "/passive", "/norestart"]);
        command
    } else {
        let mut command = Command::new(path);
        command.arg("/S");
        command
    };
    command
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|_| UpdateBackendError::Install)?;
    Ok(())
}

fn launch_portable_replacer(path: &Path) -> Result<(), UpdateBackendError> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let current = std::env::current_exe().map_err(|_| UpdateBackendError::Install)?;
    Command::new(path)
        .arg("--replace")
        .arg(current)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|_| UpdateBackendError::Install)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_prefixed_versions() {
        assert_eq!(parse_version("v1.2.3").unwrap(), Version::new(1, 2, 3));
    }

    #[test]
    fn rejects_missing_signing_key() {
        let error = verify(b"package", "invalid", "").unwrap_err();
        assert_eq!(error, UpdateBackendError::SignatureConfig);
    }
}
