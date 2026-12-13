//! Save-file creation, normalization (including legacy goal migration), atomic backup persistence,
//! and desktop UI preferences (`zoot_prefs.json`).

use crate::constants::SAVE_VERSION;
use crate::types::{
    AppState, Depot, DoctorProfile, Operator, PlannerGoal, PlannerSettings, Roster, Server,
    SupportSlot,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("save file is not valid JSON: {0}")]
    InvalidJson(#[from] serde_json::Error),
    #[error("save file is not a JSON object")]
    NotAnObject,
    #[error("save was made by a newer version (v{0})")]
    NewerVersion(u64),
    #[error("save file has no roster object")]
    MissingRoster,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopPrefs {
    pub theme: String,
    pub last_tab: String,
    pub custom_save_path: Option<String>,
    pub hide_cn_only: bool,
    pub roster_sort: String,
    pub material_tab: String,
    pub only_missing: bool,
    pub sidebar_collapsed: bool,
    pub auto_check_updates: bool,
}

impl Default for DesktopPrefs {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            last_tab: "roster".to_string(),
            custom_save_path: None,
            hide_cn_only: false,
            roster_sort: "rarity".to_string(),
            material_tab: "farm".to_string(),
            only_missing: false,
            sidebar_collapsed: false,
            auto_check_updates: true,
        }
    }
}

pub fn default_planner_settings() -> PlannerSettings {
    PlannerSettings {
        include_crafting: true,
        ignore_lmd: false,
        show_battle_records: true,
        crafting_items: Vec::new(),
    }
}

pub fn create_default_state() -> AppState {
    AppState {
        version: SAVE_VERSION,
        roster: Roster::new(),
        goals: Vec::new(),
        depot: Depot::new(),
        profile: DoctorProfile {
            name: String::new(),
            uid: String::new(),
            server: Server::EN,
            level: 1,
            onboard: String::new(),
            assistant: None,
            supports: vec![None, None, None],
        },
        planner_settings: default_planner_settings(),
    }
}

fn is_safe_key(key: &str) -> bool {
    !key.is_empty() && key != "__proto__" && key != "constructor" && key != "prototype"
}

fn clamp_int(value: Option<&Value>, min: i32, max: i32) -> Option<i32> {
    let v = value?.as_f64()?;
    if !v.is_finite() {
        return None;
    }
    Some((v.round() as i32).clamp(min, max))
}

fn normalize_goal(raw: &Value) -> Option<PlannerGoal> {
    let obj = raw.as_object()?;
    let id = obj.get("id")?.as_str()?.to_string();
    let op_id = obj.get("opId")?.as_str()?.to_string();
    if !is_safe_key(&op_id) {
        return None;
    }
    let order = obj
        .get("order")
        .and_then(|v| v.as_f64())
        .filter(|n| n.is_finite())
        .map(|n| n.round() as i64)
        .unwrap_or(0);

    let mut goal = PlannerGoal {
        id,
        op_id,
        order,
        elite: clamp_int(obj.get("elite"), 0, 2),
        level: clamp_int(obj.get("level"), 1, 200),
        skill_level: clamp_int(obj.get("skillLevel"), 0, 7),
        masteries: None,
        modules: None,
    };

    if let Some(Map { .. }) = obj.get("masteries").and_then(|v| v.as_object())
        && let Some(raw_masteries) = obj.get("masteries").and_then(|v| v.as_object())
    {
        let mut masteries = BTreeMap::new();
        for (index, value) in raw_masteries {
            if !index.is_empty()
                && index.bytes().all(|b| b.is_ascii_digit())
                && let Some(target) = clamp_int(Some(value), 1, 3)
            {
                masteries.insert(index.clone(), target);
            }
        }
        if !masteries.is_empty() {
            goal.masteries = Some(masteries);
        }
    }

    if let Some(raw_modules) = obj.get("modules").and_then(|v| v.as_object()) {
        let mut modules = BTreeMap::new();
        for (module_id, value) in raw_modules {
            if is_safe_key(module_id)
                && let Some(target) = clamp_int(Some(value), 1, 3)
            {
                modules.insert(module_id.clone(), target);
            }
        }
        if !modules.is_empty() {
            goal.modules = Some(modules);
        }
    }

    // Legacy per-category goal migration.
    if let Some(kind) = obj.get("kind").and_then(|v| v.as_str()) {
        match kind {
            "elite" => {
                if goal.elite.is_none() {
                    goal.elite = clamp_int(obj.get("toElite"), 0, 2);
                }
            }
            "level" => {
                if goal.elite.is_none() {
                    goal.elite = clamp_int(obj.get("elite"), 0, 2);
                }
                if goal.level.is_none() {
                    goal.level = clamp_int(obj.get("toLevel"), 1, 200);
                }
            }
            "skill_level" => {
                if goal.skill_level.is_none() {
                    goal.skill_level = clamp_int(obj.get("toSkillLevel"), 0, 7);
                }
            }
            "mastery" => {
                if goal.masteries.is_none()
                    && let (Some(idx), Some(target)) = (
                        clamp_int(obj.get("skillIndex"), 0, 2),
                        clamp_int(obj.get("toMastery"), 1, 3),
                    )
                {
                    let mut map = BTreeMap::new();
                    map.insert(idx.to_string(), target);
                    goal.masteries = Some(map);
                }
            }
            "module" => {
                if goal.modules.is_none()
                    && let (Some(module_id), Some(target)) = (
                        obj.get("moduleId").and_then(|v| v.as_str()),
                        clamp_int(obj.get("toLevel"), 1, 3),
                    )
                    && is_safe_key(module_id)
                {
                    let mut map = BTreeMap::new();
                    map.insert(module_id.to_string(), target);
                    goal.modules = Some(map);
                }
            }
            _ => {}
        }
    }

    let has_target = goal.elite.is_some()
        || goal.level.is_some()
        || goal.skill_level.is_some()
        || goal.masteries.as_ref().is_some_and(|m| !m.is_empty())
        || goal.modules.as_ref().is_some_and(|m| !m.is_empty());

    if has_target { Some(goal) } else { None }
}

/// Validates and normalizes an arbitrary JSON `Value` into an `AppState`.
pub fn normalize_state(input: &Value) -> Result<AppState, StorageError> {
    let root = input.as_object().ok_or(StorageError::NotAnObject)?;
    if let Some(ver) = root.get("version").and_then(|v| v.as_u64())
        && ver > u64::from(SAVE_VERSION)
    {
        return Err(StorageError::NewerVersion(ver));
    }
    let raw_roster = root
        .get("roster")
        .and_then(|v| v.as_object())
        .ok_or(StorageError::MissingRoster)?;

    let base = create_default_state();

    let mut roster = Roster::new();
    for (op_id, val) in raw_roster {
        if !is_safe_key(op_id) {
            continue;
        }
        let Some(obj) = val.as_object() else {
            continue;
        };
        let masteries = obj
            .get("masteries")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|m| clamp_int(Some(m), -1, 3).unwrap_or(0))
                    .collect()
            })
            .unwrap_or_default();

        let modules = obj
            .get("modules")
            .and_then(|v| v.as_object())
            .map(|mods| {
                mods.iter()
                    .filter(|(id, _)| is_safe_key(id))
                    .map(|(id, lv)| (id.clone(), clamp_int(Some(lv), -1, 3).unwrap_or(0)))
                    .collect()
            })
            .unwrap_or_default();

        roster.insert(
            op_id.clone(),
            Operator {
                op_id: op_id.clone(),
                favorite: obj.get("favorite").and_then(|v| v.as_bool()) == Some(true),
                potential: clamp_int(obj.get("potential"), 0, 6).unwrap_or(1),
                elite: clamp_int(obj.get("elite"), -1, 2).unwrap_or(0),
                level: clamp_int(obj.get("level"), 0, 90).unwrap_or(1),
                skill_level: clamp_int(obj.get("skill_level"), 0, 7).unwrap_or(1),
                masteries,
                modules,
                skin: obj
                    .get("skin")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
            },
        );
    }

    let goals = root
        .get("goals")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(normalize_goal).collect())
        .unwrap_or_default();

    let mut depot = Depot::new();
    if let Some(raw_depot) = root.get("depot").and_then(|v| v.as_object()) {
        for (id, value) in raw_depot {
            if is_safe_key(id)
                && let Some(num) = value.as_f64()
                && num.is_finite()
                && num > 0.0
            {
                let floored = num.floor() as i64;
                if floored > 0 {
                    depot.insert(id.clone(), floored);
                }
            }
        }
    }

    let raw_profile = root.get("profile").and_then(|v| v.as_object());
    let supports_arr = raw_profile
        .and_then(|p| p.get("supports"))
        .and_then(|v| v.as_array());

    let supports = (0..3)
        .map(|idx| {
            let slot = supports_arr
                .and_then(|arr| arr.get(idx))
                .and_then(|v| v.as_object())?;
            let op_id = slot.get("opId").and_then(|v| v.as_str())?;
            if !is_safe_key(op_id) {
                return None;
            }
            Some(SupportSlot {
                op_id: op_id.to_string(),
                skill: clamp_int(slot.get("skill"), 1, 3).unwrap_or(1),
                module: clamp_int(slot.get("module"), 0, 10).unwrap_or(0),
            })
        })
        .collect();

    let profile = DoctorProfile {
        name: raw_profile
            .and_then(|p| p.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        uid: raw_profile
            .and_then(|p| p.get("uid"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        server: raw_profile
            .and_then(|p| p.get("server"))
            .and_then(|v| v.as_str())
            .and_then(Server::from_code)
            .unwrap_or(base.profile.server),
        level: raw_profile
            .and_then(|p| clamp_int(p.get("level"), 1, 120))
            .unwrap_or(1),
        onboard: raw_profile
            .and_then(|p| p.get("onboard"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        assistant: raw_profile
            .and_then(|p| p.get("assistant"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        supports,
    };

    let raw_settings = root.get("plannerSettings").and_then(|v| v.as_object());
    let defaults = default_planner_settings();
    let planner_settings = PlannerSettings {
        include_crafting: raw_settings
            .and_then(|s| s.get("includeCrafting"))
            .and_then(|v| v.as_bool())
            .unwrap_or(defaults.include_crafting),
        ignore_lmd: raw_settings
            .and_then(|s| s.get("ignoreLmd"))
            .and_then(|v| v.as_bool())
            .unwrap_or(defaults.ignore_lmd),
        show_battle_records: raw_settings
            .and_then(|s| s.get("showBattleRecords"))
            .and_then(|v| v.as_bool())
            .unwrap_or(defaults.show_battle_records),
        crafting_items: raw_settings
            .and_then(|s| s.get("craftingItems"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or(defaults.crafting_items),
    };

    Ok(AppState {
        version: SAVE_VERSION,
        roster,
        goals,
        depot,
        profile,
        planner_settings,
    })
}

pub fn parse_save(text: &str) -> Result<AppState, StorageError> {
    let parsed: Value = serde_json::from_str(text)?;
    normalize_state(&parsed)
}

pub fn serialize_save(state: &AppState) -> Result<String, StorageError> {
    Ok(serde_json::to_string_pretty(state)?)
}

pub fn backup_path_for(path: &Path) -> PathBuf {
    let file_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("zoot_state");
    path.with_file_name(format!("{file_name}.backup.json"))
}

pub fn load_save_from_path(path: &Path) -> Result<AppState, StorageError> {
    let text = fs::read_to_string(path)?;
    parse_save(&text)
}

/// Loads `path`, falling back to `<stem>.backup.json` if `path` fails to read or parse.
/// Returns `(state, recovered_from_backup)`.
pub fn load_save_with_backup(path: &Path) -> Result<(AppState, bool), StorageError> {
    match load_save_from_path(path) {
        Ok(st) => Ok((st, false)),
        Err(primary_err) => {
            let backup = backup_path_for(path);
            if backup.is_file()
                && let Ok(st) = load_save_from_path(&backup)
            {
                return Ok((st, true));
            }
            Err(primary_err)
        }
    }
}

fn write_atomic_bytes(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("zoot_state.json");
    let tmp = path.with_file_name(format!("{file_name}.tmp"));
    fs::write(&tmp, bytes)?;
    if path.exists() {
        let backup = backup_path_for(path);
        let _ = fs::copy(path, backup);
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn save_to_path(path: &Path, state: &AppState) -> Result<(), StorageError> {
    let json = serialize_save(state)?;
    write_atomic_bytes(path, json.as_bytes())?;
    Ok(())
}

pub fn load_prefs(path: &Path) -> DesktopPrefs {
    let Ok(text) = fs::read_to_string(path) else {
        return DesktopPrefs::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_prefs(path: &Path, prefs: &DesktopPrefs) -> Result<(), StorageError> {
    let json = serde_json::to_string_pretty(prefs)?;
    write_atomic_bytes(path, json.as_bytes())?;
    Ok(())
}
