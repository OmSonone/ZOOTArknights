//! Operator progression rules and state mutations (`src/lib/operator.ts`).

use crate::constants::{
    MAX_LEVEL_BY_RARITY, MAX_PROMOTION_BY_RARITY, MAX_SKILL_LEVEL_BY_PROMOTION,
    MODULE_REQ_BY_RARITY, get_max_potential,
};
use crate::types::{Operator, OperatorData, Skin};
use std::collections::BTreeMap;

pub fn clamp(min: i32, value: i32, max: i32) -> i32 {
    value.clamp(min, max)
}

pub fn max_level(rarity: u8, elite: i32) -> i32 {
    let Ok(elite_idx) = usize::try_from(elite) else {
        return 0;
    };
    MAX_LEVEL_BY_RARITY
        .get(usize::from(rarity))
        .and_then(|levels| levels.get(elite_idx))
        .copied()
        .unwrap_or(0)
}

pub fn max_promotion(rarity: u8) -> i32 {
    MAX_PROMOTION_BY_RARITY
        .get(usize::from(rarity))
        .copied()
        .unwrap_or(0)
}

pub fn max_skill_level(elite: i32) -> i32 {
    let Ok(elite_idx) = usize::try_from(elite) else {
        return 0;
    };
    MAX_SKILL_LEVEL_BY_PROMOTION
        .get(elite_idx)
        .copied()
        .unwrap_or(0)
}

pub fn module_level_requirement(rarity: u8) -> i32 {
    MODULE_REQ_BY_RARITY
        .get(usize::from(rarity))
        .copied()
        .unwrap_or(99)
}

pub fn num_skills(data: &OperatorData) -> usize {
    data.skill_data.len()
}

fn reset_modules(modules: &BTreeMap<String, i32>, value: i32) -> BTreeMap<String, i32> {
    modules.keys().map(|id| (id.clone(), value)).collect()
}

/// Placeholder operator record for an unowned (or freshly added) operator.
pub fn default_operator_object(data: &OperatorData, owned: bool) -> Operator {
    let skill_count = data.skill_data.len();
    let default_mastery = if owned { 0 } else { -1 };
    let default_module = if owned { 0 } else { -1 };

    Operator {
        op_id: data.id.clone(),
        favorite: false,
        potential: if owned { 1 } else { 0 },
        elite: if owned { 0 } else { -1 },
        level: if owned { 1 } else { 0 },
        skill_level: if owned { 1 } else { 0 },
        masteries: vec![default_mastery; skill_count],
        modules: data
            .module_data
            .iter()
            .map(|m| (m.module_id.clone(), default_module))
            .collect(),
        skin: None,
    }
}

pub fn change_owned(op: &Operator, value: bool) -> Operator {
    let mut next = op.clone();
    if !value {
        next.potential = 0;
        next.elite = -1;
        next.level = 0;
        next.skill_level = 0;
        next.masteries.fill(-1);
        next.modules = reset_modules(&next.modules, -1);
    } else {
        next.potential = 1;
        next.elite = 0;
        next.level = 1;
        next.skill_level = 1;
        next.masteries.fill(0);
        next.modules = reset_modules(&next.modules, 0);
    }
    next
}

pub fn change_favorite(op: &Operator, value: bool) -> Operator {
    let mut next = op.clone();
    next.favorite = value;
    next
}

pub fn change_potential(op: &Operator, value: i32) -> Operator {
    let mut next = op.clone();
    next.potential = clamp(1, value, get_max_potential(&op.op_id));
    next
}

pub fn change_promotion(
    op: &Operator,
    data: &OperatorData,
    value: i32,
    skins: Option<&[Skin]>,
) -> Operator {
    let mut next = op.clone();
    next.elite = clamp(0, value, max_promotion(data.rarity));
    if value > op.elite {
        next.level = 1;
    }
    next.level = clamp(1, next.level, max_level(data.rarity, next.elite));
    next.skill_level = clamp(1, next.skill_level, max_skill_level(next.elite));
    if next.elite < 2 {
        next.masteries.fill(0);
        next.modules = reset_modules(&next.modules, 0);
    }
    if let (Some(equipped_id), Some(skin_list)) = (&next.skin, skins)
        && let Some(equipped) = skin_list.iter().find(|s| &s.avatar_id == equipped_id)
        && ((equipped.sort_id == -1 && next.elite < 2)
            || (equipped.sort_id == -2 && next.elite < 1))
    {
        next.skin = None;
    }
    next
}

pub fn change_level(op: &Operator, data: &OperatorData, value: i32) -> Operator {
    let mut next = op.clone();
    next.level = clamp(1, value, max_level(data.rarity, next.elite));
    if next.level < module_level_requirement(data.rarity) {
        next.modules = reset_modules(&next.modules, 0);
    }
    next
}

pub fn change_skill_level(op: &Operator, data: &OperatorData, value: i32) -> Operator {
    let mut next = op.clone();
    if data.rarity < 3 {
        next.skill_level = 0;
        return next;
    }
    next.skill_level = clamp(1, value, max_skill_level(next.elite));
    if next.skill_level < 7 {
        next.masteries.fill(0);
    }
    next
}

pub fn change_mastery(op: &Operator, data: &OperatorData, index: usize, value: i32) -> Operator {
    if op.elite != 2 || op.skill_level != 7 || index >= num_skills(data) {
        return op.clone();
    }
    let mut next = op.clone();
    if next.masteries.len() < num_skills(data) {
        next.masteries.resize(num_skills(data), 0);
    }
    next.masteries[index] = clamp(0, value, 3);
    next
}

pub fn change_module(op: &Operator, data: &OperatorData, module_id: &str, value: i32) -> Operator {
    if op.elite != 2 || op.level < module_level_requirement(data.rarity) {
        return op.clone();
    }
    if !op.modules.contains_key(module_id) {
        return op.clone();
    }
    let mut next = op.clone();
    next.modules
        .insert(module_id.to_string(), clamp(0, value, 3));
    next
}

pub fn change_skin(op: &Operator, avatar_id: Option<String>) -> Operator {
    let mut next = op.clone();
    next.skin = avatar_id;
    next
}

/// True when promotion, level, skill, masteries, modules, and potential are all maxed.
pub fn is_maxed(data: &OperatorData, op: &Operator) -> bool {
    if op.potential <= 0 {
        return false;
    }
    if op.elite != max_promotion(data.rarity) {
        return false;
    }
    if op.level != max_level(data.rarity, op.elite) {
        return false;
    }
    if data.rarity > 2 && op.skill_level != 7 {
        return false;
    }
    if max_promotion(data.rarity) == 2 {
        let masteries_done =
            (0..data.skill_data.len()).all(|idx| op.masteries.get(idx).copied().unwrap_or(0) == 3);
        if !masteries_done {
            return false;
        }
        let modules_done = data
            .module_data
            .iter()
            .filter(|m| !m.is_cn_only)
            .all(|m| op.modules.get(&m.module_id).copied().unwrap_or(0) == 3);
        if !modules_done {
            return false;
        }
    }
    op.potential == get_max_potential(&op.op_id)
}

/// Completion ratio (`0.0..=1.0`) across promotion, level, skills, masteries, and modules.
pub fn completion(data: &OperatorData, op: &Operator) -> f64 {
    if op.potential <= 0 {
        return 0.0;
    }
    let mut parts = Vec::new();
    let max_promo = max_promotion(data.rarity).max(1) as f64;
    parts.push((op.elite.max(0) as f64) / max_promo);

    let max_lv = max_level(data.rarity, op.elite).max(1) as f64;
    parts.push((op.level.max(0) as f64) / max_lv);

    if data.rarity > 2 {
        parts.push((op.skill_level.max(0) as f64) / 7.0);
    }
    if op.elite == 2 {
        for i in 0..data.skill_data.len() {
            let m = op.masteries.get(i).copied().unwrap_or(0).max(0) as f64;
            parts.push(m / 3.0);
        }
        for m in &data.module_data {
            if !m.is_cn_only {
                let st = op.modules.get(&m.module_id).copied().unwrap_or(0).max(0) as f64;
                parts.push(st / 3.0);
            }
        }
    }
    if parts.is_empty() {
        0.0
    } else {
        parts.iter().sum::<f64>() / (parts.len() as f64)
    }
}
