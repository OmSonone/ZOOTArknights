//! Supabase cloud sync + Google / Discord OAuth PKCE client (`src/lib/supabase.ts` + `src/state/cloud.tsx`).

use crate::storage::normalize_state;
use crate::types::AppState;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;
use url::Url;
use uuid::Uuid;

const HTTP_TIMEOUT: Duration = Duration::from_secs(20);
const OAUTH_WAIT_TIMEOUT: Duration = Duration::from_secs(180);
pub const DEEP_LINK_REDIRECT_URL: &str = "zoot://auth/callback";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupabaseConfig {
    pub url: String,
    pub anon_key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OAuthProvider {
    Google,
    Discord,
}

impl OAuthProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            OAuthProvider::Google => "google",
            OAuthProvider::Discord => "discord",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            OAuthProvider::Google => "Google",
            OAuthProvider::Discord => "Discord",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudUser {
    pub id: String,
    pub email: Option<String>,
    pub name: Option<String>,
    pub avatar: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudSession {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
    pub user: CloudUser,
}

#[derive(Debug, Clone)]
pub struct RemoteSave {
    pub state: AppState,
    pub updated_at: String,
}

#[derive(Debug, Error)]
pub enum CloudError {
    #[error("cloud sync is not configured (missing VITE_SUPABASE_URL / VITE_SUPABASE_ANON_KEY)")]
    NotConfigured,
    #[error("sign-in cancelled")]
    Cancelled,
    #[error("{0}")]
    Message(String),
    #[error("network error: {0}")]
    Http(String),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn format_iso8601_utc(secs: u64) -> String {
    let s = secs as i64;
    let sod = s.rem_euclid(86_400);
    let hour = sod / 3600;
    let min = (sod % 3600) / 60;
    let sec = sod % 60;

    let z = s.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}.000Z")
}

pub fn parse_env_text(text: &str) -> (Option<String>, Option<String>) {
    let mut url = None;
    let mut key = None;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let v = v
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .trim()
            .to_string();
        if v.is_empty() {
            continue;
        }
        if k == "VITE_SUPABASE_URL" || k == "ZOOT_SUPABASE_URL" {
            url = Some(v);
        } else if k == "VITE_SUPABASE_ANON_KEY" || k == "ZOOT_SUPABASE_ANON_KEY" {
            key = Some(v);
        }
    }
    (url, key)
}

/// Discovers Supabase URL & anon key from environment variables or `.env.local` / `.env`.
pub fn discover_supabase_config() -> Option<SupabaseConfig> {
    let mut url = std::env::var("ZOOT_SUPABASE_URL")
        .ok()
        .or_else(|| std::env::var("VITE_SUPABASE_URL").ok())
        .filter(|s| !s.trim().is_empty());
    let mut key = std::env::var("ZOOT_SUPABASE_ANON_KEY")
        .ok()
        .or_else(|| std::env::var("VITE_SUPABASE_ANON_KEY").ok())
        .filter(|s| !s.trim().is_empty());

    if let (Some(u), Some(k)) = (&url, &key) {
        return Some(SupabaseConfig {
            url: u.trim_end_matches('/').to_string(),
            anon_key: k.clone(),
        });
    }

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        roots.extend(cwd.ancestors().take(5).map(Path::to_path_buf));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(p) = exe.parent()
    {
        roots.extend(p.ancestors().take(6).map(Path::to_path_buf));
    }

    for root in roots {
        for name in [".env.local", ".env"] {
            let candidate = root.join(name);
            if let Ok(text) = fs::read_to_string(&candidate) {
                let (u, k) = parse_env_text(&text);
                if url.is_none() {
                    url = u;
                }
                if key.is_none() {
                    key = k;
                }
                if let (Some(u), Some(k)) = (&url, &key) {
                    return Some(SupabaseConfig {
                        url: u.trim_end_matches('/').to_string(),
                        anon_key: k.clone(),
                    });
                }
            }
        }
    }

    if let (Some(u), Some(k)) = (
        option_env!("ZOOT_BUNDLED_SUPABASE_URL"),
        option_env!("ZOOT_BUNDLED_SUPABASE_ANON_KEY"),
    ) && !u.trim().is_empty()
        && !k.trim().is_empty()
    {
        return Some(SupabaseConfig {
            url: u.trim_end_matches('/').to_string(),
            anon_key: k.to_string(),
        });
    }

    None
}

pub fn pkce_pair() -> (String, String) {
    let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(hasher.finalize());
    (verifier, challenge)
}

fn build_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .http_status_as_error(false)
        .build()
        .new_agent()
}

fn parse_session(val: &Value) -> Result<CloudSession, CloudError> {
    let access_token = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| CloudError::Message("Auth response missing access_token.".into()))?
        .to_string();
    let refresh_token = val
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let expires_in = val
        .get("expires_in")
        .and_then(|v| v.as_u64())
        .unwrap_or(3600);
    let expires_at = val
        .get("expires_at")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| unix_secs() + expires_in);

    let user_val = val
        .get("user")
        .ok_or_else(|| CloudError::Message("Auth response missing user object.".into()))?;
    let user = parse_user(user_val)?;

    Ok(CloudSession {
        access_token,
        refresh_token,
        expires_at,
        user,
    })
}

fn parse_user(user_val: &Value) -> Result<CloudUser, CloudError> {
    let id = user_val
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| CloudError::Message("User missing id.".into()))?
        .to_string();
    let email = user_val
        .get("email")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from);
    let meta = user_val.get("user_metadata").and_then(|v| v.as_object());
    let name = meta
        .and_then(|m| {
            m.get("full_name")
                .or_else(|| m.get("name"))
                .or_else(|| m.get("user_name"))
        })
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from);
    let avatar = meta
        .and_then(|m| m.get("avatar_url"))
        .and_then(|v| v.as_str())
        .filter(|s| s.starts_with("https://"))
        .map(String::from);

    Ok(CloudUser {
        id,
        email,
        name,
        avatar,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OAuthCallbackPayload {
    Code(String),
    Implicit {
        access_token: String,
        refresh_token: String,
    },
}

/// Parses a redirected OAuth URL (query `?code=`, hash `#access_token=`, or bare code).
pub fn parse_oauth_redirect(raw: &str) -> Result<OAuthCallbackPayload, CloudError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CloudError::Message(
            "Paste the redirected URL (or code) from your browser.".into(),
        ));
    }

    let normalized = if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("zoot://")
    {
        trimmed.to_string()
    } else if trimmed.starts_with('/') || trimmed.starts_with('?') || trimmed.starts_with('#') {
        format!("http://localhost{trimmed}")
    } else if trimmed.contains("code=")
        || trimmed.contains("access_token=")
        || trimmed.contains("error=")
    {
        format!("http://localhost/?{}", trimmed.trim_start_matches('?'))
    } else {
        // Bare PKCE authorization code pasted directly.
        return Ok(OAuthCallbackPayload::Code(trimmed.to_string()));
    };

    let url = Url::parse(&normalized)
        .map_err(|e| CloudError::Message(format!("Invalid redirect URL: {e}")))?;

    let mut params: std::collections::HashMap<String, String> =
        url.query_pairs().into_owned().collect();

    if let Some(frag) = url.fragment()
        && let Ok(frag_url) = Url::parse(&format!("http://localhost/?{frag}"))
    {
        for (k, v) in frag_url.query_pairs() {
            params
                .entry(k.into_owned())
                .or_insert_with(|| v.into_owned());
        }
    }

    if let Some(err) = params
        .get("error_description")
        .or_else(|| params.get("error"))
    {
        return Err(CloudError::Message(err.clone()));
    }

    if let Some(code) = params.get("code").filter(|s| !s.is_empty()) {
        return Ok(OAuthCallbackPayload::Code(code.clone()));
    }

    if let Some(at) = params.get("access_token").filter(|s| !s.is_empty()) {
        let rt = params.get("refresh_token").cloned().unwrap_or_default();
        return Ok(OAuthCallbackPayload::Implicit {
            access_token: at.clone(),
            refresh_token: rt,
        });
    }

    Err(CloudError::Message(
        "The pasted URL does not contain an OAuth code or access_token.".into(),
    ))
}

fn bind_oauth_listeners() -> Result<(Vec<TcpListener>, u16), CloudError> {
    for port in [5173u16, 4173, 54321, 0] {
        let v4_addr = SocketAddr::from(([127, 0, 0, 1], port));
        let Ok(v4) = TcpListener::bind(v4_addr) else {
            continue;
        };
        let bound_port = v4.local_addr()?.port();
        let v6_addr = SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], bound_port));
        match TcpListener::bind(v6_addr) {
            Ok(v6) => {
                v4.set_nonblocking(true)?;
                v6.set_nonblocking(true)?;
                return Ok((vec![v4, v6], bound_port));
            }
            Err(e) if port != 0 && e.kind() == std::io::ErrorKind::AddrInUse => {
                // Another process holds IPv6 `localhost` on this fixed port; try next port
                // so the browser won't connect to the wrong listener on Windows.
                continue;
            }
            Err(_) => {
                v4.set_nonblocking(true)?;
                return Ok((vec![v4], bound_port));
            }
        }
    }
    Err(CloudError::Message(
        "Could not bind a local callback port for OAuth sign-in.".into(),
    ))
}

fn read_http_request_head(stream: &mut TcpStream) -> String {
    // Windows Winsock listeners in non-blocking mode produce non-blocking accepted
    // sockets unless explicitly switched back to blocking before reading.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut data = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                data.extend_from_slice(&chunk[..n]);
                if data.windows(4).any(|w| w == b"\r\n\r\n") || data.len() >= 16384 {
                    break;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                break;
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&data).into_owned()
}

fn respond_html(stream: &mut TcpStream, status: &str, html: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

pub struct DeepLinkOAuth {
    pub auth_url: String,
    pub redirect_url: String,
    pub verifier: String,
}

fn build_oauth_authorize_url(
    config: &SupabaseConfig,
    provider: OAuthProvider,
    redirect_url: &str,
) -> Result<(String, String), CloudError> {
    let (verifier, challenge) = pkce_pair();
    let mut url = Url::parse(&format!("{}/auth/v1/authorize", config.url))
        .map_err(|e| CloudError::Message(format!("Invalid Supabase URL: {e}")))?;
    url.query_pairs_mut()
        .append_pair("provider", provider.as_str())
        .append_pair("redirect_to", redirect_url)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "s256");
    Ok((url.to_string(), verifier))
}

/// Starts a deep-link OAuth flow using `zoot://auth/callback`.
pub fn start_deep_link_oauth(
    config: &SupabaseConfig,
    provider: OAuthProvider,
) -> Result<DeepLinkOAuth, CloudError> {
    let redirect_url = DEEP_LINK_REDIRECT_URL.to_string();
    let (auth_url, verifier) = build_oauth_authorize_url(config, provider, &redirect_url)?;
    Ok(DeepLinkOAuth {
        auth_url,
        redirect_url,
        verifier,
    })
}

/// Starts a loopback OAuth listener. Callers open `auth_url` in the system browser
/// and wait on `wait_and_exchange()`.
pub struct PendingOAuth {
    pub auth_url: String,
    pub redirect_url: String,
    listeners: Vec<TcpListener>,
    config: SupabaseConfig,
    verifier: String,
    cancel: Arc<AtomicBool>,
}

impl PendingOAuth {
    pub fn start(config: SupabaseConfig, provider: OAuthProvider) -> Result<Self, CloudError> {
        let (listeners, port) = bind_oauth_listeners()?;
        let redirect_url = format!("http://localhost:{port}");
        let (auth_url, verifier) = build_oauth_authorize_url(&config, provider, &redirect_url)?;

        Ok(Self {
            auth_url,
            redirect_url,
            listeners,
            config,
            verifier,
            cancel: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn verifier(&self) -> &str {
        &self.verifier
    }

    pub fn cancel_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancel)
    }

    pub fn wait_and_exchange(self) -> Result<CloudSession, CloudError> {
        let deadline = std::time::Instant::now() + OAUTH_WAIT_TIMEOUT;
        let mut payload: Option<OAuthCallbackPayload> = None;

        'wait: while std::time::Instant::now() < deadline {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(CloudError::Cancelled);
            }

            let mut any_accepted = false;
            for listener in &self.listeners {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        any_accepted = true;
                        let req = read_http_request_head(&mut stream);
                        let first_line = req.lines().next().unwrap_or("");
                        let path_part = first_line.split_whitespace().nth(1).unwrap_or("/");

                        if path_part.starts_with("/favicon") {
                            respond_html(&mut stream, "404 Not Found", "");
                            continue;
                        }

                        match parse_oauth_redirect(path_part) {
                            Ok(parsed_payload) => {
                                payload = Some(parsed_payload);
                                respond_html(
                                    &mut stream,
                                    "200 OK",
                                    "<html><body style='font-family:sans-serif;background:#16191e;color:#eef1f6;padding:40px'><h2>Signed in to ZOOT</h2><p>You can close this browser tab and return to the ZOOT desktop app.</p></body></html>",
                                );
                                break 'wait;
                            }
                            Err(CloudError::Message(msg))
                                if path_part.contains("error=")
                                    || path_part.contains("error_description=") =>
                            {
                                respond_html(
                                    &mut stream,
                                    "400 Bad Request",
                                    "<html><body style='font-family:sans-serif;background:#16191e;color:#eef1f6;padding:40px'><h2>Sign-in cancelled or failed</h2><p>You can close this tab and return to ZOOT.</p></body></html>",
                                );
                                return Err(CloudError::Message(msg));
                            }
                            Err(_) => {
                                // Fallback page in case provider returned implicit hash fragment
                                respond_html(
                                    &mut stream,
                                    "200 OK",
                                    "<html><body style='font-family:sans-serif;background:#16191e;color:#eef1f6;padding:40px'><p>Completing sign-in…</p><script>if(location.hash&&location.hash.length>1){location.replace('/?'+location.hash.slice(1));}</script></body></html>",
                                );
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) => return Err(CloudError::Io(e)),
                }
            }

            if !any_accepted {
                std::thread::sleep(Duration::from_millis(60));
            }
        }

        drop(self.listeners);

        if let Some(cb) = payload {
            return exchange_oauth_payload(&self.config, &self.verifier, cb);
        }

        if self.cancel.load(Ordering::Relaxed) {
            return Err(CloudError::Cancelled);
        }

        Err(CloudError::Message(format!(
            "Timed out waiting for sign-in callback at {}. Make sure it is listed in your Supabase Redirect URLs.",
            self.redirect_url
        )))
    }
}

/// Exchanges a manually pasted redirect URL or bare authorization code for a cloud session.
pub fn exchange_oauth_redirect(
    config: &SupabaseConfig,
    verifier: &str,
    raw_url_or_code: &str,
) -> Result<CloudSession, CloudError> {
    let payload = parse_oauth_redirect(raw_url_or_code)?;
    exchange_oauth_payload(config, verifier, payload)
}

fn exchange_oauth_payload(
    config: &SupabaseConfig,
    verifier: &str,
    payload: OAuthCallbackPayload,
) -> Result<CloudSession, CloudError> {
    let agent = build_agent();
    match payload {
        OAuthCallbackPayload::Code(code) => {
            let body = serde_json::to_string(&json!({
                "auth_code": code,
                "code_verifier": verifier,
            }))?;
            let mut resp = agent
                .post(&format!("{}/auth/v1/token?grant_type=pkce", config.url))
                .header("apikey", &config.anon_key)
                .header("Content-Type", "application/json")
                .send(&body)
                .map_err(|e| CloudError::Http(e.to_string()))?;
            let status = resp.status().as_u16();
            let text = resp
                .body_mut()
                .read_to_string()
                .map_err(|e| CloudError::Http(e.to_string()))?;
            let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if !(200..300).contains(&status) {
                let msg = val
                    .get("error_description")
                    .or_else(|| val.get("msg"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Failed to exchange OAuth code.");
                return Err(CloudError::Message(msg.to_string()));
            }
            parse_session(&val)
        }
        OAuthCallbackPayload::Implicit {
            access_token,
            refresh_token,
        } => {
            let mut resp = agent
                .get(&format!("{}/auth/v1/user", config.url))
                .header("apikey", &config.anon_key)
                .header("Authorization", &format!("Bearer {access_token}"))
                .call()
                .map_err(|e| CloudError::Http(e.to_string()))?;
            let status = resp.status().as_u16();
            let text = resp
                .body_mut()
                .read_to_string()
                .map_err(|e| CloudError::Http(e.to_string()))?;
            let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if !(200..300).contains(&status) {
                return Err(CloudError::Message("Failed to fetch Supabase user.".into()));
            }
            let user = parse_user(&val)?;
            Ok(CloudSession {
                access_token,
                refresh_token,
                expires_at: unix_secs() + 3600,
                user,
            })
        }
    }
}

pub fn refresh_session(
    config: &SupabaseConfig,
    session: &CloudSession,
) -> Result<CloudSession, CloudError> {
    if session.expires_at > unix_secs() + 60 {
        return Ok(session.clone());
    }
    if session.refresh_token.is_empty() {
        return Err(CloudError::Message(
            "Session expired; please sign in again.".into(),
        ));
    }
    let agent = build_agent();
    let body = serde_json::to_string(&json!({ "refresh_token": session.refresh_token }))?;
    let mut resp = agent
        .post(&format!(
            "{}/auth/v1/token?grant_type=refresh_token",
            config.url
        ))
        .header("apikey", &config.anon_key)
        .header("Content-Type", "application/json")
        .send(&body)
        .map_err(|e| CloudError::Http(e.to_string()))?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| CloudError::Http(e.to_string()))?;
    let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        return Err(CloudError::Message(
            "Cloud session expired; please sign in again.".into(),
        ));
    }
    parse_session(&val)
}

pub fn pull_remote_save(
    config: &SupabaseConfig,
    session: &CloudSession,
) -> Result<(CloudSession, Option<RemoteSave>), CloudError> {
    let fresh = refresh_session(config, session)?;
    let agent = build_agent();
    let endpoint = format!(
        "{}/rest/v1/saves?select=state,updated_at&user_id=eq.{}",
        config.url, fresh.user.id
    );
    let mut resp = agent
        .get(&endpoint)
        .header("apikey", &config.anon_key)
        .header("Authorization", &format!("Bearer {}", fresh.access_token))
        .call()
        .map_err(|e| CloudError::Http(e.to_string()))?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| CloudError::Http(e.to_string()))?;
    let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let msg = val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Could not read cloud save.");
        return Err(CloudError::Message(msg.to_string()));
    }
    let Some(row) = val.as_array().and_then(|arr| arr.first()) else {
        return Ok((fresh, None));
    };
    let state_val = row
        .get("state")
        .ok_or_else(|| CloudError::Message("Cloud row missing state.".into()))?;
    let state = normalize_state(state_val).map_err(|e| CloudError::Message(e.to_string()))?;
    let updated_at = row
        .get("updated_at")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Ok((fresh, Some(RemoteSave { state, updated_at })))
}

pub fn push_remote_save(
    config: &SupabaseConfig,
    session: &CloudSession,
    state: &AppState,
) -> Result<CloudSession, CloudError> {
    let fresh = refresh_session(config, session)?;
    let agent = build_agent();
    let body = serde_json::to_string(&json!({
        "user_id": fresh.user.id,
        "state": state,
        "updated_at": format_iso8601_utc(unix_secs()),
    }))?;
    let mut resp = agent
        .post(&format!("{}/rest/v1/saves?on_conflict=user_id", config.url))
        .header("apikey", &config.anon_key)
        .header("Authorization", &format!("Bearer {}", fresh.access_token))
        .header("Content-Type", "application/json")
        .header("Prefer", "resolution=merge-duplicates")
        .send(&body)
        .map_err(|e| CloudError::Http(e.to_string()))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        let val: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let msg = val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Could not save to cloud.");
        return Err(CloudError::Message(msg.to_string()));
    }
    Ok(fresh)
}

pub fn load_cloud_session(path: &Path) -> Option<CloudSession> {
    let text = fs::read_to_string(path).ok()?;
    let session: CloudSession = serde_json::from_str(&text).ok()?;
    if session.access_token.is_empty() {
        return None;
    }
    Some(session)
}

pub fn save_cloud_session(path: &Path, session: &CloudSession) -> Result<(), CloudError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_string_pretty(session)?)?;
    Ok(())
}

pub fn clear_cloud_session(path: &Path) {
    let _ = fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonblocking_listener_reads_full_callback_request() {
        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();

        let client_handle = std::thread::spawn(move || {
            let mut client = TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], port))).unwrap();
            std::thread::sleep(Duration::from_millis(30));
            client
                .write_all(b"GET /?code=test_pkce_code HTTP/1.1\r\nHost: localhost\r\n\r\n")
                .unwrap();
            let mut resp = String::new();
            let _ = client.read_to_string(&mut resp);
            resp
        });

        let start = std::time::Instant::now();
        let mut captured_path = String::new();
        while start.elapsed() < Duration::from_secs(3) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let req = read_http_request_head(&mut stream);
                    let first_line = req.lines().next().unwrap_or("");
                    captured_path = first_line
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or("")
                        .to_string();
                    respond_html(&mut stream, "200 OK", "<p>ok</p>");
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => panic!("accept error: {e}"),
            }
        }

        let resp = client_handle.join().unwrap();
        assert_eq!(captured_path, "/?code=test_pkce_code");
        assert!(resp.starts_with("HTTP/1.1 200 OK"));
    }
}
