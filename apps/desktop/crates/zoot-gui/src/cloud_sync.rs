//! Desktop cloud-sync controller mirroring `src/state/cloud.tsx`.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zoot_core::cloud::{
    CloudSession, OAuthProvider, PendingOAuth, RemoteSave, SupabaseConfig, clear_cloud_session,
    discover_supabase_config, exchange_oauth_redirect, load_cloud_session, pull_remote_save,
    push_remote_save, save_cloud_session, start_deep_link_oauth,
};
use zoot_core::storage::serialize_save;
use zoot_core::types::AppState;

const PUSH_DELAY: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudStatus {
    Disabled,
    SignedOut,
    SigningIn,
    Syncing,
    Synced,
    Conflict,
    Error,
}

impl CloudStatus {
    pub fn label(self) -> &'static str {
        match self {
            CloudStatus::Disabled => "Not configured",
            CloudStatus::SignedOut => "Local only",
            CloudStatus::SigningIn => "Signing in…",
            CloudStatus::Syncing => "Syncing…",
            CloudStatus::Synced => "Synced",
            CloudStatus::Conflict => "Needs your choice",
            CloudStatus::Error => "Sync failed",
        }
    }
}

pub enum ConflictChoice {
    UseCloud,
    UseLocal,
}

enum WorkerMsg {
    SignedIn(Result<CloudSession, String>),
    Reconciled(Result<Box<ReconcileOutcome>, String>),
    Pushed(Result<(CloudSession, String), String>),
}

enum ReconcileOutcome {
    SyncedNoop {
        session: CloudSession,
        json: String,
    },
    AdoptRemote {
        session: CloudSession,
        remote: RemoteSave,
    },
    PushedLocal {
        session: CloudSession,
        json: String,
    },
    Conflict {
        session: CloudSession,
        remote: RemoteSave,
    },
}

pub struct CloudController {
    pub config: Option<SupabaseConfig>,
    pub session: Option<CloudSession>,
    pub status: CloudStatus,
    pub last_synced: Option<Instant>,
    pub conflict: Option<RemoteSave>,
    pub oauth_hint: Option<String>,
    session_path: Option<PathBuf>,
    synced_json: Option<String>,
    pending_push_at: Option<Instant>,
    rx: Option<mpsc::Receiver<WorkerMsg>>,
    cancel_flag: Option<Arc<AtomicBool>>,
    pending_verifier: Option<String>,
    last_auth_url: Option<String>,
}

fn is_empty_state(state: &AppState) -> bool {
    state.roster.is_empty() && state.goals.is_empty() && state.depot.is_empty()
}

impl CloudController {
    pub fn new(session_path: Option<PathBuf>, initial_state: &AppState) -> Self {
        let config = discover_supabase_config();
        let session = session_path.as_deref().and_then(load_cloud_session);
        let status = match (&config, &session) {
            (None, _) => CloudStatus::Disabled,
            (Some(_), None) => CloudStatus::SignedOut,
            (Some(_), Some(_)) => CloudStatus::Syncing,
        };

        let mut ctrl = Self {
            config,
            session,
            status,
            last_synced: None,
            conflict: None,
            oauth_hint: None,
            session_path,
            synced_json: None,
            pending_push_at: None,
            rx: None,
            cancel_flag: None,
            pending_verifier: None,
            last_auth_url: None,
        };

        if ctrl.config.is_some() && ctrl.session.is_some() {
            ctrl.start_reconcile(initial_state);
        }
        ctrl
    }

    pub fn is_enabled(&self) -> bool {
        self.config.is_some()
    }

    pub fn start_sign_in(&mut self, provider: OAuthProvider) -> Result<(), String> {
        let Some(cfg) = self.config.clone() else {
            return Err("Supabase URL / anon key not configured.".into());
        };
        if let Some(flag) = self.cancel_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.rx = None;

        if std::env::var_os("ZOOT_OAUTH_DEEPLINK").is_some() {
            let dl = start_deep_link_oauth(&cfg, provider).map_err(|e| e.to_string())?;
            self.oauth_hint = Some(format!(
                "Waiting for {} sign-in in browser (callback: {}).",
                provider.label(),
                dl.redirect_url
            ));
            self.pending_verifier = Some(dl.verifier);
            self.last_auth_url = Some(dl.auth_url.clone());

            if let Err(err) = webbrowser::open(&dl.auth_url) {
                self.cancel_sign_in();
                return Err(format!("Could not open browser: {err}"));
            }

            self.status = CloudStatus::SigningIn;
            return Ok(());
        }

        let pending = PendingOAuth::start(cfg, provider).map_err(|e| e.to_string())?;
        let auth_url = pending.auth_url.clone();
        let redirect_url = pending.redirect_url.clone();
        let verifier = pending.verifier().to_string();
        let cancel = pending.cancel_handle();

        self.oauth_hint = Some(format!(
            "Waiting for {} sign-in in browser (callback: {}).",
            provider.label(),
            redirect_url
        ));
        self.pending_verifier = Some(verifier);
        self.last_auth_url = Some(auth_url.clone());
        self.cancel_flag = Some(cancel);

        if let Err(err) = webbrowser::open(&auth_url) {
            self.cancel_sign_in();
            return Err(format!("Could not open browser: {err}"));
        }

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.status = CloudStatus::SigningIn;
        std::thread::spawn(move || {
            let res = pending.wait_and_exchange().map_err(|e| e.to_string());
            let _ = tx.send(WorkerMsg::SignedIn(res));
        });
        Ok(())
    }

    pub fn cancel_sign_in(&mut self) {
        if let Some(flag) = self.cancel_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.rx = None;
        self.pending_verifier = None;
        self.last_auth_url = None;
        self.oauth_hint = None;
        if self.session.is_none() {
            self.status = if self.config.is_some() {
                CloudStatus::SignedOut
            } else {
                CloudStatus::Disabled
            };
        }
    }

    pub fn reopen_auth_browser(&self) -> Result<(), String> {
        let Some(url) = &self.last_auth_url else {
            return Err("No active sign-in URL to open.".into());
        };
        webbrowser::open(url).map_err(|e| format!("Could not open browser: {e}"))
    }

    pub fn complete_manual_redirect(&mut self, raw_input: &str) -> Result<(), String> {
        let Some(cfg) = self.config.clone() else {
            return Err("Supabase URL / anon key not configured.".into());
        };
        let Some(verifier) = self.pending_verifier.clone() else {
            return Err("Start sign-in first before completing the redirect.".into());
        };
        let trimmed = raw_input.trim().to_string();
        if trimmed.is_empty() {
            return Err("Paste the redirected URL (or code) from your browser.".into());
        }

        if let Some(flag) = self.cancel_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.status = CloudStatus::SigningIn;
        self.oauth_hint = Some("Completing sign-in…".into());
        std::thread::spawn(move || {
            let res = exchange_oauth_redirect(&cfg, &verifier, &trimmed).map_err(|e| e.to_string());
            let _ = tx.send(WorkerMsg::SignedIn(res));
        });
        Ok(())
    }

    pub fn start_reconcile(&mut self, local_state: &AppState) {
        let (Some(cfg), Some(session)) = (self.config.clone(), self.session.clone()) else {
            return;
        };
        if matches!(self.status, CloudStatus::SigningIn) || self.rx.is_some() {
            return;
        }
        self.pending_push_at = None;
        self.status = CloudStatus::Syncing;
        let local = local_state.clone();
        let last_synced_json = self.synced_json.clone();

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let res = (|| -> Result<ReconcileOutcome, String> {
                let (fresh_sess, remote_opt) =
                    pull_remote_save(&cfg, &session).map_err(|e| e.to_string())?;
                let local_json = serialize_save(&local).map_err(|e| e.to_string())?;
                let Some(remote) = remote_opt else {
                    let pushed_sess =
                        push_remote_save(&cfg, &fresh_sess, &local).map_err(|e| e.to_string())?;
                    return Ok(ReconcileOutcome::PushedLocal {
                        session: pushed_sess,
                        json: local_json,
                    });
                };
                let remote_json = serialize_save(&remote.state).map_err(|e| e.to_string())?;
                if remote_json == local_json {
                    return Ok(ReconcileOutcome::SyncedNoop {
                        session: fresh_sess,
                        json: local_json,
                    });
                }
                if is_empty_state(&local)
                    || last_synced_json.as_deref() == Some(local_json.as_str())
                {
                    return Ok(ReconcileOutcome::AdoptRemote {
                        session: fresh_sess,
                        remote,
                    });
                }
                if let Some(prev) = &last_synced_json
                    && prev == &remote_json
                {
                    let pushed_sess =
                        push_remote_save(&cfg, &fresh_sess, &local).map_err(|e| e.to_string())?;
                    return Ok(ReconcileOutcome::PushedLocal {
                        session: pushed_sess,
                        json: local_json,
                    });
                }
                Ok(ReconcileOutcome::Conflict {
                    session: fresh_sess,
                    remote,
                })
            })();
            let _ = tx.send(WorkerMsg::Reconciled(res.map(Box::new)));
        });
    }

    pub fn notify_local_change(&mut self) {
        if self.config.is_some()
            && self.session.is_some()
            && self.status != CloudStatus::Conflict
            && self.status != CloudStatus::SigningIn
        {
            self.pending_push_at = Some(Instant::now() + PUSH_DELAY);
        }
    }

    pub fn resolve_conflict(
        &mut self,
        choice: ConflictChoice,
        local_state: &AppState,
    ) -> Option<AppState> {
        let remote = self.conflict.take()?;
        match choice {
            ConflictChoice::UseCloud => {
                self.synced_json = serialize_save(&remote.state).ok();
                self.last_synced = Some(Instant::now());
                self.status = CloudStatus::Synced;
                Some(remote.state)
            }
            ConflictChoice::UseLocal => {
                self.push_now(local_state);
                None
            }
        }
    }

    fn push_now(&mut self, local_state: &AppState) {
        let (Some(cfg), Some(session)) = (self.config.clone(), self.session.clone()) else {
            return;
        };
        let local = local_state.clone();
        self.status = CloudStatus::Syncing;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let res = (|| -> Result<(CloudSession, String), String> {
                let json = serialize_save(&local).map_err(|e| e.to_string())?;
                let fresh = push_remote_save(&cfg, &session, &local).map_err(|e| e.to_string())?;
                Ok((fresh, json))
            })();
            let _ = tx.send(WorkerMsg::Pushed(res));
        });
    }

    pub fn sign_out(&mut self) {
        if let Some(flag) = self.cancel_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.session = None;
        self.synced_json = None;
        self.conflict = None;
        self.pending_push_at = None;
        self.last_synced = None;
        self.oauth_hint = None;
        self.pending_verifier = None;
        self.last_auth_url = None;
        self.rx = None;
        if let Some(p) = &self.session_path {
            clear_cloud_session(p);
        }
        self.status = if self.config.is_some() {
            CloudStatus::SignedOut
        } else {
            CloudStatus::Disabled
        };
    }

    /// Polls background auth/sync workers and debounced auto-push.
    /// Returns `(adopted_remote_state, optional_toast)`.
    pub fn poll(
        &mut self,
        ctx: &eframe::egui::Context,
        local_state: &AppState,
    ) -> (Option<AppState>, Option<String>) {
        let mut adopted: Option<AppState> = None;
        let mut toast: Option<String> = None;

        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(msg) => {
                    self.rx = None;
                    match msg {
                        WorkerMsg::SignedIn(res) => {
                            self.oauth_hint = None;
                            self.cancel_flag = None;
                            self.pending_verifier = None;
                            self.last_auth_url = None;
                            match res {
                                Ok(sess) => {
                                    if let Some(p) = &self.session_path {
                                        let _ = save_cloud_session(p, &sess);
                                    }
                                    self.session = Some(sess);
                                    self.status = CloudStatus::SignedOut;
                                    self.start_reconcile(local_state);
                                    ctx.send_viewport_cmd(
                                        eframe::egui::ViewportCommand::Minimized(false),
                                    );
                                    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Focus);
                                    toast = Some("Signed in to cloud sync".to_string());
                                }
                                Err(err) => {
                                    self.status = CloudStatus::Error;
                                    toast = Some(format!("Sign-in failed: {err}"));
                                }
                            }
                        }
                        WorkerMsg::Reconciled(res) => match res.map(|b| *b) {
                            Ok(ReconcileOutcome::SyncedNoop { session, json }) => {
                                self.persist_session(session);
                                self.synced_json = Some(json);
                                self.last_synced = Some(Instant::now());
                                self.status = CloudStatus::Synced;
                            }
                            Ok(ReconcileOutcome::PushedLocal { session, json }) => {
                                self.persist_session(session);
                                self.synced_json = Some(json);
                                self.last_synced = Some(Instant::now());
                                self.status = CloudStatus::Synced;
                            }
                            Ok(ReconcileOutcome::AdoptRemote { session, remote }) => {
                                self.persist_session(session);
                                self.synced_json = serialize_save(&remote.state).ok();
                                self.last_synced = Some(Instant::now());
                                self.status = CloudStatus::Synced;
                                adopted = Some(remote.state);
                                toast = Some("Loaded save from cloud".to_string());
                            }
                            Ok(ReconcileOutcome::Conflict { session, remote }) => {
                                self.persist_session(session);
                                self.conflict = Some(remote);
                                self.status = CloudStatus::Conflict;
                            }
                            Err(err) => {
                                self.status = CloudStatus::Error;
                                toast = Some(format!("Cloud sync failed: {err}"));
                            }
                        },
                        WorkerMsg::Pushed(res) => match res {
                            Ok((session, json)) => {
                                self.persist_session(session);
                                self.synced_json = Some(json);
                                self.last_synced = Some(Instant::now());
                                self.status = CloudStatus::Synced;
                            }
                            Err(err) => {
                                self.status = CloudStatus::Error;
                                toast = Some(format!("Cloud push failed: {err}"));
                            }
                        },
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.rx = None;
                    if matches!(self.status, CloudStatus::SigningIn | CloudStatus::Syncing) {
                        self.status = CloudStatus::Error;
                    }
                }
            }
        }

        if let Some(due) = self.pending_push_at
            && self.rx.is_none()
            && self.status != CloudStatus::Conflict
        {
            if Instant::now() >= due {
                self.pending_push_at = None;
                let current_json = serialize_save(local_state).ok();
                if current_json.is_some() && current_json != self.synced_json {
                    self.push_now(local_state);
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }

        (adopted, toast)
    }

    fn persist_session(&mut self, session: CloudSession) {
        if let Some(p) = &self.session_path {
            let _ = save_cloud_session(p, &session);
        }
        self.session = Some(session);
    }
}
