//! Goal expansion, EXP/LMD leveling cost, material aggregation, crafting, and battle records.
//! Faithfully mirrors `src/lib/planner.ts`.

use crate::constants::{
    BATTLE_RECORD_IDS, ELITE_LMD_COST, EXP_COST_BY_ELITE, EXP_ID, LMD_COST_BY_ELITE, LMD_ID,
    battle_record_exp,
};
use crate::operator::{
    clamp, default_operator_object, max_level, max_promotion, max_skill_level,
    module_level_requirement,
};
use crate::types::{
    Depot, GameData, GoalKind, Ingredient, Item, Operator, OperatorData, PlannerGoal,
    PlannerSettings, Roster,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LevelingCost {
    pub exp: i64,
    pub lmd: i64,
    pub leveling_lmd: i64,
    pub elite_lmd: i64,
}

/// Leveling cost for a range across one or more promotions (based on ak-roster).
pub fn leveling_cost(
    rarity: u8,
    from_elite: i32,
    from_level: i32,
    to_elite: i32,
    to_level: i32,
) -> LevelingCost {
    let mut total = LevelingCost::default();
    for elite in from_elite..=to_elite {
        let Ok(elite_idx) = usize::try_from(elite) else {
            continue;
        };
        if elite_idx >= EXP_COST_BY_ELITE.len() {
            continue;
        }
        let start = if elite == from_elite { from_level } else { 1 };
        let end = if elite == to_elite {
            to_level
        } else {
            max_level(rarity, elite)
        };
        if end <= start {
            continue;
        }

        let start_idx = usize::try_from(start - 1).unwrap_or(0);
        let end_idx = usize::try_from(end - 1).unwrap_or(0);

        let exp_table = EXP_COST_BY_ELITE[elite_idx];
        let lmd_table = LMD_COST_BY_ELITE[elite_idx];
        let exp: i64 = exp_table
            .get(start_idx..end_idx.min(exp_table.len()))
            .unwrap_or(&[])
            .iter()
            .sum();
        let leveling_lmd: i64 = lmd_table
            .get(start_idx..end_idx.min(lmd_table.len()))
            .unwrap_or(&[])
            .iter()
            .sum();

        let elite_lmd = if elite == from_elite {
            0
        } else {
            ELITE_LMD_COST
                .get(usize::from(rarity))
                .and_then(|row| row.get(elite_idx.saturating_sub(1)))
                .copied()
                .unwrap_or(0)
        };

        total.exp += exp;
        total.leveling_lmd += leveling_lmd;
        total.elite_lmd += elite_lmd;
        total.lmd += leveling_lmd + elite_lmd;
    }
    total
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalTask {
    pub key: String,
    pub kind: GoalKind,
    pub title: String,
    pub from_label: String,
    pub to_label: String,
    pub ingredients: Vec<Ingredient>,
    pub complete: bool,
    pub warning: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GoalView {
    pub goal: PlannerGoal,
    pub op_data: OperatorData,
    pub op_state: Operator,
    pub tasks: Vec<GoalTask>,
    pub warnings: Vec<String>,
    pub complete: bool,
    pub from_label: String,
    pub to_label: String,
    pub target_elite: i32,
    pub target_level: i32,
    pub target_skill_level: i32,
}

fn sum_ingredients<'a>(lists: impl IntoIterator<Item = &'a [Ingredient]>) -> Vec<Ingredient> {
    let mut totals: BTreeMap<String, i64> = BTreeMap::new();
    for list in lists {
        for ing in list {
            *totals.entry(ing.id.clone()).or_insert(0) += ing.quantity;
        }
    }
    totals
        .into_iter()
        .map(|(id, quantity)| Ingredient { id, quantity })
        .collect()
}

pub fn resolve_operator(
    data: &GameData,
    roster: &Roster,
    op_id: &str,
) -> Option<(OperatorData, Operator)> {
    let data_op = data.operator_map.get(op_id)?.clone();
    let saved = roster
        .get(op_id)
        .cloned()
        .unwrap_or_else(|| default_operator_object(&data_op, false));
    Some((data_op, saved))
}

/// Expands one target-state goal into per-category task rows.
pub fn goal_view(goal: &PlannerGoal, roster: &Roster, data: &GameData) -> Option<GoalView> {
    let (data_op, op) = resolve_operator(data, roster, &goal.op_id)?;

    let rarity = data_op.rarity;
    let hard_max_elite = max_promotion(rarity);
    let from_elite = clamp(0, op.elite.max(0), hard_max_elite);
    let from_level = clamp(
        1,
        if op.level == 0 { 1 } else { op.level },
        max_level(rarity, from_elite),
    );

    let target_elite = clamp(from_elite, goal.elite.unwrap_or(from_elite), hard_max_elite);
    let mut target_level = goal.level.unwrap_or_else(|| {
        if target_elite > from_elite {
            max_level(rarity, target_elite)
        } else {
            from_level
        }
    });
    target_level = clamp(1, target_level, max_level(rarity, target_elite));
    if target_elite == from_elite {
        target_level = target_level.max(from_level);
    }

    let current_skill = if rarity > 2 {
        clamp(
            1,
            if op.skill_level == 0 {
                1
            } else {
                op.skill_level
            },
            7,
        )
    } else {
        0
    };
    let max_target_skill = max_skill_level(target_elite);
    let target_skill = clamp(
        current_skill,
        goal.skill_level.unwrap_or(current_skill),
        max_target_skill.max(current_skill),
    );

    let mut warnings = Vec::new();
    if let Some(req_skill) = goal.skill_level
        && req_skill > max_target_skill
    {
        let needed_elite = if max_target_skill >= 7 { 1 } else { 0 };
        warnings.push(format!(
            "Skill Level {req_skill} needs Elite {needed_elite}"
        ));
    }

    let mut tasks = Vec::new();

    // Promotions crossed -> promotion materials (including their LMD).
    for elite in (from_elite + 1)..=target_elite {
        let ingredients = usize::try_from(elite - 1)
            .ok()
            .and_then(|idx| data_op.elite_levels.get(idx))
            .map(|e| e.ingredients.clone())
            .unwrap_or_default();
        tasks.push(GoalTask {
            key: format!("elite-{elite}"),
            kind: GoalKind::Elite,
            title: format!("Elite {elite}"),
            from_label: format!("E{}", elite - 1),
            to_label: format!("E{elite}"),
            complete: ingredients.is_empty(),
            ingredients,
            warning: None,
        });
    }

    // Leveling per promotion; promotion LMD lives in elite tasks above.
    struct Range {
        elite: i32,
        start: i32,
        end: i32,
    }
    let mut level_ranges = Vec::new();
    if target_elite == from_elite {
        if target_level > from_level {
            level_ranges.push(Range {
                elite: from_elite,
                start: from_level,
                end: target_level,
            });
        }
    } else {
        for elite in from_elite..=target_elite {
            let start = if elite == from_elite { from_level } else { 1 };
            let end = if elite == target_elite {
                target_level
            } else {
                max_level(rarity, elite)
            };
            if end > start {
                level_ranges.push(Range { elite, start, end });
            }
        }
    }

    for range in level_ranges {
        let cost = leveling_cost(rarity, range.elite, range.start, range.elite, range.end);
        let mut ingredients = Vec::new();
        if cost.lmd > 0 {
            ingredients.push(Ingredient {
                id: LMD_ID.to_string(),
                quantity: cost.lmd,
            });
        }
        if cost.exp > 0 {
            ingredients.push(Ingredient {
                id: EXP_ID.to_string(),
                quantity: cost.exp,
            });
        }
        tasks.push(GoalTask {
            key: format!("level-{}-{}-{}", range.elite, range.start, range.end),
            kind: GoalKind::Level,
            title: format!("Level {} → {}", range.start, range.end),
            from_label: format!("E{}", range.elite),
            to_label: format!("E{}", range.elite),
            complete: ingredients.is_empty(),
            ingredients,
            warning: None,
        });
    }

    // Skill level.
    if target_skill > current_skill {
        let start_idx = usize::try_from((current_skill - 1).max(0)).unwrap_or(0);
        let end_idx = usize::try_from((target_skill - 1).max(0)).unwrap_or(0);
        let slice = data_op
            .skill_levels
            .get(start_idx..end_idx.min(data_op.skill_levels.len()))
            .unwrap_or(&[]);
        let ingredients = sum_ingredients(slice.iter().map(|l| l.ingredients.as_slice()));
        let required_elite = if target_skill <= 4 { 0 } else { 1 };
        tasks.push(GoalTask {
            key: format!("skill-{target_skill}"),
            kind: GoalKind::SkillLevel,
            title: format!("Skill Level {current_skill} → {target_skill}"),
            from_label: format!("SL{current_skill}"),
            to_label: format!("SL{target_skill}"),
            complete: ingredients.is_empty(),
            ingredients,
            warning: if target_elite < required_elite {
                Some(format!("Needs Elite {required_elite}"))
            } else {
                None
            },
        });
    }

    // Masteries: one independent task per skill.
    let mastery_ready = target_elite >= 2 && target_skill >= 7;
    if let Some(goal_masteries) = &goal.masteries {
        for (index_key, &target_raw) in goal_masteries {
            let Ok(index) = index_key.parse::<usize>() else {
                continue;
            };
            let Some(skill) = data_op.skill_data.get(index) else {
                continue;
            };
            let current = clamp(0, op.masteries.get(index).copied().unwrap_or(0), 3);
            let target = clamp(current, target_raw, 3);
            if target <= current {
                continue;
            }
            let start_idx = usize::try_from(current).unwrap_or(0);
            let end_idx = usize::try_from(target).unwrap_or(0);
            let slice = skill
                .masteries
                .get(start_idx..end_idx.min(skill.masteries.len()))
                .unwrap_or(&[]);
            let ingredients = sum_ingredients(slice.iter().map(|m| m.ingredients.as_slice()));
            tasks.push(GoalTask {
                key: format!("mastery-{index}"),
                kind: GoalKind::Mastery,
                title: format!("S{} · {}", index + 1, skill.skill_name),
                from_label: format!("M{current}"),
                to_label: format!("M{target}"),
                complete: ingredients.is_empty(),
                ingredients,
                warning: if mastery_ready {
                    None
                } else {
                    Some("Needs Elite 2 + Skill Level 7".to_string())
                },
            });
        }
    }

    // Modules: one independent task per module.
    let level_req = module_level_requirement(rarity);
    let module_ready = target_elite >= 2 && target_level >= level_req;
    if let Some(goal_modules) = &goal.modules {
        for (module_id, &target_raw) in goal_modules {
            let Some(module) = data_op
                .module_data
                .iter()
                .find(|entry| &entry.module_id == module_id)
            else {
                continue;
            };
            let current = clamp(0, op.modules.get(module_id).copied().unwrap_or(0), 3);
            let target = clamp(current, target_raw, 3);
            if target <= current {
                continue;
            }
            let start_idx = usize::try_from(current).unwrap_or(0);
            let end_idx = usize::try_from(target).unwrap_or(0);
            let slice = module
                .stages
                .get(start_idx..end_idx.min(module.stages.len()))
                .unwrap_or(&[]);
            let ingredients = sum_ingredients(slice.iter().map(|s| s.ingredients.as_slice()));
            tasks.push(GoalTask {
                key: format!("module-{module_id}"),
                kind: GoalKind::Module,
                title: format!("{} · {}", module.type_name, module.module_name),
                from_label: format!("Stage {current}"),
                to_label: format!("Stage {target}"),
                complete: ingredients.is_empty(),
                ingredients,
                warning: if module_ready {
                    None
                } else {
                    Some(format!("Needs Elite 2 + Lv {level_req}"))
                },
            });
        }
    }

    let complete = tasks.iter().all(|t| t.complete) && warnings.is_empty();

    Some(GoalView {
        goal: goal.clone(),
        op_data: data_op,
        op_state: op,
        tasks,
        warnings,
        complete,
        from_label: format!("E{from_elite} L{from_level}"),
        to_label: format!("E{target_elite} L{target_level}"),
        target_elite,
        target_level,
        target_skill_level: target_skill,
    })
}

pub fn current_goal_state(op: &Operator) -> (Option<i32>, Option<i32>, Option<i32>) {
    (
        Some(op.elite.max(0)),
        Some(op.level.max(1)),
        Some(op.skill_level.max(0)),
    )
}

#[derive(Debug, Clone)]
pub struct MaterialRow {
    pub id: String,
    pub item: Option<Item>,
    pub required: i64,
    pub have: i64,
    pub missing: i64,
    pub crafts: Option<i64>,
    pub can_craft: bool,
    pub is_parent: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MaterialPlan {
    pub raw: HashMap<String, i64>,
    pub expanded: HashMap<String, i64>,
    pub rows: Vec<MaterialRow>,
    pub farm_rows: Vec<MaterialRow>,
    pub total_lmd: i64,
    pub total_exp: i64,
    pub complete: bool,
    pub complete_ignoring_lmd: bool,
}

fn tier_of(data: &GameData, id: &str) -> i32 {
    data.item_map.get(id).map(|i| i.tier).unwrap_or(6)
}

/// Chips have a cyclic recipe graph in game data; treat them as farming leaves.
pub fn is_chip(name: &str) -> bool {
    name.contains(" Chip") || name.contains("Dualchip")
}

pub fn build_material_plan(
    goals: &[PlannerGoal],
    roster: &Roster,
    data: &GameData,
    depot: &Depot,
    settings: &PlannerSettings,
) -> MaterialPlan {
    let mut raw: HashMap<String, i64> = HashMap::new();

    for goal in goals {
        let Some(view) = goal_view(goal, roster, data) else {
            continue;
        };
        for task in &view.tasks {
            if task.complete {
                continue;
            }
            for ing in &task.ingredients {
                *raw.entry(ing.id.clone()).or_insert(0) += ing.quantity;
            }
        }
    }

    let mut expanded = raw.clone();
    let mut crafts: HashMap<String, i64> = HashMap::new();

    if settings.include_crafting && !settings.crafting_items.is_empty() {
        let craft_set: HashSet<&str> = settings.crafting_items.iter().map(String::as_str).collect();
        let mut queue: Vec<String> = expanded
            .keys()
            .filter(|id| {
                craft_set.contains(id.as_str())
                    && data
                        .item_map
                        .get(id.as_str())
                        .and_then(|i| i.ingredients.as_ref())
                        .is_some_and(|ings| !ings.is_empty())
            })
            .cloned()
            .collect();
        let mut expanded_ids: HashSet<String> = HashSet::new();

        while !queue.is_empty() {
            queue.sort_by(|a, b| {
                tier_of(data, b)
                    .cmp(&tier_of(data, a))
                    .then_with(|| a.cmp(b))
            });
            let id = queue.remove(0);
            if expanded_ids.contains(&id) {
                continue;
            }
            let Some(item) = data.item_map.get(&id) else {
                continue;
            };
            let Some(ingredients) = item.ingredients.as_ref().filter(|v| !v.is_empty()) else {
                continue;
            };
            if id == LMD_ID
                || id == EXP_ID
                || is_chip(&item.name)
                || !craft_set.contains(id.as_str())
            {
                continue;
            }

            let have = depot.get(&id).copied().unwrap_or(0);
            let need = expanded.get(&id).copied().unwrap_or(0);
            let shortfall = need - have;
            if shortfall <= 0 {
                continue;
            }

            expanded_ids.insert(id.clone());
            let yield_per = item.yield_count.unwrap_or(1).max(1);
            let times = (shortfall + yield_per - 1) / yield_per;
            crafts.insert(id.clone(), times);

            for ing in ingredients {
                if ing.id == LMD_ID && settings.ignore_lmd {
                    continue;
                }
                *expanded.entry(ing.id.clone()).or_insert(0) += ing.quantity * times;
                if !expanded_ids.contains(&ing.id) && craft_set.contains(ing.id.as_str()) {
                    queue.push(ing.id.clone());
                }
            }
        }
    }

    let mut rows: Vec<MaterialRow> = expanded
        .iter()
        .map(|(id, &required)| {
            let have = depot.get(id).copied().unwrap_or(0);
            let missing = (required - have).max(0);
            let item = data.item_map.get(id).cloned();
            let can_craft = item.as_ref().is_some_and(|it| {
                it.ingredients.as_ref().is_some_and(|v| !v.is_empty()) && !is_chip(&it.name)
            });
            let craft_count = crafts.get(id).copied();
            MaterialRow {
                id: id.clone(),
                item,
                required,
                have,
                missing,
                crafts: craft_count,
                can_craft,
                is_parent: craft_count.is_some(),
            }
        })
        .collect();

    rows.sort_by(|a, b| {
        let tier_a = a.item.as_ref().map(|i| i.tier).unwrap_or(0);
        let tier_b = b.item.as_ref().map(|i| i.tier).unwrap_or(0);
        tier_b.cmp(&tier_a).then_with(|| {
            let sort_a = a.item.as_ref().map(|i| i.sort_id).unwrap_or(0);
            let sort_b = b.item.as_ref().map(|i| i.sort_id).unwrap_or(0);
            sort_a.cmp(&sort_b).then_with(|| a.id.cmp(&b.id))
        })
    });

    let farm_rows: Vec<MaterialRow> = rows
        .iter()
        .filter(|row| !crafts.contains_key(&row.id) && row.missing > 0)
        .cloned()
        .collect();

    let total_lmd = expanded
        .get(LMD_ID)
        .or_else(|| raw.get(LMD_ID))
        .copied()
        .unwrap_or(0);
    let total_exp = raw.get(EXP_ID).copied().unwrap_or(0);

    let is_covered = |row: &MaterialRow| {
        if row.id == LMD_ID {
            settings.ignore_lmd || row.missing == 0
        } else if row.id == EXP_ID {
            true
        } else {
            row.missing == 0
        }
    };

    let complete = rows
        .iter()
        .all(|row| crafts.contains_key(&row.id) || is_covered(row));
    let complete_ignoring_lmd = rows
        .iter()
        .all(|row| row.id == LMD_ID || crafts.contains_key(&row.id) || row.missing == 0);

    MaterialPlan {
        raw,
        expanded,
        rows,
        farm_rows,
        total_lmd,
        total_exp,
        complete,
        complete_ignoring_lmd,
    }
}

pub fn can_craft_one(item_id: &str, depot: &Depot, data: &GameData, ignore_lmd: bool) -> bool {
    let Some(item) = data.item_map.get(item_id) else {
        return false;
    };
    let Some(ings) = item.ingredients.as_ref().filter(|v| !v.is_empty()) else {
        return false;
    };
    if is_chip(&item.name) {
        return false;
    }
    ings.iter().all(|ing| {
        if ing.id == LMD_ID && ignore_lmd {
            return true;
        }
        depot.get(&ing.id).copied().unwrap_or(0) >= ing.quantity
    })
}

/// Deducts one recipe's ingredients from `depot` and credits the item's yield.
pub fn craft_one(item_id: &str, depot: &mut Depot, data: &GameData) -> bool {
    let Some(item) = data.item_map.get(item_id) else {
        return false;
    };
    let Some(ings) = item.ingredients.as_ref().filter(|v| !v.is_empty()) else {
        return false;
    };
    for ing in ings {
        let current = depot.get(&ing.id).copied().unwrap_or(0);
        let next = (current - ing.quantity).max(0);
        if next == 0 {
            depot.remove(&ing.id);
        } else {
            depot.insert(ing.id.clone(), next);
        }
    }
    let yield_per = item.yield_count.unwrap_or(1).max(1);
    let next_item = depot.get(item_id).copied().unwrap_or(0) + yield_per;
    depot.insert(item_id.to_string(), next_item);
    true
}

pub fn auto_detect_craftable(plan: &MaterialPlan) -> Vec<String> {
    plan.rows
        .iter()
        .filter(|row| row.can_craft && row.id != LMD_ID && row.id != EXP_ID)
        .filter(|row| plan.raw.get(&row.id).copied().unwrap_or(0) > 0)
        .map(|row| row.id.clone())
        .collect()
}

pub fn all_craftable_ids(data: &GameData) -> Vec<String> {
    data.items
        .iter()
        .filter(|item| {
            item.ingredients.as_ref().is_some_and(|v| !v.is_empty()) && !is_chip(&item.name)
        })
        .map(|item| item.id.clone())
        .collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct PenguinItem {
    pub id: String,
    pub have: i64,
    pub need: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PenguinStatsExport {
    #[serde(rename = "@type")]
    pub doc_type: &'static str,
    pub items: Vec<PenguinItem>,
}

pub fn penguin_stats_export(
    plan: &MaterialPlan,
    depot: &Depot,
    data: &GameData,
) -> PenguinStatsExport {
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    for id in depot.keys() {
        ids.insert(id.as_str());
    }
    for id in plan.raw.keys() {
        ids.insert(id.as_str());
    }
    let items = ids
        .into_iter()
        .filter(|id| data.item_map.contains_key(*id))
        .map(|id| PenguinItem {
            id: id.to_string(),
            have: depot.get(id).copied().unwrap_or(0),
            need: plan.raw.get(id).copied().unwrap_or(0),
        })
        .collect();

    PenguinStatsExport {
        doc_type: "@penguin-statistics/planner/config",
        items,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordNeed {
    pub id: &'static str,
    pub value: i64,
    pub have: i64,
    pub need: i64,
}

/// Greedy conversion of an EXP total into battle records, stock first, largest first.
pub fn battle_record_plan(exp_needed: i64, depot: &Depot) -> Vec<RecordNeed> {
    let mut remaining = exp_needed.max(0);
    let mut needs: Vec<RecordNeed> = BATTLE_RECORD_IDS
        .iter()
        .map(|&id| RecordNeed {
            id,
            value: battle_record_exp(id).unwrap_or(1),
            have: depot.get(id).copied().unwrap_or(0),
            need: 0,
        })
        .collect();

    for record in &mut needs {
        let used = record.have.min(remaining / record.value);
        remaining -= used * record.value;
        record.have -= used;
    }
    for record in &mut needs {
        if remaining <= 0 {
            break;
        }
        let count = (remaining / record.value) + i64::from(remaining % record.value > 0);
        if count > 0 {
            record.need += count;
            remaining -= count * record.value;
        }
    }
    needs
}
