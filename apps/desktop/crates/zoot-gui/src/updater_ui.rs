//! Desktop in-app GitHub Releases auto-update controller and progress state.

use eframe::egui;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zoot_core::updater::{
    DownloadProgress, InstallTarget, UpdateCheckResult, UpdateInfo, check_for_updates,
    detect_install_target, download_update, launch_update_installer,
};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub enum UpdateStatus {
    Idle,
    UpToDate,
    Available(UpdateInfo),
    Downloading {
        info: UpdateInfo,
        downloaded: u64,
        total: Option<u64>,
    },
    Installing(String),
    Error(String),
}

impl UpdateStatus {
    pub fn is_installing_or_downloading(&self) -> bool {
        matches!(self, Self::Downloading { .. } | Self::Installing(_))
    }
}

pub enum UpdatePollOutcome {
    None,
    Toast(String),
    QuitToApply,
}

enum UpdateMsg {
    Checked {
        manual: bool,
        result: Result<UpdateCheckResult, String>,
    },
    Progress(DownloadProgress),
    ReadyToInstall(String),
    InstallFailed(Box<UpdateInfo>, String),
}

pub struct UpdateController {
    pub status: UpdateStatus,
    pub is_checking: bool,
    pub check_error: Option<String>,
    pub modal_open: bool,
    pub target: InstallTarget,
    pub last_checked: Option<Instant>,
    rx: Option<mpsc::Receiver<UpdateMsg>>,
}

impl UpdateController {
    pub fn new(auto_check: bool, ctx: &egui::Context) -> Self {
        let mut ctrl = Self {
            status: UpdateStatus::Idle,
            is_checking: false,
            check_error: None,
            modal_open: false,
            target: detect_install_target(),
            last_checked: None,
            rx: None,
        };
        if auto_check {
            ctrl.start_check(false, ctx);
        }
        ctrl
    }

    pub fn is_busy(&self) -> bool {
        self.is_checking || self.status.is_installing_or_downloading()
    }

    pub fn available_update(&self) -> Option<&UpdateInfo> {
        match &self.status {
            UpdateStatus::Available(info) | UpdateStatus::Downloading { info, .. } => Some(info),
            _ => None,
        }
    }

    pub fn can_install_update(&self) -> bool {
        self.available_update()
            .is_some_and(|info| info.can_auto_install(&self.target))
    }

    pub fn badge_label(&self) -> &'static str {
        if self.is_checking {
            return "Checking…";
        }
        match &self.status {
            UpdateStatus::Idle => "Not checked",
            UpdateStatus::UpToDate => "Up to date",
            UpdateStatus::Available(_) => {
                if self.can_install_update() {
                    "Update ready"
                } else {
                    "Update available"
                }
            }
            UpdateStatus::Downloading { .. } => "Downloading…",
            UpdateStatus::Installing(_) => "Restarting…",
            UpdateStatus::Error(_) => "Check failed",
        }
    }

    pub fn start_check(&mut self, manual: bool, ctx: &egui::Context) {
        if self.is_busy() {
            return;
        }
        // Preserve any previously discovered update while checking so transient network/rate-limit
        // failures never take away the install action.
        self.is_checking = true;
        self.check_error = None;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ui_ctx = ctx.clone();

        std::thread::spawn(move || {
            let res = check_for_updates(CURRENT_VERSION).map_err(|e| e.to_string());
            let _ = tx.send(UpdateMsg::Checked {
                manual,
                result: res,
            });
            ui_ctx.request_repaint();
        });
    }

    pub fn start_install(&mut self, ctx: &egui::Context) {
        let info = match &self.status {
            UpdateStatus::Available(i) => i.clone(),
            _ => return,
        };
        if !info.can_auto_install(&self.target) {
            let reason = if !self.target.can_auto_apply() {
                self.target.description().to_string()
            } else if info.asset.is_none() || info.asset_kind.is_none() {
                "No downloadable installer/archive was attached to this release for this platform."
                    .to_string()
            } else {
                "Release asset is missing a SHA-256 digest required for automatic installation."
                    .to_string()
            };
            self.check_error = Some(reason);
            return;
        }
        let Some(asset) = info.asset.clone() else {
            return;
        };
        let Some(kind) = info.asset_kind else {
            return;
        };

        let target = self.target.clone();
        self.check_error = None;
        self.status = UpdateStatus::Downloading {
            info: info.clone(),
            downloaded: 0,
            total: (asset.size > 0).then_some(asset.size),
        };

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ui_ctx = ctx.clone();

        std::thread::spawn(move || {
            let mut last_emit = Instant::now() - Duration::from_secs(1);
            let downloaded = download_update(&asset, |prog| {
                let done = prog.total_bytes.is_some_and(|t| prog.downloaded_bytes >= t);
                if done || last_emit.elapsed() >= Duration::from_millis(80) {
                    last_emit = Instant::now();
                    let _ = tx.send(UpdateMsg::Progress(prog));
                    ui_ctx.request_repaint();
                }
            });

            match downloaded {
                Ok(path) => match launch_update_installer(&path, kind, &target) {
                    Ok(()) => {
                        let _ = tx.send(UpdateMsg::ReadyToInstall(info.latest_version.clone()));
                    }
                    Err(err) => {
                        let _ = tx.send(UpdateMsg::InstallFailed(Box::new(info), err.to_string()));
                    }
                },
                Err(err) => {
                    let _ = tx.send(UpdateMsg::InstallFailed(Box::new(info), err.to_string()));
                }
            }
            ui_ctx.request_repaint();
        });
    }

    pub fn poll(&mut self, _ctx: &egui::Context) -> UpdatePollOutcome {
        let mut outcome = UpdatePollOutcome::None;
        let mut clear_rx = false;

        if let Some(rx) = &self.rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    UpdateMsg::Checked { manual, result } => {
                        self.last_checked = Some(Instant::now());
                        self.is_checking = false;
                        clear_rx = true;
                        match result {
                            Ok(UpdateCheckResult::UpToDate { .. }) => {
                                self.status = UpdateStatus::UpToDate;
                                self.check_error = None;
                                if manual {
                                    outcome = UpdatePollOutcome::Toast(format!(
                                        "ZOOT v{CURRENT_VERSION} is up to date"
                                    ));
                                }
                            }
                            Ok(UpdateCheckResult::Available(info)) => {
                                let info = *info;
                                let ver = info.latest_version.clone();
                                let can_install = info.can_auto_install(&self.target);
                                self.status = UpdateStatus::Available(info);
                                self.check_error = None;
                                outcome = UpdatePollOutcome::Toast(if can_install {
                                    format!(
                                        "ZOOT v{ver} is ready to install — click Update in the sidebar or Profile"
                                    )
                                } else {
                                    format!(
                                        "ZOOT v{ver} is available on GitHub — open from the sidebar or Profile"
                                    )
                                });
                            }
                            Err(err) => {
                                if manual {
                                    self.check_error = Some(err.clone());
                                    if !matches!(self.status, UpdateStatus::Available(_)) {
                                        self.status = UpdateStatus::Error(err.clone());
                                    }
                                    outcome = UpdatePollOutcome::Toast(format!(
                                        "Update check failed: {err}"
                                    ));
                                } else if !matches!(self.status, UpdateStatus::Available(_)) {
                                    // Background startup checks stay quiet when offline/rate-limited.
                                    self.status = UpdateStatus::Idle;
                                }
                            }
                        }
                    }
                    UpdateMsg::Progress(prog) => {
                        if let UpdateStatus::Downloading {
                            downloaded, total, ..
                        } = &mut self.status
                        {
                            *downloaded = prog.downloaded_bytes;
                            *total = prog.total_bytes;
                        }
                    }
                    UpdateMsg::ReadyToInstall(ver) => {
                        clear_rx = true;
                        self.status = UpdateStatus::Installing(ver);
                        outcome = UpdatePollOutcome::QuitToApply;
                    }
                    UpdateMsg::InstallFailed(info, err) => {
                        clear_rx = true;
                        self.status = UpdateStatus::Available(*info);
                        self.check_error = Some(err.clone());
                        outcome = UpdatePollOutcome::Toast(format!("Update failed: {err}"));
                    }
                }
            }
        }

        if clear_rx {
            self.rx = None;
        }
        outcome
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const KIB: f64 = 1024.0;
    if bytes as f64 >= MIB {
        format!("{:.1} MB", bytes as f64 / MIB)
    } else {
        format!("{:.0} KB", (bytes as f64 / KIB).max(1.0))
    }
}

pub fn format_download_progress(
    version: &str,
    downloaded: u64,
    total: Option<u64>,
) -> (f32, String) {
    let frac = total
        .filter(|&t| t > 0)
        .map(|t| (downloaded as f32 / t as f32).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let label = match total {
        Some(t) if t > 0 => format!(
            "Downloading v{version}: {} / {}",
            format_bytes(downloaded),
            format_bytes(t)
        ),
        _ => format!("Downloading v{version}: {}", format_bytes(downloaded)),
    };
    (frac, label)
}
