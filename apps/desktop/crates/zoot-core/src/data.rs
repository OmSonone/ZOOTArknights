//! Game-data loading from `public/data/*.json`.

use crate::types::{FactionData, GameData, Item, OperatorData, Skin};
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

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

/// Load `operators.json`, `items.json`, `skins.json`, and `factions.json` from `dir`.
pub fn load_game_data(dir: &Path) -> Result<GameData, DataError> {
    let operator_map: HashMap<String, OperatorData> = read_json(&dir.join("operators.json"))?;
    let item_map: HashMap<String, Item> = read_json(&dir.join("items.json"))?;
    let skins: HashMap<String, Vec<Skin>> = read_json(&dir.join("skins.json"))?;
    let factions: HashMap<String, FactionData> = read_json(&dir.join("factions.json"))?;

    let mut operators: Vec<OperatorData> = operator_map.values().cloned().collect();
    operators.sort_by(|a, b| {
        b.rarity
            .cmp(&a.rarity)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let mut items: Vec<Item> = item_map.values().cloned().collect();
    items.sort_by(|a, b| b.tier.cmp(&a.tier).then_with(|| a.sort_id.cmp(&b.sort_id)));

    Ok(GameData {
        operators,
        operator_map,
        items,
        item_map,
        skins,
        factions,
    })
}

/// Search common relative paths from the current directory or executable for `public/data`.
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
        .find(|dir| dir.join("operators.json").is_file() && dir.join("items.json").is_file())
        .ok_or(DataError::NotFound)
}
