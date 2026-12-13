//! Direct Yostar (EN / JP / KR) login and account sync (`server/yostar.mjs` + `src/lib/gameImport.ts`).
//!
//! Contacts only official Yostar / Hypergryph game endpoints and never logs emails, codes, or tokens.

use crate::constants::{LMD_ID, get_max_potential};
use crate::operator::{clamp, max_level, max_promotion, num_skills};
use crate::types::{Depot, DoctorProfile, GameData, Operator, Roster, Server, SupportSlot};
use hmac::{Hmac, Mac};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha1::Sha1;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;
use url::Url;
use uuid::Uuid;

const SALT: &str = "886c085e4a8d30a703367b120dd8353948405ec2";
const U8_KEY: &str = "91240f70c09a08a6bc72af1a5c8d4670";
const CHANNEL_ID: &str = "3";
const TIMEOUT: Duration = Duration::from_secs(25);
const USER_AGENT: &str = "Dalvik/2.1.0 (Linux; U; Android 11; KB2000 Build/RP1A.201005.001)";

const SUPPORTED_HOSTS: &[&str] = &[
    "arknights.global",
    "arknights.jp",
    "arknights.kr",
    "yo-star.com",
    "yostarplat.com",
    "yostar.net",
    "yostar.co.jp",
    "yostar.kr",
    "hypergryph.com",
    "hg-cdn.com",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ImportServer {
    #[default]
    En,
    Jp,
    Kr,
}

impl ImportServer {
    pub fn label(self) -> &'static str {
        match self {
            ImportServer::En => "EN",
            ImportServer::Jp => "JP",
            ImportServer::Kr => "KR",
        }
    }

    pub fn to_profile_server(self) -> Server {
        match self {
            ImportServer::En => Server::EN,
            ImportServer::Jp => Server::JP,
            ImportServer::Kr => Server::KR,
        }
    }

    fn config(self) -> ServerConfig {
        match self {
            ImportServer::En => ServerConfig {
                pid: "US-ARKNIGHTS",
                lang: "en",
                sdk: "https://en-sdk-api.yostarplat.com",
                network_config: "https://ak-conf.arknights.global/config/prod/official/network_config",
            },
            ImportServer::Jp => ServerConfig {
                pid: "JP-AK",
                lang: "jp",
                sdk: "https://jp-sdk-api.yostarplat.com",
                network_config: "https://ak-conf.arknights.jp/config/prod/official/network_config",
            },
            ImportServer::Kr => ServerConfig {
                pid: "KR-ARKNIGHTS",
                lang: "ko",
                sdk: "https://jp-sdk-api.yostarplat.com",
                network_config: "https://ak-conf.arknights.kr/config/prod/official/network_config",
            },
        }
    }
}

struct ServerConfig {
    pid: &'static str,
    lang: &'static str,
    sdk: &'static str,
    network_config: &'static str,
}

#[derive(Debug, Error)]
pub enum ImportError {
    #[error("{0}")]
    Message(String),
    #[error("network error: {0}")]
    Http(String),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YostarTokenInner {
    pub result: i32,
    pub uid: String,
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YostarTokenData {
    pub device_id: String,
    pub token: YostarTokenInner,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedCredentials {
    pub server: ImportServer,
    pub token_data: YostarTokenData,
    pub saved_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameStatus {
    pub nick_name: Option<String>,
    pub nick_number: Option<String>,
    pub uid: Option<String>,
    pub level: Option<i32>,
    pub gold: Option<i64>,
    pub secretary: Option<String>,
    pub secretary_skin_id: Option<String>,
    pub register_ts: Option<i64>,
    pub server_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSkill {
    pub skill_id: String,
    pub specialize_level: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameEquip {
    pub level: Option<i32>,
    pub locked: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameCharTemplate {
    pub skin_id: Option<String>,
    pub skills: Option<Vec<GameSkill>>,
    pub equip: Option<HashMap<String, Option<GameEquip>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameChar {
    pub inst_id: Option<i64>,
    pub char_id: String,
    pub potential_rank: Option<i32>,
    pub main_skill_lvl: Option<i32>,
    pub skin: Option<String>,
    pub level: Option<i32>,
    pub evolve_phase: Option<i32>,
    pub skills: Option<Vec<GameSkill>>,
    pub equip: Option<HashMap<String, Option<GameEquip>>>,
    pub current_tmpl: Option<String>,
    pub tmpl: Option<HashMap<String, Option<GameCharTemplate>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameAssist {
    pub char_inst_id: i64,
    pub skill_index: Option<i32>,
    pub current_equip: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTroop {
    #[serde(default)]
    pub chars: HashMap<String, Option<GameChar>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSocial {
    pub assist_char_list: Option<Vec<Option<GameAssist>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTrainee {
    pub char_inst_id: Option<i64>,
    pub target_skill: Option<i32>,
    pub state: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTrainingSlot {
    pub trainee: Option<GameTrainee>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameRooms {
    #[serde(rename = "TRAINING")]
    pub training: Option<HashMap<String, Option<GameTrainingSlot>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameBuilding {
    pub rooms: Option<GameRooms>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameUserData {
    pub status: GameStatus,
    pub troop: GameTroop,
    pub social: Option<GameSocial>,
    pub inventory: Option<HashMap<String, Option<i64>>>,
    pub building: Option<GameBuilding>,
}

#[derive(Debug, Clone)]
pub struct GameImportResponse {
    pub user: GameUserData,
    pub token_data: YostarTokenData,
}

#[derive(Debug, Clone, Copy)]
pub struct ImportOptions {
    pub operators: bool,
    pub profile: bool,
    pub depot: bool,
    pub apply_potentials: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            operators: true,
            profile: true,
            depot: true,
            apply_potentials: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ImportSummary {
    pub operators: usize,
    pub e2: usize,
    pub max_potential: usize,
    pub lmd: i64,
    pub depot_items: usize,
}

#[derive(Debug, Clone)]
pub struct ImportResult {
    pub roster: Roster,
    pub depot: Depot,
    pub profile: DoctorProfile,
    pub supports: Vec<Option<SupportSlot>>,
    pub summary: ImportSummary,
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn assert_trusted_url(raw: &str, label: &str) -> Result<String, ImportError> {
    let parsed = Url::parse(raw).map_err(|_| {
        ImportError::Message(format!("Invalid {label} URL in game network config."))
    })?;
    if parsed.scheme() != "https" {
        return Err(ImportError::Message(format!(
            "Untrusted {label} URL protocol in game network config."
        )));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| ImportError::Message(format!("Missing {label} host.")))?
        .to_lowercase();
    let allowed = SUPPORTED_HOSTS
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")));
    if !allowed {
        return Err(ImportError::Message(format!(
            "Untrusted {label} host ({host}) in game network config."
        )));
    }
    Ok(parsed.to_string())
}

fn build_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .build()
        .new_agent()
}

fn request_json(
    agent: &ureq::Agent,
    method: &str,
    url: &str,
    body: Option<&str>,
    extra_headers: &[(&str, &str)],
) -> Result<(bool, u16, Value), ImportError> {
    let parsed_host = Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "game server".to_string());

    let mut resp = if method == "POST" {
        let mut req = agent
            .post(url)
            .header("Content-Type", "application/json")
            .header("X-Unity-Version", "2017.4.39f1")
            .header("User-Agent", USER_AGENT)
            .header("Connection", "Keep-Alive");
        for (k, v) in extra_headers {
            req = req.header(*k, *v);
        }
        req.send(body.unwrap_or(""))
    } else {
        let mut req = agent
            .get(url)
            .header("Content-Type", "application/json")
            .header("X-Unity-Version", "2017.4.39f1")
            .header("User-Agent", USER_AGENT)
            .header("Connection", "Keep-Alive");
        for (k, v) in extra_headers {
            req = req.header(*k, *v);
        }
        req.call()
    }
    .map_err(|e| ImportError::Http(format!("Network error while contacting {parsed_host}: {e}")))?;

    let status = resp.status().as_u16();
    let ok = (200..300).contains(&status);
    let text = resp.body_mut().read_to_string().map_err(|e| {
        ImportError::Http(format!("Failed reading response from {parsed_host}: {e}"))
    })?;
    let val: Value = if text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&text).unwrap_or(Value::Null)
    };
    Ok((ok, status, val))
}

#[derive(Serialize)]
#[allow(non_snake_case)]
struct SdkHead<'a> {
    PID: &'a str,
    Channel: &'a str,
    Platform: &'a str,
    Version: &'a str,
    GVersionNo: &'a str,
    GBuildNo: &'a str,
    Lang: &'a str,
    DeviceID: String,
    DeviceModel: &'a str,
    UID: &'a str,
    Token: &'a str,
    Time: u64,
}

#[derive(Serialize)]
#[allow(non_snake_case)]
struct SdkAuth<'a> {
    Head: SdkHead<'a>,
    Sign: String,
}

fn sdk_authorization(body_str: &str, server: ImportServer) -> String {
    let cfg = server.config();
    let head = SdkHead {
        PID: cfg.pid,
        Channel: "googleplay",
        Platform: "android",
        Version: "4.10.0",
        GVersionNo: "2000112",
        GBuildNo: "",
        Lang: cfg.lang,
        DeviceID: Uuid::new_v4().to_string(),
        DeviceModel: "F9",
        UID: "",
        Token: "",
        Time: unix_secs(),
    };
    let serialized = serde_json::to_string(&head).unwrap_or_default();
    let mut hasher = Md5::new();
    hasher.update(serialized.as_bytes());
    hasher.update(body_str.as_bytes());
    hasher.update(SALT.as_bytes());
    let sign: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    serde_json::to_string(&SdkAuth {
        Head: head,
        Sign: sign,
    })
    .unwrap_or_default()
}

fn u8_sign(fields: &BTreeMap<&str, String>) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in fields {
        serializer.append_pair(k, v);
    }
    let query = serializer.finish();
    let mut mac = Hmac::<Sha1>::new_from_slice(U8_KEY.as_bytes()).expect("HMAC key");
    mac.update(query.as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct NetworkEndpoints {
    hv: String,
    u8: String,
    gs: String,
}

fn get_network_config(
    agent: &ureq::Agent,
    server: ImportServer,
) -> Result<NetworkEndpoints, ImportError> {
    let cfg = server.config();
    let (ok, _, data) = request_json(agent, "GET", cfg.network_config, None, &[])?;
    let content_str = data
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ImportError::Message("Could not read game network configuration.".into()))?;
    if !ok {
        return Err(ImportError::Message(
            "Could not read game network configuration.".into(),
        ));
    }
    let content: Value = serde_json::from_str(content_str)?;
    let func_ver = content
        .get("funcVer")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            ImportError::Message("Unexpected network config (missing funcVer).".into())
        })?;
    let network = content
        .get("configs")
        .and_then(|c| c.get(func_ver))
        .and_then(|f| f.get("network"))
        .ok_or_else(|| ImportError::Message("Unexpected network config shape.".into()))?;

    let hv = network.get("hv").and_then(|v| v.as_str()).ok_or_else(|| {
        ImportError::Message("Missing version endpoint in network config.".into())
    })?;
    let u8 = network
        .get("u8")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ImportError::Message("Missing u8 endpoint in network config.".into()))?;
    let gs = network
        .get("gs")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ImportError::Message("Missing gs endpoint in network config.".into()))?;

    Ok(NetworkEndpoints {
        hv: hv.to_string(),
        u8: assert_trusted_url(u8, "u8")?
            .trim_end_matches('/')
            .to_string(),
        gs: assert_trusted_url(gs, "gs")?
            .trim_end_matches('/')
            .to_string(),
    })
}

/// Step 1: Request Yostar to send a 6-digit verification code to `email`.
pub fn send_auth_mail(email: &str, server: ImportServer) -> Result<(), ImportError> {
    let agent = build_agent();
    let cfg = server.config();
    let body = serde_json::to_string(&json!({
        "Account": email,
        "Randstr": "",
        "Ticket": ""
    }))?;
    let auth = sdk_authorization(&body, server);
    let url = format!("{}/yostar/send-code", cfg.sdk);
    let (ok, status, data) = request_json(
        &agent,
        "POST",
        &url,
        Some(&body),
        &[("Authorization", &auth)],
    )?;
    if !ok {
        let msg = data
            .get("Msg")
            .or_else(|| data.get("message"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("Yostar refused to send the code (HTTP {status})."));
        return Err(ImportError::Message(msg));
    }
    if let Some(code) = data.get("Code").and_then(|v| v.as_i64())
        && code != 200
    {
        let msg = data
            .get("Msg")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("Yostar returned code {code}."));
        return Err(ImportError::Message(msg));
    }
    Ok(())
}

fn exchange_yostar_token(
    agent: &ureq::Agent,
    email: &str,
    code: &str,
    server: ImportServer,
) -> Result<(String, String), ImportError> {
    let cfg = server.config();
    let body = serde_json::to_string(&json!({ "Account": email, "Code": code }))?;
    let auth = sdk_authorization(&body, server);
    let (ok, _, data) = request_json(
        agent,
        "POST",
        &format!("{}/yostar/get-auth", cfg.sdk),
        Some(&body),
        &[("Authorization", &auth)],
    )?;
    let ticket = data
        .get("Data")
        .and_then(|d| d.get("Token"))
        .and_then(|v| v.as_str());
    if !ok || data.get("Code").and_then(|v| v.as_i64()) != Some(200) || ticket.is_none() {
        let msg = data
            .get("Msg")
            .and_then(|v| v.as_str())
            .unwrap_or("That code was not accepted. Request a new one.");
        return Err(ImportError::Message(msg.to_string()));
    }

    let login_body = serde_json::to_string(&json!({
        "CheckAccount": 0,
        "Geetest": {
            "CaptchaID": Value::Null,
            "CaptchaOutput": Value::Null,
            "GenTime": Value::Null,
            "LotNumber": Value::Null,
            "PassToken": Value::Null,
        },
        "OpenID": email,
        "Secret": "",
        "Token": ticket.unwrap(),
        "Type": "yostar",
        "UserName": email,
    }))?;
    let login_auth = sdk_authorization(&login_body, server);
    let (l_ok, _, login_data) = request_json(
        agent,
        "POST",
        &format!("{}/user/login", cfg.sdk),
        Some(&login_body),
        &[("Authorization", &login_auth)],
    )?;
    let user_info = login_data.get("Data").and_then(|d| d.get("UserInfo"));
    let uid = user_info.and_then(|u| u.get("ID")).and_then(|v| {
        v.as_str()
            .map(String::from)
            .or_else(|| v.as_i64().map(|n| n.to_string()))
    });
    let token = user_info
        .and_then(|u| u.get("Token"))
        .and_then(|v| v.as_str())
        .map(String::from);

    if !l_ok
        || login_data.get("Code").and_then(|v| v.as_i64()) != Some(200)
        || uid.is_none()
        || token.is_none()
    {
        let msg = login_data
            .get("Msg")
            .and_then(|v| v.as_str())
            .unwrap_or("Yostar login failed.");
        return Err(ImportError::Message(msg.to_string()));
    }

    Ok((uid.unwrap(), token.unwrap()))
}

fn finish_login(
    agent: &ureq::Agent,
    uid: &str,
    token: &str,
    device_id: &str,
    server: ImportServer,
) -> Result<GameImportResponse, ImportError> {
    let network = get_network_config(agent, server)?;

    // 1. U8 getToken
    let ext = serde_json::to_string(&json!({ "type": 1, "uid": uid, "token": token }))?;
    let mut u8_fields = BTreeMap::new();
    u8_fields.insert("appId", "1".to_string());
    u8_fields.insert("channelId", CHANNEL_ID.to_string());
    u8_fields.insert("deviceId", device_id.to_string());
    u8_fields.insert("deviceId2", String::new());
    u8_fields.insert("deviceId3", String::new());
    u8_fields.insert("extension", ext.clone());
    u8_fields.insert("platform", "1".to_string());
    u8_fields.insert("subChannel", CHANNEL_ID.to_string());
    u8_fields.insert("worldId", CHANNEL_ID.to_string());
    let sign = u8_sign(&u8_fields);

    let u8_body = serde_json::to_string(&json!({
        "appId": "1",
        "platform": 1,
        "channelId": CHANNEL_ID,
        "subChannel": CHANNEL_ID,
        "extension": ext,
        "worldId": CHANNEL_ID,
        "deviceId": device_id,
        "deviceId2": "",
        "deviceId3": "",
        "sign": sign,
    }))?;
    let (u8_ok, _, u8_data) = request_json(
        agent,
        "POST",
        &format!("{}/user/v1/getToken", network.u8),
        Some(&u8_body),
        &[],
    )?;
    let u8_token = u8_data.get("token").and_then(|v| v.as_str());
    let u8_uid = u8_data.get("uid").and_then(|v| {
        v.as_str()
            .map(String::from)
            .or_else(|| v.as_i64().map(|n| n.to_string()))
    });
    if !u8_ok || u8_data.get("result").and_then(|v| v.as_i64()) != Some(0) || u8_token.is_none() {
        return Err(ImportError::Message(
            "The game server rejected the account token.".into(),
        ));
    }
    let u8_uid = u8_uid.unwrap_or_else(|| uid.to_string());
    let u8_token = u8_token.unwrap().to_string();

    // 2. Version config
    let hv_url = assert_trusted_url(&network.hv.replace("{0}", "Android"), "version")?;
    let (v_ok, _, v_data) = request_json(agent, "GET", &hv_url, None, &[])?;
    let client_ver = v_data.get("clientVersion").and_then(|v| v.as_str());
    let res_ver = v_data.get("resVersion").and_then(|v| v.as_str());
    if !v_ok || client_ver.is_none() || res_ver.is_none() {
        return Err(ImportError::Message(
            "Could not read the game client version.".into(),
        ));
    }

    // 3. GS /account/login
    let login_body = serde_json::to_string(&json!({
        "platform": 1,
        "networkVersion": "1",
        "assetsVersion": res_ver.unwrap(),
        "clientVersion": client_ver.unwrap(),
        "token": u8_token,
        "uid": u8_uid,
        "deviceId": device_id,
        "deviceId2": "",
        "deviceId3": "",
    }))?;
    let (gs_ok, _, gs_data) = request_json(
        agent,
        "POST",
        &format!("{}/account/login", network.gs),
        Some(&login_body),
        &[("secret", ""), ("seqnum", "1"), ("uid", &u8_uid)],
    )?;
    let secret = gs_data.get("secret").and_then(|v| v.as_str());
    if !gs_ok || gs_data.get("result").and_then(|v| v.as_i64()) != Some(0) || secret.is_none() {
        return Err(ImportError::Message(
            "The game server rejected the login.".into(),
        ));
    }
    let gs_uid = gs_data
        .get("uid")
        .and_then(|v| {
            v.as_str()
                .map(String::from)
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        })
        .unwrap_or(u8_uid);
    let secret = secret.unwrap().to_string();

    // 4. GS /account/syncData
    let sync_body = serde_json::to_string(&json!({ "platform": 1 }))?;
    let (sync_ok, _, sync_data) = request_json(
        agent,
        "POST",
        &format!("{}/account/syncData", network.gs),
        Some(&sync_body),
        &[("secret", &secret), ("uid", &gs_uid), ("seqnum", "2")],
    )?;
    let user_val = sync_data.get("user");
    if !sync_ok || sync_data.get("result").and_then(|v| v.as_i64()) != Some(0) || user_val.is_none()
    {
        return Err(ImportError::Message(
            "The game server did not return account data.".into(),
        ));
    }
    let user: GameUserData = serde_json::from_value(user_val.unwrap().clone())?;

    Ok(GameImportResponse {
        user,
        token_data: YostarTokenData {
            device_id: device_id.to_string(),
            token: YostarTokenInner {
                result: 0,
                uid: uid.to_string(),
                token: token.to_string(),
            },
        },
    })
}

/// Step 2: Log in using email + emailed verification code and sync account data.
pub fn fetch_account_with_code(
    email: &str,
    code: &str,
    server: ImportServer,
) -> Result<GameImportResponse, ImportError> {
    let agent = build_agent();
    let (uid, token) = exchange_yostar_token(&agent, email, code, server)?;
    let device_id = Uuid::new_v4().to_string();
    finish_login(&agent, &uid, &token, &device_id, server)
}

/// Re-sync using previously saved Yostar credentials.
pub fn fetch_account_with_token(
    token_data: &YostarTokenData,
    server: ImportServer,
) -> Result<GameImportResponse, ImportError> {
    if token_data.token.token.is_empty() || token_data.token.uid.is_empty() {
        return Err(ImportError::Message(
            "The saved credentials are incomplete.".into(),
        ));
    }
    let agent = build_agent();
    let device_id = if token_data.device_id.is_empty() || token_data.device_id.len() > 128 {
        Uuid::new_v4().to_string()
    } else {
        token_data.device_id.clone()
    };
    finish_login(
        &agent,
        &token_data.token.uid,
        &token_data.token.token,
        &device_id,
        server,
    )
}

fn format_unix_date(ts_secs: i64) -> String {
    if ts_secs <= 0 {
        return String::new();
    }
    // Howard Hinnant civil_from_days
    let z = ts_secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}")
}

fn skill_skin_avatar(data: &GameData, op_id: &str, skin_id: Option<&str>) -> Option<String> {
    let skin_id = skin_id?;
    data.skins
        .get(op_id)?
        .iter()
        .find(|s| s.skin_id == skin_id)
        .map(|s| s.avatar_id.clone())
}

#[allow(clippy::too_many_arguments)]
fn map_operator(
    data: &GameData,
    op_id: &str,
    level: Option<i32>,
    evolve_phase: Option<i32>,
    potential_rank: Option<i32>,
    main_skill_lvl: Option<i32>,
    skin_id: Option<&str>,
    skills: Option<&[GameSkill]>,
    equip: Option<&HashMap<String, Option<GameEquip>>>,
    favorite: bool,
    apply_potentials: bool,
    inventory: &HashMap<String, Option<i64>>,
) -> Option<Operator> {
    let data_op = data.operator_map.get(op_id)?;

    let elite = clamp(0, evolve_phase.unwrap_or(0), max_promotion(data_op.rarity));
    let lv = clamp(1, level.unwrap_or(1), max_level(data_op.rarity, elite));
    let max_pot = get_max_potential(op_id);
    let potential = clamp(1, potential_rank.unwrap_or(0) + 1, max_pot);

    let mut masteries = vec![0; num_skills(data_op)];
    if let Some(sk_list) = skills {
        for (idx, sk) in sk_list.iter().enumerate() {
            if idx < masteries.len() {
                masteries[idx] = clamp(0, sk.specialize_level.unwrap_or(0), 3);
            }
        }
    }

    let mut modules: BTreeMap<String, i32> = data_op
        .module_data
        .iter()
        .map(|m| (m.module_id.clone(), 0))
        .collect();
    if let Some(eq_map) = equip {
        for (mod_id, st_opt) in eq_map {
            let Some(st) = st_opt else { continue };
            if st.locked.unwrap_or(0) != 0 {
                continue;
            }
            if modules.contains_key(mod_id) {
                modules.insert(mod_id.clone(), clamp(0, st.level.unwrap_or(0), 3));
            }
        }
    }

    let mut final_potential = potential;
    if apply_potentials && final_potential < max_pot {
        let suffix = op_id.rsplit('_').next().unwrap_or("");
        let letter = inventory
            .get(&format!("voucher_full_{suffix}"))
            .and_then(|v| *v)
            .unwrap_or(0);
        let tokens = inventory
            .get(&format!("p_{op_id}"))
            .and_then(|v| *v)
            .unwrap_or(0)
            + inventory
                .get(&format!("class_p_{op_id}"))
                .and_then(|v| *v)
                .unwrap_or(0);
        if letter > 0 {
            final_potential = max_pot;
        } else if tokens > 0 {
            final_potential = (final_potential + tokens as i32).min(max_pot);
        }
    }

    let skill_level = if data_op.rarity > 2 {
        clamp(1, main_skill_lvl.unwrap_or(1), 7)
    } else {
        main_skill_lvl.unwrap_or(1).max(1)
    };

    Some(Operator {
        op_id: op_id.to_string(),
        favorite,
        potential: final_potential,
        elite,
        level: lv,
        skill_level,
        masteries,
        modules,
        skin: skill_skin_avatar(data, op_id, skin_id),
    })
}

/// Maps raw Yostar `/account/syncData` user JSON into ZOOT's roster, depot, profile, and supports.
pub fn map_imported_account(
    user: &GameUserData,
    data: &GameData,
    current_roster: &Roster,
    current_profile: &DoctorProfile,
    options: ImportOptions,
) -> ImportResult {
    let mut roster = Roster::new();
    let empty_inv = HashMap::new();
    let inventory = user.inventory.as_ref().unwrap_or(&empty_inv);

    for char_opt in user.troop.chars.values() {
        let Some(ch) = char_opt else { continue };
        if ch.char_id.is_empty() {
            continue;
        }
        let fav = current_roster
            .get(&ch.char_id)
            .is_some_and(|op| op.favorite);

        if let Some(base) = map_operator(
            data,
            &ch.char_id,
            ch.level,
            ch.evolve_phase,
            ch.potential_rank,
            ch.main_skill_lvl,
            ch.skin.as_deref(),
            ch.skills.as_deref(),
            ch.equip.as_ref(),
            fav,
            options.apply_potentials,
            inventory,
        ) {
            roster.insert(ch.char_id.clone(), base);
        }

        if let Some(tmpl_map) = &ch.tmpl {
            for (alt_id, tmpl_opt) in tmpl_map {
                let Some(tmpl) = tmpl_opt else { continue };
                let alt_fav = current_roster.get(alt_id).is_some_and(|op| op.favorite);
                if let Some(alt) = map_operator(
                    data,
                    alt_id,
                    ch.level,
                    ch.evolve_phase,
                    ch.potential_rank,
                    ch.main_skill_lvl,
                    tmpl.skin_id.as_deref(),
                    tmpl.skills.as_deref(),
                    tmpl.equip.as_ref(),
                    alt_fav,
                    options.apply_potentials,
                    inventory,
                ) {
                    roster.insert(alt_id.clone(), alt);
                }
            }
        }
    }

    // +1 mastery for the operator currently training in the Training Room.
    if let Some(training) = user
        .building
        .as_ref()
        .and_then(|b| b.rooms.as_ref())
        .and_then(|r| r.training.as_ref())
        && let Some(trainee) = training
            .values()
            .next()
            .and_then(|slot| slot.as_ref())
            .and_then(|slot| slot.trainee.as_ref())
        && trainee.state != Some(3)
        && let (Some(inst_id), Some(target_skill_raw)) =
            (trainee.char_inst_id, trainee.target_skill)
        && let Ok(target_skill) = usize::try_from(target_skill_raw)
        && inst_id > 0
        && let Some(Some(entry)) = user.troop.chars.get(&inst_id.to_string())
    {
        let op_id = entry.current_tmpl.as_deref().unwrap_or(&entry.char_id);
        if let Some(record) = roster.get_mut(op_id)
            && target_skill < record.masteries.len()
        {
            record.masteries[target_skill] = clamp(0, record.masteries[target_skill] + 1, 3);
        }
    }

    // Depot
    let mut depot = Depot::new();
    for (id, count_opt) in inventory {
        if data.item_map.contains_key(id)
            && let Some(count) = count_opt
            && *count > 0
        {
            depot.insert(id.clone(), *count);
        }
    }
    if let Some(gold) = user.status.gold
        && gold > 0
    {
        depot.insert(LMD_ID.to_string(), gold);
    }

    // Profile
    let onboard = user
        .status
        .register_ts
        .map(format_unix_date)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| current_profile.onboard.clone());

    let profile = DoctorProfile {
        name: user
            .status
            .nick_name
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| current_profile.name.clone()),
        uid: user
            .status
            .uid
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| current_profile.uid.clone()),
        server: current_profile.server,
        level: user
            .status
            .level
            .filter(|&l| l > 0)
            .unwrap_or(current_profile.level),
        onboard,
        assistant: user
            .status
            .secretary
            .as_ref()
            .filter(|id| data.operator_map.contains_key(id.as_str()))
            .cloned()
            .or_else(|| current_profile.assistant.clone()),
        supports: current_profile.supports.clone(),
    };

    // Supports
    let mut supports = vec![None, None, None];
    if let Some(assists) = user
        .social
        .as_ref()
        .and_then(|s| s.assist_char_list.as_ref())
    {
        for (idx, assist_opt) in assists.iter().take(3).enumerate() {
            let Some(assist) = assist_opt else { continue };
            let Some(Some(entry)) = user.troop.chars.get(&assist.char_inst_id.to_string()) else {
                continue;
            };
            let op_id = entry.current_tmpl.as_deref().unwrap_or(&entry.char_id);
            let Some(data_op) = data.operator_map.get(op_id) else {
                continue;
            };
            let mod_idx = assist
                .current_equip
                .as_deref()
                .and_then(|eq| data_op.module_data.iter().position(|m| m.module_id == eq))
                .map(|p| (p + 1) as i32)
                .unwrap_or(0);
            let max_sk = data_op.skill_data.len().max(1) as i32;
            supports[idx] = Some(SupportSlot {
                op_id: op_id.to_string(),
                skill: clamp(1, assist.skill_index.unwrap_or(0) + 1, max_sk),
                module: mod_idx,
            });
        }
    }

    let e2 = roster.values().filter(|op| op.elite == 2).count();
    let max_potential = roster
        .values()
        .filter(|op| op.potential >= get_max_potential(&op.op_id))
        .count();
    let summary = ImportSummary {
        operators: roster.len(),
        e2,
        max_potential,
        lmd: depot.get(LMD_ID).copied().unwrap_or(0),
        depot_items: depot.len(),
    };

    ImportResult {
        roster,
        depot,
        profile,
        supports,
        summary,
    }
}

pub fn load_saved_credentials(path: &Path) -> Option<SavedCredentials> {
    let text = fs::read_to_string(path).ok()?;
    let creds: SavedCredentials = serde_json::from_str(&text).ok()?;
    if creds.token_data.token.token.is_empty() {
        return None;
    }
    Some(creds)
}

pub fn save_credentials(path: &Path, creds: &SavedCredentials) -> Result<(), ImportError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_string_pretty(creds)?)?;
    Ok(())
}

pub fn clear_credentials(path: &Path) {
    let _ = fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sdk_authorization_preserves_head_key_order_for_md5() {
        let body = r#"{"Account":"doc@example.com","Randstr":"","Ticket":""}"#;
        let auth = sdk_authorization(body, ImportServer::En);

        // Extract raw Head substring directly from Authorization JSON
        let head_start = auth.find(r#""Head":"#).expect("Head field") + 7;
        let sign_start = auth.find(r#","Sign":"#).expect("Sign field");
        let raw_head = &auth[head_start..sign_start];
        let sign_quote = sign_start + 9;
        let sign_end = auth[sign_quote..].find('"').unwrap() + sign_quote;
        let actual_sign = &auth[sign_quote..sign_end];

        assert!(raw_head.starts_with(r#"{"PID":"US-ARKNIGHTS","Channel":"googleplay""#));

        let mut hasher = Md5::new();
        hasher.update(raw_head.as_bytes());
        hasher.update(body.as_bytes());
        hasher.update(SALT.as_bytes());
        let expected: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
        assert_eq!(actual_sign, expected);
    }
}
