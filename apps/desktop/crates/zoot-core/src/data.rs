//! Game-data loading from shared `data/*.json` plus optional remote Supabase Storage hot-updates.

use crate::cloud::discover_supabase_config;
use crate::types::{FactionData, GameData, Item, OperatorData, Skin};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;

const DATA_FILES: [&str; 4] = [
    "operators.json",
    "items.json",
    "skins.json",
    "factions.json",
];

#[derive(Debug, Error)]
pub enum DataError {
    #[error(
        "could not locate game data directory (expected operators.json, items.json, skins.json, factions.json)"
    )]
    NotFound,
    #[error("failed to read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("failed to download remote game data: {0}")]
    Remote(String),
}

#[derive(Debug, Clone, Deserialize)]
struct DataManifest {
    #[serde(default)]
    hashes: HashMap<String, String>,
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, DataError> {
    let bytes = fs::read(path).map_err(|source| DataError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_slice(&bytes).map_err(|source| DataError::Json {
        path: path.to_path_buf(),
        source,
    })
}

pub fn has_complete_data_dir(dir: &Path) -> bool {
    DATA_FILES.iter().all(|f| dir.join(f).is_file())
}

/// Load `operators.json`, `items.json`, `skins.json`, and `factions.json` from `dir`.
pub fn load_game_data(dir: &Path) -> Result<GameData, DataError> {
    let operator_map: HashMap<String, OperatorData> = read_json(&dir.join("operators.json"))?;
    let item_map: HashMap<String, Item> = read_json(&dir.join("items.json"))?;
    let skins: HashMap<String, Vec<Skin>> = read_json(&dir.join("skins.json"))?;
    let factions: HashMap<String, FactionData> = read_json(&dir.join("factions.json"))?;

    let mut operators: Vec<OperatorData> = operator_map.values().cloned().collect();
    operators.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));

    let mut items: Vec<Item> = item_map.values().cloned().collect();
    items.sort_by_key(|i| i.sort_id);

    Ok(GameData {
        operators,
        operator_map,
        items,
        item_map,
        skins,
        factions,
    })
}

/// Search common relative paths from the current directory or executable for `data/`.
pub fn discover_data_dir() -> Result<PathBuf, DataError> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(env_dir) = std::env::var("ZOOT_DATA_DIR") {
        candidates.push(PathBuf::from(env_dir));
    }

    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors().take(5) {
            candidates.push(ancestor.join("public").join("data"));
            candidates.push(ancestor.join("data"));
        }
    }

    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        if let Some(macos_resources) = exe_dir.parent().map(|p| p.join("Resources").join("data")) {
            candidates.push(macos_resources);
        }
        for ancestor in exe_dir.ancestors().take(6) {
            candidates.push(ancestor.join("public").join("data"));
            candidates.push(ancestor.join("data"));
        }
    }

    candidates
        .into_iter()
        .find(|dir| has_complete_data_dir(dir))
        .ok_or(DataError::NotFound)
}

/// Resolves the remote `game-data` base URL from env or bundled Supabase Storage.
pub fn resolve_remote_data_base() -> Option<String> {
    if let Ok(val) = std::env::var("ZOOT_DATA_BASE_URL")
        && !val.trim().is_empty()
    {
        return Some(val.trim().trim_end_matches('/').to_string());
    }
    if let Some(bundled) = option_env!("ZOOT_BUNDLED_DATA_BASE_URL")
        && !bundled.trim().is_empty()
    {
        return Some(bundled.trim().trim_end_matches('/').to_string());
    }
    discover_supabase_config().map(|cfg| {
        format!(
            "{}/storage/v1/object/public/game-data",
            cfg.url.trim_end_matches('/')
        )
    })
}

fn manifest_hashes(dir: &Path) -> Option<HashMap<String, String>> {
    let text = fs::read_to_string(dir.join("manifest.json")).ok()?;
    let m: DataManifest = serde_json::from_str(&text).ok()?;
    (!m.hashes.is_empty()).then_some(m.hashes)
}

/// Checks remote `manifest.json` (e.g. Supabase Storage `game-data` bucket) and downloads updated
/// JSON tables into `cache_dir` when hashes differ from local cached or bundled files.
/// Returns `Ok(Some(GameData))` if newer data was fetched cleanly, or `Ok(None)` if already up to date.
pub fn refresh_remote_game_data(
    cache_dir: &Path,
    bundled_dir: Option<&Path>,
) -> Result<Option<GameData>, DataError> {
    let Some(base_url) = resolve_remote_data_base() else {
        return Ok(None);
    };

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();

    let manifest_url = format!("{base_url}/manifest.json");
    let mut resp = agent
        .get(&manifest_url)
        .call()
        .map_err(|e| DataError::Remote(e.to_string()))?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let manifest_bytes = resp
        .body_mut()
        .read_to_vec()
        .map_err(|e| DataError::Remote(e.to_string()))?;
    let remote_manifest: DataManifest =
        serde_json::from_slice(&manifest_bytes).map_err(|e| DataError::Remote(e.to_string()))?;
    if remote_manifest.hashes.is_empty() {
        return Ok(None);
    }

    let current_hashes =
        manifest_hashes(cache_dir).or_else(|| bundled_dir.and_then(manifest_hashes));
    if let Some(local) = current_hashes
        && local == remote_manifest.hashes
        && has_complete_data_dir(cache_dir)
    {
        return Ok(None);
    }

    fs::create_dir_all(cache_dir).map_err(|source| DataError::Io {
        path: cache_dir.to_path_buf(),
        source,
    })?;

    for file in DATA_FILES {
        let file_url = format!("{base_url}/{file}");
        let mut r = agent
            .get(&file_url)
            .call()
            .map_err(|e| DataError::Remote(e.to_string()))?;
        if !r.status().is_success() {
            return Err(DataError::Remote(format!(
                "HTTP {} fetching {file}",
                r.status()
            )));
        }
        let body = r
            .body_mut()
            .read_to_vec()
            .map_err(|e| DataError::Remote(e.to_string()))?;
        let tmp = cache_dir.join(format!("{file}.tmp"));
        fs::write(&tmp, &body).map_err(|source| DataError::Io {
            path: tmp.clone(),
            source,
        })?;
        let dest = cache_dir.join(file);
        if dest.exists() {
            let _ = fs::remove_file(&dest);
        }
        fs::rename(&tmp, &dest).map_err(|source| DataError::Io { path: dest, source })?;
    }

    let loaded = load_game_data(cache_dir)?;
    fs::write(cache_dir.join("manifest.json"), &manifest_bytes).map_err(|source| {
        DataError::Io {
            path: cache_dir.join("manifest.json"),
            source,
        }
    })?;

    Ok(Some(loaded))
}
