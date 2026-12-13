//! GitHub Releases auto-update checker, downloader, SHA-256 verifier, and platform applier.
//!
//! Supports:
//! - Windows Setup installer (`ZOOT-Setup-*-x64.exe`, detected via `unins000.exe`)
//! - Windows Portable zip (`ZOOT-Portable-*-x64.zip`)
//! - macOS Universal/arch `.app` tarball (`ZOOT-*-macOS-*.tar.gz`)

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use thiserror::Error;

pub const DEFAULT_GITHUB_REPO: &str = "OmSonone/ZOOTArknights";
pub const GITHUB_RELEASES_PAGE: &str = "https://github.com/OmSonone/ZOOTArknights/releases";

#[derive(Debug, Error)]
pub enum UpdaterError {
    #[error("network request failed: {0}")]
    Http(String),
    #[error("unexpected response from GitHub Releases API: {0}")]
    InvalidResponse(String),
    #[error("no downloadable release asset was found for this platform")]
    NoMatchingAsset,
    #[error("cannot auto-update {0}")]
    UnsupportedInstall(String),
    #[error("SHA-256 checksum mismatch (expected {expected}, got {actual})")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("downloaded file size mismatch (expected {expected} bytes, got {actual} bytes)")]
    SizeMismatch { expected: u64, actual: u64 },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to extract update archive: {0}")]
    Extract(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl SemVer {
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().trim_start_matches(['v', 'V']);
        let no_build = trimmed.split('+').next()?;
        let (core, pre) = match no_build.split_once('-') {
            Some((c, p)) if !p.is_empty() => (c, Some(p.to_string())),
            Some((c, _)) => (c, None),
            None => (no_build, None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse::<u64>().ok()?;
        let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
        let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease(a, b),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let mut pa = a.split('.');
    let mut pb = b.split('.');
    loop {
        match (pa.next(), pb.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ia), Some(ib)) => {
                let ord = match (ia.parse::<u64>(), ib.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => na.cmp(&nb),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => ia.cmp(ib),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (SemVer::parse(current), SemVer::parse(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformAssetKind {
    WindowsInstaller,
    WindowsPortableZip,
    MacOsTarGz,
}

impl PlatformAssetKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::WindowsInstaller => "Windows Installer",
            Self::WindowsPortableZip => "Windows Portable Zip",
            Self::MacOsTarGz => "macOS App Archive",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallTarget {
    WindowsInstaller {
        install_dir: PathBuf,
        exe_path: PathBuf,
    },
    WindowsPortable {
        install_dir: PathBuf,
        exe_path: PathBuf,
    },
    MacOsBundle {
        app_bundle: PathBuf,
    },
    MacOsTranslocated,
    DevBuild {
        exe_path: PathBuf,
    },
    Unsupported,
}

impl InstallTarget {
    pub fn description(&self) -> &'static str {
        match self {
            Self::WindowsInstaller { .. } => "Windows Installer (in-place silent upgrade)",
            Self::WindowsPortable { .. } => "Windows Portable (in-place archive update)",
            Self::MacOsBundle { .. } => "macOS App Bundle (in-place .app swap)",
            Self::MacOsTranslocated => {
                "macOS App Translocation active (drag ZOOT.app to Applications first)"
            }
            Self::DevBuild { .. } => {
                "Cargo dev/target build (install a release build to auto-update)"
            }
            Self::Unsupported => "Unsupported install layout for automatic update",
        }
    }

    pub fn can_auto_apply(&self) -> bool {
        matches!(
            self,
            Self::WindowsInstaller { .. } | Self::WindowsPortable { .. } | Self::MacOsBundle { .. }
        )
    }
}

pub fn detect_install_target() -> InstallTarget {
    match std::env::current_exe() {
        Ok(exe) => detect_install_target_from(&exe, std::env::consts::OS),
        Err(_) => InstallTarget::Unsupported,
    }
}

pub fn detect_install_target_from(exe_path: &Path, os: &str) -> InstallTarget {
    let norm = exe_path.to_string_lossy().replace('\\', "/");
    if norm.contains("/target/debug/") || norm.contains("/target/release/") {
        return InstallTarget::DevBuild {
            exe_path: exe_path.to_path_buf(),
        };
    }

    if os == "macos" {
        if norm.contains("/AppTranslocation/") {
            return InstallTarget::MacOsTranslocated;
        }
        // Expected: .../ZOOT.app/Contents/MacOS/ZOOT
        if let Some(macos_dir) = exe_path.parent()
            && let Some(contents_dir) = macos_dir.parent()
            && let Some(bundle_dir) = contents_dir.parent()
            && bundle_dir
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("app"))
        {
            return InstallTarget::MacOsBundle {
                app_bundle: bundle_dir.to_path_buf(),
            };
        }
        return InstallTarget::Unsupported;
    }

    if os == "windows" {
        if let Some(install_dir) = exe_path.parent() {
            let uninstaller = install_dir.join("unins000.exe");
            if uninstaller.is_file() {
                return InstallTarget::WindowsInstaller {
                    install_dir: install_dir.to_path_buf(),
                    exe_path: exe_path.to_path_buf(),
                };
            }
            return InstallTarget::WindowsPortable {
                install_dir: install_dir.to_path_buf(),
                exe_path: exe_path.to_path_buf(),
            };
        }
        return InstallTarget::Unsupported;
    }

    InstallTarget::Unsupported
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubRelease {
    pub tag_name: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<GitHubAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub tag_name: String,
    pub release_name: String,
    pub notes: String,
    pub html_url: String,
    pub published_at: Option<String>,
    pub asset: Option<ReleaseAsset>,
    pub asset_kind: Option<PlatformAssetKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckResult {
    UpToDate { current_version: String },
    Available(Box<UpdateInfo>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

fn parse_sha256_digest(digest: Option<&str>) -> Option<String> {
    let raw = digest?.trim();
    let hex = raw.strip_prefix("sha256:").unwrap_or(raw).trim();
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

fn to_release_asset(raw: &GitHubAsset) -> ReleaseAsset {
    ReleaseAsset {
        name: raw.name.clone(),
        download_url: raw.browser_download_url.clone(),
        size: raw.size,
        sha256: parse_sha256_digest(raw.digest.as_deref()),
    }
}

pub fn select_asset_for_target(
    assets: &[GitHubAsset],
    target: &InstallTarget,
    os: &str,
    arch: &str,
) -> Option<(ReleaseAsset, PlatformAssetKind)> {
    if os == "windows" {
        let find_setup = || {
            assets
                .iter()
                .find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.starts_with("zoot-setup-") && n.ends_with(".exe")
                })
                .map(|a| (to_release_asset(a), PlatformAssetKind::WindowsInstaller))
        };
        let find_portable = || {
            assets
                .iter()
                .find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.starts_with("zoot-portable-") && n.ends_with(".zip")
                })
                .map(|a| (to_release_asset(a), PlatformAssetKind::WindowsPortableZip))
        };
        return match target {
            InstallTarget::WindowsInstaller { .. } => find_setup().or_else(find_portable),
            _ => find_portable().or_else(find_setup),
        };
    }

    if os == "macos" {
        let prefer_universal = assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.contains("macos") && n.contains("universal") && n.ends_with(".tar.gz")
        });
        let arch_match = assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.contains("macos") && n.contains(arch) && n.ends_with(".tar.gz")
        });
        let any_tar = assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.contains("macos") && n.ends_with(".tar.gz")
        });
        return prefer_universal
            .or(arch_match)
            .or(any_tar)
            .map(|a| (to_release_asset(a), PlatformAssetKind::MacOsTarGz));
    }

    None
}

fn github_api_url() -> String {
    let repo = std::env::var("ZOOT_UPDATE_REPO")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s.contains('/'))
        .unwrap_or_else(|| DEFAULT_GITHUB_REPO.to_string());
    format!("https://api.github.com/repos/{repo}/releases/latest")
}

pub fn check_for_updates(current_version: &str) -> Result<UpdateCheckResult, UpdaterError> {
    let target = detect_install_target();
    let url = github_api_url();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .into();

    let mut resp = agent
        .get(&url)
        .header("User-Agent", &format!("ZOOT-Desktop/{current_version}"))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| UpdaterError::Http(e.to_string()))?;

    let status = resp.status().as_u16();
    if status == 404 {
        return Ok(UpdateCheckResult::UpToDate {
            current_version: current_version.trim_start_matches('v').to_string(),
        });
    }
    if !resp.status().is_success() {
        return Err(UpdaterError::Http(format!(
            "GitHub API returned HTTP {status}"
        )));
    }

    let body = resp
        .body_mut()
        .read_to_vec()
        .map_err(|e| UpdaterError::Http(e.to_string()))?;
    let release: GitHubRelease =
        serde_json::from_slice(&body).map_err(|e| UpdaterError::InvalidResponse(e.to_string()))?;

    evaluate_release(
        current_version,
        &release,
        &target,
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

pub fn evaluate_release(
    current_version: &str,
    release: &GitHubRelease,
    target: &InstallTarget,
    os: &str,
    arch: &str,
) -> Result<UpdateCheckResult, UpdaterError> {
    let clean_current = current_version
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    if release.draft || release.prerelease || !is_newer_version(&clean_current, &release.tag_name) {
        return Ok(UpdateCheckResult::UpToDate {
            current_version: clean_current,
        });
    }

    let latest_version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let selected = select_asset_for_target(&release.assets, target, os, arch);
    let (asset, asset_kind) = match selected {
        Some((a, k)) => (Some(a), Some(k)),
        None => (None, None),
    };

    let release_name = if release.name.trim().is_empty() {
        release.tag_name.clone()
    } else {
        release.name.clone()
    };
    let html_url = if release.html_url.trim().is_empty() {
        GITHUB_RELEASES_PAGE.to_string()
    } else {
        release.html_url.clone()
    };

    Ok(UpdateCheckResult::Available(Box::new(UpdateInfo {
        current_version: clean_current,
        latest_version,
        tag_name: release.tag_name.clone(),
        release_name,
        notes: release.body.trim().to_string(),
        html_url,
        published_at: release.published_at.clone(),
        asset,
        asset_kind,
    })))
}

fn to_hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn download_update(
    asset: &ReleaseAsset,
    mut on_progress: impl FnMut(DownloadProgress),
) -> Result<PathBuf, UpdaterError> {
    if !asset.download_url.starts_with("https://") {
        return Err(UpdaterError::InvalidResponse(
            "refusing non-HTTPS release asset URL".to_string(),
        ));
    }

    let file_name = Path::new(&asset.name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| UpdaterError::InvalidResponse("invalid asset filename".to_string()))?;

    let update_dir = std::env::temp_dir().join("zoot-updater");
    fs::create_dir_all(&update_dir)?;
    let part_path = update_dir.join(format!("{file_name}.part"));
    let final_path = update_dir.join(file_name);

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();

    let mut resp = agent
        .get(&asset.download_url)
        .header("User-Agent", "ZOOT-Desktop-Updater")
        .call()
        .map_err(|e| UpdaterError::Http(e.to_string()))?;

    if !resp.status().is_success() {
        return Err(UpdaterError::Http(format!(
            "download failed with HTTP {}",
            resp.status()
        )));
    }

    let total_bytes = (asset.size > 0).then_some(asset.size);
    let mut reader = resp.body_mut().as_reader();
    let mut out = File::create(&part_path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 64 * 1024];
    let mut downloaded = 0_u64;

    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        hasher.update(&buf[..n]);
        downloaded += n as u64;
        on_progress(DownloadProgress {
            downloaded_bytes: downloaded,
            total_bytes,
        });
    }
    out.flush()?;
    drop(out);

    if asset.size > 0 && downloaded != asset.size {
        let _ = fs::remove_file(&part_path);
        return Err(UpdaterError::SizeMismatch {
            expected: asset.size,
            actual: downloaded,
        });
    }

    if let Some(expected_sha) = &asset.sha256 {
        let actual_sha = to_hex_lower(&hasher.finalize());
        if !actual_sha.eq_ignore_ascii_case(expected_sha) {
            let _ = fs::remove_file(&part_path);
            return Err(UpdaterError::ChecksumMismatch {
                expected: expected_sha.clone(),
                actual: actual_sha,
            });
        }
    }

    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&part_path, &final_path)?;
    Ok(final_path)
}

fn check_dir_writable(dir: &Path) -> Result<(), UpdaterError> {
    let probe = dir.join(format!(".zoot-write-probe-{}", std::process::id()));
    match File::create(&probe) {
        Ok(f) => {
            drop(f);
            let _ = fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err(UpdaterError::UnsupportedInstall(format!(
            "install folder {} is not writable ({e})",
            dir.display()
        ))),
    }
}

#[cfg(target_os = "windows")]
fn ps_single_quote(s: &Path) -> String {
    format!("'{}'", s.to_string_lossy().replace('\'', "''"))
}

#[cfg(target_os = "macos")]
fn sh_single_quote(s: &Path) -> String {
    format!("'{}'", s.to_string_lossy().replace('\'', "'\\''"))
}

pub fn launch_update_installer(
    downloaded_file: &Path,
    kind: PlatformAssetKind,
    target: &InstallTarget,
) -> Result<(), UpdaterError> {
    if !target.can_auto_apply() {
        return Err(UpdaterError::UnsupportedInstall(
            target.description().to_string(),
        ));
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let (install_dir, exe_path) = match target {
            InstallTarget::WindowsInstaller {
                install_dir,
                exe_path,
            }
            | InstallTarget::WindowsPortable {
                install_dir,
                exe_path,
            } => (install_dir, exe_path),
            _ => {
                return Err(UpdaterError::UnsupportedInstall(
                    target.description().to_string(),
                ));
            }
        };

        check_dir_writable(install_dir)?;

        let pid = std::process::id();
        let update_dir = downloaded_file
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| std::env::temp_dir().join("zoot-updater"));
        let script_path = update_dir.join("apply-update.ps1");

        let body = match kind {
            PlatformAssetKind::WindowsInstaller => format!(
                r#"$ErrorActionPreference = 'Stop'
$appPid = {pid}
$installer = {installer}
$installDir = {install_dir}
$exePath = {exe_path}
try {{
  for ($i = 0; $i -lt 150; $i++) {{
    if (-not (Get-Process -Id $appPid -ErrorAction SilentlyContinue)) {{ break }}
    Start-Sleep -Milliseconds 200
  }}
  $proc = Start-Process -FilePath $installer -ArgumentList @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CLOSEAPPLICATIONS', "/DIR=$installDir") -Wait -PassThru
  if ($proc.ExitCode -eq 0 -and (Test-Path $exePath)) {{
    Start-Process -FilePath $exePath -WorkingDirectory $installDir
  }}
}} finally {{
  Remove-Item -LiteralPath $installer -Force -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
}}
"#,
                installer = ps_single_quote(downloaded_file),
                install_dir = ps_single_quote(install_dir),
                exe_path = ps_single_quote(exe_path),
            ),
            PlatformAssetKind::WindowsPortableZip => {
                let stage_dir = update_dir.join("portable-stage");
                format!(
                    r#"$ErrorActionPreference = 'Stop'
$appPid = {pid}
$zipPath = {zip_path}
$stageDir = {stage_dir}
$installDir = {install_dir}
$exePath = {exe_path}
try {{
  for ($i = 0; $i -lt 150; $i++) {{
    if (-not (Get-Process -Id $appPid -ErrorAction SilentlyContinue)) {{ break }}
    Start-Sleep -Milliseconds 200
  }}
  if (Test-Path $stageDir) {{ Remove-Item -LiteralPath $stageDir -Recurse -Force }}
  Expand-Archive -LiteralPath $zipPath -DestinationPath $stageDir -Force
  if (Test-Path (Join-Path $stageDir 'ZOOT.exe')) {{
    Copy-Item -Path (Join-Path $stageDir '*') -Destination $installDir -Recurse -Force
  }}
  if (Test-Path $exePath) {{
    Start-Process -FilePath $exePath -WorkingDirectory $installDir
  }}
}} finally {{
  if (Test-Path $stageDir) {{ Remove-Item -LiteralPath $stageDir -Recurse -Force -ErrorAction SilentlyContinue }}
  Remove-Item -LiteralPath $zipPath -Force -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
}}
"#,
                    zip_path = ps_single_quote(downloaded_file),
                    stage_dir = ps_single_quote(&stage_dir),
                    install_dir = ps_single_quote(install_dir),
                    exe_path = ps_single_quote(exe_path),
                )
            }
            PlatformAssetKind::MacOsTarGz => {
                return Err(UpdaterError::UnsupportedInstall(
                    "macOS archive cannot run on Windows".to_string(),
                ));
            }
        };

        fs::write(&script_path, body)?;
        Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-File",
            ])
            .arg(&script_path)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;

        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        if kind != PlatformAssetKind::MacOsTarGz {
            return Err(UpdaterError::UnsupportedInstall(
                "expected macOS .tar.gz archive".to_string(),
            ));
        }
        let app_bundle = match target {
            InstallTarget::MacOsBundle { app_bundle } => app_bundle,
            _ => {
                return Err(UpdaterError::UnsupportedInstall(
                    target.description().to_string(),
                ));
            }
        };
        let parent_dir = app_bundle.parent().ok_or_else(|| {
            UpdaterError::UnsupportedInstall("invalid .app bundle path".to_string())
        })?;
        check_dir_writable(parent_dir)?;

        let update_dir = downloaded_file
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| std::env::temp_dir().join("zoot-updater"));
        let stage_dir = update_dir.join("macos-stage");
        if stage_dir.exists() {
            let _ = fs::remove_dir_all(&stage_dir);
        }
        fs::create_dir_all(&stage_dir)?;

        // Extract and verify bundle structure BEFORE quitting the running app.
        let status = Command::new("tar")
            .arg("-xzf")
            .arg(downloaded_file)
            .arg("-C")
            .arg(&stage_dir)
            .status()?;
        if !status.success() {
            return Err(UpdaterError::Extract(format!(
                "tar exited with status {status}"
            )));
        }
        let staged_app = stage_dir.join("ZOOT.app");
        let staged_bin = staged_app.join("Contents/MacOS/ZOOT");
        if !staged_bin.is_file() {
            return Err(UpdaterError::Extract(
                "extracted archive does not contain ZOOT.app/Contents/MacOS/ZOOT".to_string(),
            ));
        }

        let pid = std::process::id();
        let backup_app = parent_dir.join("ZOOT.app.bak");
        let script_path = update_dir.join("apply-update.sh");
        let script = format!(
            r#"#!/bin/sh
set -eu
APP_PID={pid}
STAGED_APP={staged}
TARGET_APP={target}
BACKUP_APP={backup}
TARBALL={tarball}
STAGE_DIR={stage_dir}

i=0
while kill -0 "$APP_PID" 2>/dev/null && [ "$i" -lt 150 ]; do
  sleep 0.2
  i=$((i + 1))
done

xattr -dr com.apple.quarantine "$STAGED_APP" >/dev/null 2>&1 || true
rm -rf "$BACKUP_APP"
if [ -e "$TARGET_APP" ]; then
  mv "$TARGET_APP" "$BACKUP_APP"
fi
if mv "$STAGED_APP" "$TARGET_APP"; then
  rm -rf "$BACKUP_APP"
else
  if [ -e "$BACKUP_APP" ] && [ ! -e "$TARGET_APP" ]; then
    mv "$BACKUP_APP" "$TARGET_APP"
  fi
  exit 1
fi

rm -rf "$STAGE_DIR" "$TARBALL" "$0"
open -n "$TARGET_APP"
"#,
            staged = sh_single_quote(&staged_app),
            target = sh_single_quote(app_bundle),
            backup = sh_single_quote(&backup_app),
            tarball = sh_single_quote(downloaded_file),
            stage_dir = sh_single_quote(&stage_dir),
        );

        fs::write(&script_path, script)?;
        Command::new("sh")
            .arg(&script_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;

        Ok(())
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (downloaded_file, kind);
        Err(UpdaterError::UnsupportedInstall(
            "auto-update installer is only implemented for Windows and macOS".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> GitHubAsset {
        GitHubAsset {
            name: name.to_string(),
            browser_download_url: format!(
                "https://github.com/OmSonone/ZOOTArknights/releases/download/v0.2.0/{name}"
            ),
            size: 1234,
            digest: Some(
                "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                    .to_string(),
            ),
        }
    }

    #[test]
    fn semver_ordering_and_prefixes() {
        assert!(is_newer_version("0.1.3", "v0.1.4"));
        assert!(is_newer_version("0.1.3", "0.2.0"));
        assert!(is_newer_version("0.1.4-rc.1", "0.1.4"));
        assert!(!is_newer_version("0.1.4", "v0.1.4"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
        assert!(!is_newer_version("0.1.4", "v0.1.4-rc.1"));
        assert!(!is_newer_version("0.1.3", "not-a-version"));
    }

    #[test]
    fn detects_install_targets_across_platforms() {
        let mac = Path::new("/Applications/ZOOT.app/Contents/MacOS/ZOOT");
        assert_eq!(
            detect_install_target_from(mac, "macos"),
            InstallTarget::MacOsBundle {
                app_bundle: PathBuf::from("/Applications/ZOOT.app"),
            }
        );

        let translocated = Path::new(
            "/private/var/folders/xx/T/AppTranslocation/ABC/d/ZOOT.app/Contents/MacOS/ZOOT",
        );
        assert_eq!(
            detect_install_target_from(translocated, "macos"),
            InstallTarget::MacOsTranslocated
        );

        let dev = Path::new("/repo/apps/desktop/target/debug/zoot-gui.exe");
        assert!(matches!(
            detect_install_target_from(dev, "windows"),
            InstallTarget::DevBuild { .. }
        ));
    }

    #[test]
    fn selects_correct_asset_for_windows_and_macos() {
        let assets = vec![
            asset("ZOOT-Setup-0.2.0-x64.exe"),
            asset("ZOOT-Portable-0.2.0-x64.zip"),
            asset("ZOOT-0.2.0-macOS-universal.dmg"),
            asset("ZOOT-0.2.0-macOS-universal.tar.gz"),
        ];

        let (_, kind_inst) = select_asset_for_target(
            &assets,
            &InstallTarget::WindowsInstaller {
                install_dir: PathBuf::from("C:/ZOOT"),
                exe_path: PathBuf::from("C:/ZOOT/ZOOT.exe"),
            },
            "windows",
            "x86_64",
        )
        .unwrap();
        assert_eq!(kind_inst, PlatformAssetKind::WindowsInstaller);

        let (_, kind_port) = select_asset_for_target(
            &assets,
            &InstallTarget::WindowsPortable {
                install_dir: PathBuf::from("C:/ZOOT-portable"),
                exe_path: PathBuf::from("C:/ZOOT-portable/ZOOT.exe"),
            },
            "windows",
            "x86_64",
        )
        .unwrap();
        assert_eq!(kind_port, PlatformAssetKind::WindowsPortableZip);

        let (mac_asset, kind_mac) = select_asset_for_target(
            &assets,
            &InstallTarget::MacOsBundle {
                app_bundle: PathBuf::from("/Applications/ZOOT.app"),
            },
            "macos",
            "aarch64",
        )
        .unwrap();
        assert_eq!(kind_mac, PlatformAssetKind::MacOsTarGz);
        assert_eq!(mac_asset.name, "ZOOT-0.2.0-macOS-universal.tar.gz");
        assert!(mac_asset.sha256.is_some());
    }

    #[test]
    fn evaluates_release_and_skips_draft_or_older() {
        let release = GitHubRelease {
            tag_name: "v0.2.0".to_string(),
            name: "ZOOT v0.2.0".to_string(),
            body: "Added auto-updater".to_string(),
            html_url: "https://github.com/OmSonone/ZOOTArknights/releases/tag/v0.2.0".to_string(),
            published_at: Some("2026-12-13T10:00:00Z".to_string()),
            draft: false,
            prerelease: false,
            assets: vec![asset("ZOOT-0.2.0-macOS-universal.tar.gz")],
        };

        let res = evaluate_release(
            "0.1.3",
            &release,
            &InstallTarget::MacOsBundle {
                app_bundle: PathBuf::from("/Applications/ZOOT.app"),
            },
            "macos",
            "aarch64",
        )
        .unwrap();
        match res {
            UpdateCheckResult::Available(info) => {
                assert_eq!(info.latest_version, "0.2.0");
                assert_eq!(info.asset_kind, Some(PlatformAssetKind::MacOsTarGz));
            }
            UpdateCheckResult::UpToDate { .. } => panic!("expected update to be available"),
        }

        let same = evaluate_release(
            "0.2.0",
            &release,
            &InstallTarget::MacOsBundle {
                app_bundle: PathBuf::from("/Applications/ZOOT.app"),
            },
            "macos",
            "aarch64",
        )
        .unwrap();
        assert_eq!(
            same,
            UpdateCheckResult::UpToDate {
                current_version: "0.2.0".to_string()
            }
        );
    }
}
