//! Game-data and save-file data structures matching `src/lib/types.ts`.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ingredient {
    pub id: String,
    pub quantity: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Branch {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillLevelGoalData {
    pub name: String,
    pub category: i32,
    #[serde(default)]
    pub ingredients: Vec<Ingredient>,
    pub skill_level: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EliteGoalData {
    pub name: String,
    pub category: i32,
    #[serde(default)]
    pub ingredients: Vec<Ingredient>,
    pub elite_level: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MasteryGoalData {
    pub name: String,
    pub category: i32,
    #[serde(default)]
    pub ingredients: Vec<Ingredient>,
    pub mastery_level: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleStageData {
    pub name: String,
    pub category: i32,
    #[serde(default)]
    pub ingredients: Vec<Ingredient>,
    pub module_level: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillData {
    pub skill_id: String,
    pub icon_id: Option<String>,
    pub skill_name: String,
    #[serde(default)]
    pub masteries: Vec<MasteryGoalData>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleData {
    pub module_name: String,
    pub module_id: String,
    pub type_name: String,
    #[serde(default)]
    pub stages: Vec<ModuleStageData>,
    #[serde(default)]
    pub is_cn_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperatorData {
    pub id: String,
    pub name: String,
    pub cn_name: String,
    pub rarity: u8,
    pub class: String,
    pub branch: Branch,
    #[serde(default)]
    pub is_cn_only: bool,
    #[serde(default)]
    pub factions: Vec<String>,
    #[serde(default)]
    pub factions_hidden: Vec<String>,
    #[serde(default)]
    pub pools: Vec<String>,
    #[serde(default)]
    pub skill_data: Vec<SkillData>,
    #[serde(default)]
    pub module_data: Vec<ModuleData>,
    #[serde(default)]
    pub potentials: Vec<String>,
    #[serde(default)]
    pub skill_levels: Vec<SkillLevelGoalData>,
    #[serde(default)]
    pub elite_levels: Vec<EliteGoalData>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub name: String,
    pub icon_id: String,
    pub tier: i32,
    pub sort_id: i64,
    #[serde(rename = "yield")]
    pub yield_count: Option<i64>,
    pub ingredients: Option<Vec<Ingredient>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skin {
    pub skin_id: String,
    pub skin_name: Option<String>,
    pub avatar_id: String,
    pub sort_id: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FactionData {
    pub power_name: String,
    pub power_code: String,
    pub power_level: i32,
    pub is_raw: bool,
    pub sort_id: i32,
}

/// One operator as stored in the local save file (`zoot.state.v1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operator {
    pub op_id: String,
    pub favorite: bool,
    pub potential: i32,
    pub elite: i32,
    pub level: i32,
    pub skill_level: i32,
    #[serde(default)]
    pub masteries: Vec<i32>,
    #[serde(default)]
    pub modules: BTreeMap<String, i32>,
    pub skin: Option<String>,
}

pub type Roster = BTreeMap<String, Operator>;
pub type Depot = BTreeMap<String, i64>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalKind {
    Elite,
    Level,
    SkillLevel,
    Mastery,
    Module,
}

/// One planned target state for an operator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannerGoal {
    pub id: String,
    pub op_id: String,
    #[serde(default)]
    pub order: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elite: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_level: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masteries: Option<BTreeMap<String, i32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modules: Option<BTreeMap<String, i32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Server {
    #[default]
    EN,
    JP,
    KR,
    TW,
    CN,
    B,
}

impl Server {
    pub fn as_str(self) -> &'static str {
        match self {
            Server::EN => "EN",
            Server::JP => "JP",
            Server::KR => "KR",
            Server::TW => "TW",
            Server::CN => "CN",
            Server::B => "B",
        }
    }

    pub fn from_code(s: &str) -> Option<Self> {
        match s {
            "EN" => Some(Server::EN),
            "JP" => Some(Server::JP),
            "KR" => Some(Server::KR),
            "TW" => Some(Server::TW),
            "CN" => Some(Server::CN),
            "B" => Some(Server::B),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportSlot {
    pub op_id: String,
    pub skill: i32,
    pub module: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorProfile {
    pub name: String,
    pub uid: String,
    pub server: Server,
    pub level: i32,
    pub onboard: String,
    pub assistant: Option<String>,
    pub supports: Vec<Option<SupportSlot>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannerSettings {
    pub include_crafting: bool,
    pub ignore_lmd: bool,
    pub show_battle_records: bool,
    #[serde(default)]
    pub crafting_items: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub version: u32,
    pub roster: Roster,
    pub goals: Vec<PlannerGoal>,
    pub depot: Depot,
    pub profile: DoctorProfile,
    pub planner_settings: PlannerSettings,
}

#[derive(Debug, Clone)]
pub struct GameData {
    pub operators: Vec<OperatorData>,
    pub operator_map: HashMap<String, OperatorData>,
    pub items: Vec<Item>,
    pub item_map: HashMap<String, Item>,
    pub skins: HashMap<String, Vec<Skin>>,
    pub factions: HashMap<String, FactionData>,
}
