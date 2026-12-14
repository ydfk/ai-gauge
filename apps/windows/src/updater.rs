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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistributionKind {
    Installer,
    Portable,
}

impl DistributionKind {
    /// 通过同目录卸载器或安装标记文件区分标准安装版与便携版，避免双轨更新串线
    pub fn from_exe_path(exe_path: &Path) -> Self {
        let Some(dir) = exe_path.parent() else {
            return Self::Portable;
        };
        if dir.join("unins000.exe").is_file() || dir.join(".installed").is_file() {
            Self::Installer
        } else {
            Self::Portable
        }
    }

    pub fn current() -> Self {
        std::env::current_exe()
            .map(|path| Self::from_exe_path(&path))
            .unwrap_or(Self::Portable)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LaunchMode {
    PortableReplace,
    InnoSetup,
    Msi,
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
        let asset = select_platform_asset(&manifest.platforms, DistributionKind::current())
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
        match resolve_launch_mode(&release.url, &installer, DistributionKind::current()) {
            LaunchMode::PortableReplace => launch_portable_replacer(&installer),
            LaunchMode::InnoSetup => launch_inno_setup(&installer),
            LaunchMode::Msi => launch_msi_installer(&installer),
        }
    }
}

fn select_platform_asset(
    platforms: &HashMap<String, PlatformAsset>,
    kind: DistributionKind,
) -> Option<&PlatformAsset> {
    let primary_key = match kind {
        DistributionKind::Installer => "windows-x86_64-installer",
        DistributionKind::Portable => "windows-x86_64-portable",
    };
    platforms
        .get(primary_key)
        .or_else(|| platforms.get("windows-x86_64"))
}

fn resolve_launch_mode(url: &str, path: &Path, kind: DistributionKind) -> LaunchMode {
    let is_msi = path
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case("msi"));
    if is_msi {
        return LaunchMode::Msi;
    }

    let lower_url = url.to_ascii_lowercase();
    if lower_url.contains(".portable.exe") {
        return LaunchMode::PortableReplace;
    }
    if lower_url.contains("-setup.exe") {
        return LaunchMode::InnoSetup;
    }

    match kind {
        DistributionKind::Portable => LaunchMode::PortableReplace,
        DistributionKind::Installer => LaunchMode::InnoSetup,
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

fn spawn_no_window(command: &mut Command) -> Result<(), UpdateBackendError> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|_| UpdateBackendError::Install)?;
    Ok(())
}

fn launch_inno_setup(path: &Path) -> Result<(), UpdateBackendError> {
    let mut command = Command::new(path);
    command.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"]);
    spawn_no_window(&mut command)
}

fn launch_msi_installer(path: &Path) -> Result<(), UpdateBackendError> {
    let mut command = Command::new("msiexec.exe");
    command.args(["/i", &path.to_string_lossy(), "/passive", "/norestart"]);
    spawn_no_window(&mut command)
}

fn launch_portable_replacer(path: &Path) -> Result<(), UpdateBackendError> {
    let current = std::env::current_exe().map_err(|_| UpdateBackendError::Install)?;
    let mut command = Command::new(path);
    command.arg("--replace").arg(current);
    spawn_no_window(&mut command)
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

    #[test]
    fn detects_installer_and_portable_distribution() {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("ai-gauge.exe");
        assert_eq!(
            DistributionKind::from_exe_path(&exe),
            DistributionKind::Portable
        );

        let marker = temp.path().join(".installed");
        fs::write(&marker, b"1").unwrap();
        assert_eq!(
            DistributionKind::from_exe_path(&exe),
            DistributionKind::Installer
        );

        fs::remove_file(&marker).unwrap();
        fs::write(temp.path().join("unins000.exe"), b"unins").unwrap();
        assert_eq!(
            DistributionKind::from_exe_path(&exe),
            DistributionKind::Installer
        );
    }

    #[test]
    fn selects_matching_platform_asset_with_fallback() {
        let mut platforms = HashMap::new();
        platforms.insert(
            "windows-x86_64".to_string(),
            PlatformAsset {
                signature: "legacy-sig".to_string(),
                url: "https://example.com/legacy.exe".to_string(),
            },
        );
        platforms.insert(
            "windows-x86_64-installer".to_string(),
            PlatformAsset {
                signature: "inst-sig".to_string(),
                url: "https://example.com/AI.Gauge_0.3.0_x64-setup.exe".to_string(),
            },
        );
        platforms.insert(
            "windows-x86_64-portable".to_string(),
            PlatformAsset {
                signature: "port-sig".to_string(),
                url: "https://example.com/AI.Gauge_0.3.0_x64.portable.exe".to_string(),
            },
        );

        assert_eq!(
            select_platform_asset(&platforms, DistributionKind::Installer)
                .unwrap()
                .signature,
            "inst-sig"
        );
        assert_eq!(
            select_platform_asset(&platforms, DistributionKind::Portable)
                .unwrap()
                .signature,
            "port-sig"
        );

        platforms.remove("windows-x86_64-installer");
        platforms.remove("windows-x86_64-portable");
        assert_eq!(
            select_platform_asset(&platforms, DistributionKind::Installer)
                .unwrap()
                .signature,
            "legacy-sig"
        );
        assert_eq!(
            select_platform_asset(&platforms, DistributionKind::Portable)
                .unwrap()
                .signature,
            "legacy-sig"
        );
    }

    #[test]
    fn resolves_launch_mode_correctly() {
        assert_eq!(
            resolve_launch_mode(
                "https://example.com/AI.Gauge_0.3.0_x64-setup.exe",
                Path::new("update.exe"),
                DistributionKind::Portable,
            ),
            LaunchMode::InnoSetup
        );
        assert_eq!(
            resolve_launch_mode(
                "https://example.com/AI.Gauge_0.3.0_x64.portable.exe",
                Path::new("update.exe"),
                DistributionKind::Installer,
            ),
            LaunchMode::PortableReplace
        );
        assert_eq!(
            resolve_launch_mode(
                "https://example.com/AI.Gauge_0.3.0_x64.msi",
                Path::new("update.msi"),
                DistributionKind::Installer,
            ),
            LaunchMode::Msi
        );
        assert_eq!(
            resolve_launch_mode(
                "https://example.com/custom.exe",
                Path::new("update.exe"),
                DistributionKind::Installer,
            ),
            LaunchMode::InnoSetup
        );
        assert_eq!(
            resolve_launch_mode(
                "https://example.com/custom.exe",
                Path::new("update.exe"),
                DistributionKind::Portable,
            ),
            LaunchMode::PortableReplace
        );
    }
}
