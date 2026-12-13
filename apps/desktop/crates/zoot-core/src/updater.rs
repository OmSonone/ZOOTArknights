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
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;

pub const DEFAULT_GITHUB_REPO: &str = "OmSonone/ZOOTArknights";
pub const GITHUB_RELEASES_PAGE: &str = "https://github.com/OmSonone/ZOOTArknights/releases";

static WORKSPACE_COUNTER: AtomicU64 = AtomicU64::new(0);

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
    #[error("release asset is missing a valid SHA-256 digest for safe auto-install")]
    MissingChecksum,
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

fn is_valid_numeric_core(part: &str) -> bool {
    !part.is_empty()
        && part.bytes().all(|b| b.is_ascii_digit())
        && (part == "0" || !part.starts_with('0'))
}

fn is_valid_prerelease_id(id: &str) -> bool {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return false;
    }
    if id.bytes().all(|b| b.is_ascii_digit()) {
        // SemVer 2.0.0 §9: numeric identifiers must not include leading zeroes.
        return id == "0" || !id.starts_with('0');
    }
    true
}

impl SemVer {
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim().trim_start_matches(['v', 'V']);
        let no_build = trimmed.split('+').next()?;
        let (core, pre) = match no_build.split_once('-') {
            Some((c, p)) => {
                if p.is_empty() || !p.split('.').all(is_valid_prerelease_id) {
                    return None;
                }
                (c, Some(p.to_string()))
            }
            None => (no_build, None),
        };
        let mut parts = core.split('.');
        let major_s = parts.next()?;
        let minor_s = parts.next().unwrap_or("0");
        let patch_s = parts.next().unwrap_or("0");
        if parts.next().is_some()
            || !is_valid_numeric_core(major_s)
            || !is_valid_numeric_core(minor_s)
            || !is_valid_numeric_core(patch_s)
        {
            return None;
        }
        let major = major_s.parse::<u64>().ok()?;
        let minor = minor_s.parse::<u64>().ok()?;
        let patch = patch_s.parse::<u64>().ok()?;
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

fn compare_numeric_str(a: &str, b: &str) -> Ordering {
    // Leading zeroes are rejected during parsing, so length + byte order gives exact
    // arbitrary-precision unsigned integer ordering without u64 overflow limits.
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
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
                let a_num = ia.bytes().all(|c| c.is_ascii_digit());
                let b_num = ib.bytes().all(|c| c.is_ascii_digit());
                let ord = match (a_num, b_num) {
                    (true, true) => compare_numeric_str(ia, ib),
                    (true, false) => Ordering::Less,
                    (false, true) => Ordering::Greater,
                    (false, false) => ia.cmp(ib),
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

impl UpdateInfo {
    /// Auto-install requires a writable/supported install layout, a matching platform
    /// package, and a verified SHA-256 digest from GitHub Releases.
    pub fn can_auto_install(&self, target: &InstallTarget) -> bool {
        target.can_auto_apply()
            && self.asset_kind.is_some()
            && self.asset.as_ref().is_some_and(|a| a.sha256.is_some())
    }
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

fn macos_arch_aliases(arch: &str) -> &'static [&'static str] {
    match arch {
        "aarch64" | "arm64" => &["aarch64", "arm64"],
        "x86_64" | "amd64" => &["x86_64", "x64", "amd64"],
        _ => &[],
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
            InstallTarget::WindowsInstaller { .. } => find_setup(),
            InstallTarget::WindowsPortable { .. } | InstallTarget::DevBuild { .. } => {
                find_portable()
            }
            _ => None,
        };
    }

    if os == "macos" {
        let prefer_universal = assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.contains("macos") && n.contains("universal") && n.ends_with(".tar.gz")
        });
        let aliases = macos_arch_aliases(arch);
        let arch_match = assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.contains("macos")
                && n.ends_with(".tar.gz")
                && aliases.iter().any(|alias| n.contains(alias))
        });
        return prefer_universal
            .or(arch_match)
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
        .http_status_as_error(false)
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
            current_version: current_version.trim_start_matches(['v', 'V']).to_string(),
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

fn create_unique_workspace() -> Result<PathBuf, UpdaterError> {
    let base = std::env::temp_dir();
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for _ in 0..16 {
        let seq = WORKSPACE_COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
        let dir = base.join(format!("zoot-updater-{pid}-{nanos}-{seq}"));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(UpdaterError::Io(e)),
        }
    }
    Err(UpdaterError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not allocate unique updater workspace",
    )))
}

struct TempPathGuard {
    path: Option<PathBuf>,
    is_dir: bool,
}

impl TempPathGuard {
    fn file(path: PathBuf) -> Self {
        Self {
            path: Some(path),
            is_dir: false,
        }
    }

    fn dir(path: PathBuf) -> Self {
        Self {
            path: Some(path),
            is_dir: true,
        }
    }

    fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for TempPathGuard {
    fn drop(&mut self) {
        if let Some(p) = self.path.take() {
            if self.is_dir {
                let _ = fs::remove_dir_all(p);
            } else {
                let _ = fs::remove_file(p);
            }
        }
    }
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
    let expected_sha = asset
        .sha256
        .as_deref()
        .ok_or(UpdaterError::MissingChecksum)?;

    let file_name = Path::new(&asset.name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| UpdaterError::InvalidResponse("invalid asset filename".to_string()))?;

    let update_dir = create_unique_workspace()?;
    let mut workspace_guard = TempPathGuard::dir(update_dir.clone());
    let part_path = update_dir.join(format!("{file_name}.part"));
    let final_path = update_dir.join(file_name);
    let mut part_guard = TempPathGuard::file(part_path.clone());

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .http_status_as_error(false)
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
        return Err(UpdaterError::SizeMismatch {
            expected: asset.size,
            actual: downloaded,
        });
    }

    let actual_sha = to_hex_lower(&hasher.finalize());
    if !actual_sha.eq_ignore_ascii_case(expected_sha) {
        return Err(UpdaterError::ChecksumMismatch {
            expected: expected_sha.to_string(),
            actual: actual_sha,
        });
    }

    fs::rename(&part_path, &final_path)?;
    part_guard.disarm();
    workspace_guard.disarm();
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
    let workspace = downloaded_file
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| std::env::temp_dir().join("zoot-updater"));
    let mut workspace_guard = TempPathGuard::dir(workspace.clone());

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
        let script_path = workspace.join("apply-update.ps1");

        let body = match kind {
            PlatformAssetKind::WindowsInstaller => format!(
                r#"$ErrorActionPreference = 'Stop'
$appPid = {pid}
$installer = {installer}
$installDir = {install_dir}
$exePath = {exe_path}
$workspaceDir = {workspace}
try {{
  for ($i = 0; $i -lt 150; $i++) {{
    if (-not (Get-Process -Id $appPid -ErrorAction SilentlyContinue)) {{ break }}
    Start-Sleep -Milliseconds 200
  }}
  $setupArgs = ('/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /DIR="{{0}}"' -f $installDir)
  $proc = Start-Process -FilePath $installer -ArgumentList $setupArgs -Wait -PassThru
  if ($proc.ExitCode -eq 0 -and (Test-Path $exePath)) {{
    Start-Process -FilePath $exePath -WorkingDirectory $installDir
  }}
}} finally {{
  Remove-Item -LiteralPath $workspaceDir -Recurse -Force -ErrorAction SilentlyContinue
}}
"#,
                installer = ps_single_quote(downloaded_file),
                install_dir = ps_single_quote(install_dir),
                exe_path = ps_single_quote(exe_path),
                workspace = ps_single_quote(&workspace),
            ),
            PlatformAssetKind::WindowsPortableZip => format!(
                r#"$ErrorActionPreference = 'Stop'
$appPid = {pid}
$zipPath = {zip_path}
$installDir = {install_dir}
$exePath = {exe_path}
$workspaceDir = {workspace}
$volStage = Join-Path $installDir (".zoot-update-stage-$appPid")
$volBackup = Join-Path $installDir (".zoot-update-backup-$appPid")
$replaced = @()
try {{
  for ($i = 0; $i -lt 150; $i++) {{
    if (-not (Get-Process -Id $appPid -ErrorAction SilentlyContinue)) {{ break }}
    Start-Sleep -Milliseconds 200
  }}
  if (Test-Path $volStage) {{ Remove-Item -LiteralPath $volStage -Recurse -Force }}
  if (Test-Path $volBackup) {{ Remove-Item -LiteralPath $volBackup -Recurse -Force }}
  New-Item -ItemType Directory -Path $volStage -Force | Out-Null
  Expand-Archive -LiteralPath $zipPath -DestinationPath $volStage -Force
  if (-not (Test-Path (Join-Path $volStage 'ZOOT.exe'))) {{
    throw 'Portable archive is missing ZOOT.exe'
  }}
  New-Item -ItemType Directory -Path $volBackup -Force | Out-Null
  $items = Get-ChildItem -LiteralPath $volStage -Force
  try {{
    foreach ($item in $items) {{
      $dest = Join-Path $installDir $item.Name
      if (Test-Path -LiteralPath $dest) {{
        Move-Item -LiteralPath $dest -Destination (Join-Path $volBackup $item.Name) -Force
      }}
      Move-Item -LiteralPath $item.FullName -Destination $dest -Force
      $replaced += $item.Name
    }}
  }} catch {{
    foreach ($name in $replaced) {{
      $bad = Join-Path $installDir $name
      if (Test-Path -LiteralPath $bad) {{
        Remove-Item -LiteralPath $bad -Recurse -Force -ErrorAction SilentlyContinue
      }}
    }}
    foreach ($bk in (Get-ChildItem -LiteralPath $volBackup -Force -ErrorAction SilentlyContinue)) {{
      Move-Item -LiteralPath $bk.FullName -Destination (Join-Path $installDir $bk.Name) -Force -ErrorAction SilentlyContinue
    }}
    throw
  }}
  Remove-Item -LiteralPath $volBackup -Recurse -Force -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath $volStage -Recurse -Force -ErrorAction SilentlyContinue
  if (Test-Path $exePath) {{
    Start-Process -FilePath $exePath -WorkingDirectory $installDir
  }}
}} finally {{
  Remove-Item -LiteralPath $volStage -Recurse -Force -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath $workspaceDir -Recurse -Force -ErrorAction SilentlyContinue
}}
"#,
                zip_path = ps_single_quote(downloaded_file),
                install_dir = ps_single_quote(install_dir),
                exe_path = ps_single_quote(exe_path),
                workspace = ps_single_quote(&workspace),
            ),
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

        workspace_guard.disarm();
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

        let pid = std::process::id();
        // Stage and validate directly on the destination volume before touching the live .app,
        // so the final replacement is a same-filesystem atomic rename.
        let vol_stage_dir = parent_dir.join(format!(".zoot-update-stage-{pid}"));
        let mut vol_stage_guard = TempPathGuard::dir(vol_stage_dir.clone());
        if vol_stage_dir.exists() {
            let _ = fs::remove_dir_all(&vol_stage_dir);
        }
        fs::create_dir_all(&vol_stage_dir)?;

        let status = Command::new("tar")
            .arg("-xzf")
            .arg(downloaded_file)
            .arg("-C")
            .arg(&vol_stage_dir)
            .status()?;
        if !status.success() {
            return Err(UpdaterError::Extract(format!(
                "tar exited with status {status}"
            )));
        }
        let staged_app = vol_stage_dir.join("ZOOT.app");
        let staged_bin = staged_app.join("Contents/MacOS/ZOOT");
        if !staged_bin.is_file() {
            return Err(UpdaterError::Extract(
                "extracted archive does not contain ZOOT.app/Contents/MacOS/ZOOT".to_string(),
            ));
        }

        let backup_app = parent_dir.join(format!(".ZOOT.app.bak-{pid}"));
        let script_path = workspace.join("apply-update.sh");
        let script = format!(
            r#"#!/bin/sh
set -eu
APP_PID={pid}
STAGED_APP={staged}
VOL_STAGE={vol_stage}
TARGET_APP={target}
BACKUP_APP={backup}
WORKSPACE_DIR={workspace}

cleanup() {{
  rm -rf "$VOL_STAGE" "$WORKSPACE_DIR"
}}
trap cleanup EXIT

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

open -n "$TARGET_APP"
"#,
            staged = sh_single_quote(&staged_app),
            vol_stage = sh_single_quote(&vol_stage_dir),
            target = sh_single_quote(app_bundle),
            backup = sh_single_quote(&backup_app),
            workspace = sh_single_quote(&workspace),
        );

        fs::write(&script_path, script)?;
        Command::new("sh")
            .arg(&script_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;

        vol_stage_guard.disarm();
        workspace_guard.disarm();
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (downloaded_file, kind, &workspace_guard);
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
        assert!(!is_newer_version(
            "0.1.4-rc.1",
            "0.1.4-18446744073709551616"
        ));
        assert!(is_newer_version("0.1.4-18446744073709551616", "0.1.4-rc.1"));
        assert!(is_newer_version("0.1.4-2", "0.1.4-18446744073709551616"));
        assert!(!is_newer_version("0.1.4", "v0.1.4"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
        assert!(!is_newer_version("0.1.4", "v0.1.4-rc.1"));
        assert!(!is_newer_version("0.1.3", "not-a-version"));
        assert!(SemVer::parse("0.1.4-rc.01").is_none());
        assert!(SemVer::parse("01.1.4").is_none());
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
    fn selects_correct_asset_without_cross_substitution() {
        let setup_only = vec![asset("ZOOT-Setup-0.2.0-x64.exe")];
        let portable_only = vec![asset("ZOOT-Portable-0.2.0-x64.zip")];
        let arm64_only = vec![asset("ZOOT-0.2.0-macOS-aarch64.tar.gz")];

        let installer = InstallTarget::WindowsInstaller {
            install_dir: PathBuf::from("C:/My Apps/ZOOT"),
            exe_path: PathBuf::from("C:/My Apps/ZOOT/ZOOT.exe"),
        };
        let portable = InstallTarget::WindowsPortable {
            install_dir: PathBuf::from("C:/ZOOT-portable"),
            exe_path: PathBuf::from("C:/ZOOT-portable/ZOOT.exe"),
        };
        let mac_bundle = InstallTarget::MacOsBundle {
            app_bundle: PathBuf::from("/Applications/ZOOT.app"),
        };

        assert_eq!(
            select_asset_for_target(&setup_only, &installer, "windows", "x86_64").map(|(_, k)| k),
            Some(PlatformAssetKind::WindowsInstaller)
        );
        assert!(select_asset_for_target(&portable_only, &installer, "windows", "x86_64").is_none());
        assert_eq!(
            select_asset_for_target(&portable_only, &portable, "windows", "x86_64").map(|(_, k)| k),
            Some(PlatformAssetKind::WindowsPortableZip)
        );
        assert!(select_asset_for_target(&setup_only, &portable, "windows", "x86_64").is_none());

        assert!(select_asset_for_target(&arm64_only, &mac_bundle, "macos", "x86_64").is_none());
        assert_eq!(
            select_asset_for_target(&arm64_only, &mac_bundle, "macos", "aarch64").map(|(_, k)| k),
            Some(PlatformAssetKind::MacOsTarGz)
        );

        let universal = vec![
            asset("ZOOT-0.2.0-macOS-universal.dmg"),
            asset("ZOOT-0.2.0-macOS-universal.tar.gz"),
        ];
        let (mac_asset, kind_mac) =
            select_asset_for_target(&universal, &mac_bundle, "macos", "x86_64").unwrap();
        assert_eq!(kind_mac, PlatformAssetKind::MacOsTarGz);
        assert_eq!(mac_asset.name, "ZOOT-0.2.0-macOS-universal.tar.gz");
    }

    #[test]
    fn evaluates_release_requires_checksum_for_auto_install() {
        let mut no_digest = asset("ZOOT-0.2.0-macOS-universal.tar.gz");
        no_digest.digest = None;

        let release = GitHubRelease {
            tag_name: "v0.2.0".to_string(),
            name: "ZOOT v0.2.0".to_string(),
            body: "Added auto-updater".to_string(),
            html_url: "https://github.com/OmSonone/ZOOTArknights/releases/tag/v0.2.0".to_string(),
            published_at: Some("2026-12-13T10:00:00Z".to_string()),
            draft: false,
            prerelease: false,
            assets: vec![no_digest],
        };

        let mac_bundle = InstallTarget::MacOsBundle {
            app_bundle: PathBuf::from("/Applications/ZOOT.app"),
        };

        let res = evaluate_release("0.1.3", &release, &mac_bundle, "macos", "aarch64").unwrap();
        match res {
            UpdateCheckResult::Available(info) => {
                assert_eq!(info.latest_version, "0.2.0");
                assert!(!info.can_auto_install(&mac_bundle));
            }
            UpdateCheckResult::UpToDate { .. } => panic!("expected update to be available"),
        }
    }
}
