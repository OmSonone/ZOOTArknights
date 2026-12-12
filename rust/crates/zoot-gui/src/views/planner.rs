use crate::image_cache::{ImageCache, avatar_url};
use crate::theme::{
    Palette, ThemeMode, badge_pill, chevron_button, compact_button, danger_button, format_number,
    icon_close_button, neu_card, neu_chip, neu_divider, neu_input, neu_switch, neu_well,
    primary_button, rarity_color, secondary_button, seg_pill, semibold_text, stat_tile,
    stat_tile_width, tier_color,
};
use crate::views::depot::{
    DepotState, item_qty_pill, item_qty_pill_width, paint_item_icon, show_depot,
};
use crate::views::roster::paint_portrait;
use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Vec2};
use std::collections::{BTreeMap, HashSet};
use zoot_core::constants::{EXP_ID, LMD_ID};
use zoot_core::operator::{
    change_level, change_mastery, change_module, change_owned, change_promotion,
    change_skill_level, clamp, default_operator_object, max_level, max_promotion, max_skill_level,
    module_level_requirement,
};
use zoot_core::planner::{
    MaterialPlan, all_craftable_ids, auto_detect_craftable, battle_record_plan,
    build_material_plan, can_craft_one, craft_one, goal_view, penguin_stats_export,
};
use zoot_core::types::{AppState, GameData, PlannerGoal};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialTab {
    Farm,
    All,
    Depot,
}

impl MaterialTab {
    pub fn as_str(self) -> &'static str {
        match self {
            MaterialTab::Farm => "farm",
            MaterialTab::All => "all",
            MaterialTab::Depot => "depot",
        }
    }

    pub fn from_code(s: &str) -> Self {
        match s {
            "all" => MaterialTab::All,
            "depot" => MaterialTab::Depot,
            _ => MaterialTab::Farm,
        }
    }
}

pub struct GoalDraft {
    pub editing_id: Option<String>,
    pub op_id: String,
    pub op_search: String,
    pub op_picker_open: bool,
    pub elite: i32,
    pub level: i32,
    pub skill_level: i32,
    pub masteries: BTreeMap<String, i32>,
    pub modules: BTreeMap<String, i32>,
}

pub struct PlannerViewState {
    pub draft: Option<GoalDraft>,
    pub material_tab: MaterialTab,
    pub only_missing: bool,
    pub depot_state: DepotState,
    pub expanded_goals: HashSet<String>,
    pub next_goal_counter: u64,
}

impl Default for PlannerViewState {
    fn default() -> Self {
        Self {
            draft: None,
            material_tab: MaterialTab::Farm,
            only_missing: false,
            depot_state: DepotState::default(),
            expanded_goals: HashSet::new(),
            next_goal_counter: 1,
        }
    }
}

fn make_new_goal_draft(op_id: &str, app_state: &AppState, data: &GameData) -> Option<GoalDraft> {
    let op_data = data.operator_map.get(op_id)?;
    let saved = app_state
        .roster
        .get(op_id)
        .cloned()
        .unwrap_or_else(|| default_operator_object(op_data, false));
    let max_promo = max_promotion(op_data.rarity);
    let cur_elite = clamp(0, saved.elite.max(0), max_promo);
    let cur_level = clamp(1, saved.level.max(1), max_level(op_data.rarity, cur_elite));
    let cur_skill = if op_data.rarity > 2 {
        clamp(1, saved.skill_level, 7)
    } else {
        0
    };
    Some(GoalDraft {
        editing_id: None,
        op_id: op_id.to_string(),
        op_search: String::new(),
        op_picker_open: false,
        elite: cur_elite,
        level: cur_level,
        skill_level: cur_skill,
        masteries: BTreeMap::new(),
        modules: BTreeMap::new(),
    })
}

impl PlannerViewState {
    pub fn open_new_goal(&mut self, op_id: &str, app_state: &AppState, data: &GameData) {
        if let Some(draft) = make_new_goal_draft(op_id, app_state, data) {
            self.draft = Some(draft);
        }
    }

    fn open_edit_goal(&mut self, goal: &PlannerGoal, app_state: &AppState, data: &GameData) {
        let Some(op_data) = data.operator_map.get(&goal.op_id) else {
            return;
        };
        let saved = app_state
            .roster
            .get(&goal.op_id)
            .cloned()
            .unwrap_or_else(|| default_operator_object(op_data, false));
        let max_promo = max_promotion(op_data.rarity);
        let cur_elite = clamp(0, saved.elite.max(0), max_promo);
        let cur_level = clamp(1, saved.level.max(1), max_level(op_data.rarity, cur_elite));
        let elite = clamp(cur_elite, goal.elite.unwrap_or(cur_elite), max_promo);
        let min_lv = if elite == cur_elite { cur_level } else { 1 };
        let level = clamp(
            min_lv,
            goal.level.unwrap_or(min_lv),
            max_level(op_data.rarity, elite),
        );
        let skill_level = if op_data.rarity > 2 {
            clamp(
                saved.skill_level.max(1),
                goal.skill_level.unwrap_or(saved.skill_level.max(1)),
                max_skill_level(elite).max(saved.skill_level),
            )
        } else {
            0
        };
        self.draft = Some(GoalDraft {
            editing_id: Some(goal.id.clone()),
            op_id: goal.op_id.clone(),
            op_search: String::new(),
            op_picker_open: false,
            elite,
            level,
            skill_level,
            masteries: goal.masteries.clone().unwrap_or_default(),
            modules: goal.modules.clone().unwrap_or_default(),
        });
    }
}

pub enum PlannerAction {
    None,
    Mutated(Option<String>),
    Toast(String),
    PrefsChanged,
}

pub fn show_planner(
    ui: &mut egui::Ui,
    state: &mut PlannerViewState,
    app_state: &mut AppState,
    data: &GameData,
    images: &mut ImageCache,
    p: Palette,
    mode: ThemeMode,
) -> PlannerAction {
    let mut action = PlannerAction::None;

    let plan = build_material_plan(
        &app_state.goals,
        &app_state.roster,
        data,
        &app_state.depot,
        &app_state.planner_settings,
    );

    let avail_w = ui.available_width();
    let cols = if avail_w >= 600.0 { 4 } else { 2 };
    let tile_w = stat_tile_width(avail_w, cols, 12.0);
    let open_goals = app_state
        .goals
        .iter()
        .filter(|g| !goal_view(g, &app_state.roster, data).is_some_and(|v| v.complete))
        .count();

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(12.0);
        stat_tile(
            ui,
            p,
            "Open Goals",
            &open_goals.to_string(),
            Some(&format!("of {} total", app_state.goals.len())),
            tile_w,
        );
        stat_tile(
            ui,
            p,
            "Total LMD",
            &format_number(plan.total_lmd),
            None,
            tile_w,
        );
        stat_tile(
            ui,
            p,
            "Total EXP",
            &format_number(plan.total_exp),
            None,
            tile_w,
        );
        stat_tile(
            ui,
            p,
            "To Farm",
            &plan.farm_rows.len().to_string(),
            Some(if plan.complete && !app_state.goals.is_empty() {
                "Ready!"
            } else {
                "material types"
            }),
            tile_w,
        );
    });

    ui.add_space(14.0);

    let avail_h = ui.available_height().max(280.0);

    if avail_w < 860.0 {
        let panel_w = (avail_w - 14.0).max(260.0);
        egui::ScrollArea::vertical()
            .id_salt("planner_narrow_scroll")
            .auto_shrink([false, false])
            .max_width(avail_w)
            .max_height(avail_h)
            .show(ui, |ui| {
                ui.set_width(avail_w);
                let ga =
                    draw_goals_panel(ui, state, app_state, data, images, p, mode, panel_w, 420.0);
                if !matches!(ga, PlannerAction::None) {
                    action = ga;
                }
                ui.add_space(16.0);
                let ma = draw_materials_panel(
                    ui, state, app_state, data, &plan, images, p, panel_w, 440.0,
                );
                if !matches!(ma, PlannerAction::None) {
                    action = ma;
                }
            });
    } else {
        let col_gap = 18.0;
        let left_w = ((avail_w - col_gap) * 0.46).clamp(320.0, 580.0);
        let right_w = (avail_w - left_w - col_gap).max(320.0);

        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_max_width(left_w);
                    let ga = draw_goals_panel(
                        ui,
                        state,
                        app_state,
                        data,
                        images,
                        p,
                        mode,
                        left_w,
                        (avail_h - 76.0).max(180.0),
                    );
                    if !matches!(ga, PlannerAction::None) {
                        action = ga;
                    }
                },
            );

            ui.add_space(col_gap);

            ui.allocate_ui_with_layout(
                Vec2::new(right_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_max_width(right_w);
                    let ma = draw_materials_panel(
                        ui,
                        state,
                        app_state,
                        data,
                        &plan,
                        images,
                        p,
                        right_w,
                        (avail_h - 240.0).max(200.0),
                    );
                    if !matches!(ma, PlannerAction::None) {
                        action = ma;
                    }
                },
            );
        });
    }

    action
}

#[allow(clippy::too_many_arguments)]
fn draw_goals_panel(
    ui: &mut egui::Ui,
    state: &mut PlannerViewState,
    app_state: &mut AppState,
    data: &GameData,
    images: &mut ImageCache,
    p: Palette,
    mode: ThemeMode,
    panel_w: f32,
    scroll_max_h: f32,
) -> PlannerAction {
    let mut action = PlannerAction::None;
    let left_inner_w = (panel_w - 50.0).max(210.0);

    neu_card(p).show(ui, |ui| {
        ui.set_width(left_inner_w);
        ui.set_max_width(left_inner_w);
        ui.horizontal(|ui| {
            ui.label(semibold_text("Goals", 16.0, p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_button(ui, p, "+ New Goal").clicked() {
                                let default_op = data
                                    .operators
                                    .iter()
                                    .find(|o| {
                                        app_state
                                            .roster
                                            .get(&o.id)
                                            .is_some_and(|r| r.potential > 0)
                                    })
                                    .or_else(|| data.operators.first())
                                    .map(|o| o.id.as_str())
                                    .unwrap_or("char_172_svrash")
                                    .to_string();
                                state.open_new_goal(&default_op, app_state, data);
                            }
                            if !app_state.goals.is_empty()
                                && danger_button(ui, p, "Clear all").clicked()
                            {
                                app_state.goals.clear();
                                action = PlannerAction::Mutated(Some("All goals cleared".to_string()));
                            }
                        });
                    });
                    ui.add_space(8.0);

                    egui::ScrollArea::vertical()
                        .id_salt("planner_goals_scroll")
                        .auto_shrink([false, false])
                        .max_width(left_inner_w)
                        .max_height(scroll_max_h)
                        .show(ui, |ui| {
                            ui.set_width(left_inner_w);
                            ui.set_max_width(left_inner_w);
                            let goal_inner_w = (left_inner_w - 30.0).max(200.0);
                            if let Some(draft) = &mut state.draft {
                                let mut close_draft = false;
                                let mut save_draft: Option<PlannerGoal> = None;

                                neu_well(p).show(ui, |ui| {
                                    ui.set_width(goal_inner_w);
                                    ui.set_max_width(goal_inner_w);
                                    ui.label(semibold_text(
                                        if draft.editing_id.is_some() {
                                            "Edit Goal"
                                        } else {
                                            "New Goal"
                                        },
                                        14.5,
                                        p.text,
                                    ));
                                    ui.add_space(4.0);

                                    let selected_op_name = data
                                        .operator_map
                                        .get(&draft.op_id)
                                        .map(|o| format!("{} ({}★)", o.name, o.rarity))
                                        .unwrap_or_else(|| draft.op_id.clone());

                                    let mut picked_new: Option<String> = None;
                                    let q = draft.op_search.trim().to_lowercase();
                                    let matches: Vec<_> = if draft.editing_id.is_none() {
                                        data.operators
                                            .iter()
                                            .filter(|o| {
                                                q.is_empty()
                                                    || o.name.to_lowercase().contains(&q)
                                                    || o.cn_name.to_lowercase().contains(&q)
                                            })
                                            .take(60)
                                            .collect()
                                    } else {
                                        Vec::new()
                                    };

                                    ui.horizontal(|ui| {
                                        ui.label("Operator:");
                                        if draft.editing_id.is_some() {
                                            ui.label(semibold_text(&selected_op_name, 14.0, p.text));
                                        } else {
                                            let search_resp = neu_input(
                                                ui,
                                                p,
                                                &mut draft.op_search,
                                                "Search op…",
                                                160.0,
                                                false,
                                                true,
                                            );
                                            if search_resp.gained_focus() || search_resp.changed() {
                                                draft.op_picker_open = true;
                                            }
                                            if search_resp.lost_focus()
                                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                                && let Some(first) = matches.first()
                                            {
                                                picked_new = Some(first.id.clone());
                                            }
                                            egui::ComboBox::from_id_salt("goal_op_combo")
                                                .width(195.0)
                                                .truncate()
                                                .selected_text(&selected_op_name)
                                                .show_ui(ui, |ui| {
                                                    for op in &matches {
                                                        let lbl =
                                                            format!("{} ({}★)", op.name, op.rarity);
                                                        if ui
                                                            .selectable_label(
                                                                op.id == draft.op_id,
                                                                lbl,
                                                            )
                                                            .clicked()
                                                        {
                                                            picked_new = Some(op.id.clone());
                                                        }
                                                    }
                                                });
                                        }
                                    });

                                    if draft.editing_id.is_none()
                                        && (draft.op_picker_open || !q.is_empty())
                                    {
                                        let picker_w = (goal_inner_w - 28.0).max(160.0);
                                        let row_w = (picker_w - 14.0).max(120.0);
                                        egui::Frame::new()
                                            .fill(p.surface)
                                            .corner_radius(CornerRadius::same(10))
                                            .inner_margin(Margin::same(8))
                                            .show(ui, |ui| {
                                                ui.set_width(picker_w);
                                                ui.set_max_width(picker_w);
                                                ui.horizontal(|ui| {
                                                    let hint = if q.is_empty() {
                                                        format!(
                                                            "Showing top {} of {} operators — type to filter",
                                                            matches.len(),
                                                            data.operators.len()
                                                        )
                                                    } else {
                                                        format!(
                                                            "{} match{}",
                                                            matches.len(),
                                                            if matches.len() == 1 { "" } else { "es" }
                                                        )
                                                    };
                                                    ui.label(
                                                        RichText::new(hint)
                                                            .color(p.text_faint)
                                                            .small(),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if icon_close_button(
                                                                ui,
                                                                p,
                                                                "Close operator list",
                                                            )
                                                            .clicked()
                                                            {
                                                                draft.op_picker_open = false;
                                                                draft.op_search.clear();
                                                            }
                                                        },
                                                    );
                                                });
                                                ui.add_space(4.0);
                                                if matches.is_empty() {
                                                    ui.label(
                                                        RichText::new("No matching operators.")
                                                            .color(p.text_soft)
                                                            .small(),
                                                    );
                                                } else {
                                                    egui::ScrollArea::vertical()
                                                        .id_salt("goal_op_search_results")
                                                        .auto_shrink([false, false])
                                                        .max_width(picker_w)
                                                        .max_height(176.0)
                                                        .show_rows(
                                                            ui,
                                                            36.0,
                                                            matches.len(),
                                                            |ui, range| {
                                                                ui.set_width(picker_w);
                                                                for idx in range {
                                                                    let op = matches[idx];
                                                                    let sel = op.id == draft.op_id;
                                                                    let saved =
                                                                        app_state.roster.get(&op.id);
                                                                    let owned = saved.is_some_and(
                                                                        |s| s.potential > 0,
                                                                    );
                                                                    let elite = saved
                                                                        .map(|s| s.elite)
                                                                        .unwrap_or(0);
                                                                    let skin = saved.and_then(|s| {
                                                                        s.skin.as_deref()
                                                                    });
                                                                    let av = avatar_url(
                                                                        &op.id,
                                                                        if owned { elite } else { 0 },
                                                                        if owned { skin } else { None },
                                                                    );

                                                                    let (r_rect, r_resp) = ui
                                                                        .allocate_exact_size(
                                                                            Vec2::new(row_w, 32.0),
                                                                            egui::Sense::click(),
                                                                        );
                                                                    let r_fill = if sel {
                                                                        p.accent_soft
                                                                    } else if r_resp.hovered() {
                                                                        p.surface_hover
                                                                    } else {
                                                                        Color32::TRANSPARENT
                                                                    };
                                                                    ui.painter().rect_filled(
                                                                        r_rect,
                                                                        CornerRadius::same(8),
                                                                        r_fill,
                                                                    );

                                                                    let p_rect = Rect::from_min_size(
                                                                        Pos2::new(
                                                                            r_rect.left() + 6.0,
                                                                            r_rect.center().y
                                                                                - 12.0,
                                                                        ),
                                                                        Vec2::splat(24.0),
                                                                    );
                                                                    paint_portrait(
                                                                        ui,
                                                                        p_rect,
                                                                        images.get(&av),
                                                                        &op.name,
                                                                        owned,
                                                                        rarity_color(op.rarity, mode),
                                                                        p,
                                                                    );

                                                                    let right_pad = if owned {
                                                                        56.0
                                                                    } else {
                                                                        8.0
                                                                    };
                                                                    let lbl_w = (row_w
                                                                        - 38.0
                                                                        - right_pad)
                                                                        .max(60.0);
                                                                    let col = if sel {
                                                                        p.accent_text
                                                                    } else {
                                                                        p.text
                                                                    };
                                                                    let galley = ui.painter().layout(
                                                                        format!(
                                                                            "{} ({}★)",
                                                                            op.name, op.rarity
                                                                        ),
                                                                        egui::FontId::proportional(
                                                                            13.0,
                                                                        ),
                                                                        col,
                                                                        lbl_w,
                                                                    );
                                                                    ui.painter().galley(
                                                                        Pos2::new(
                                                                            r_rect.left() + 36.0,
                                                                            r_rect.center().y
                                                                                - galley.size().y
                                                                                    * 0.5,
                                                                        ),
                                                                        galley,
                                                                        col,
                                                                    );
                                                                    if owned {
                                                                        ui.painter().text(
                                                                            Pos2::new(
                                                                                r_rect.right()
                                                                                    - 8.0,
                                                                                r_rect.center().y,
                                                                            ),
                                                                            egui::Align2::RIGHT_CENTER,
                                                                            "Owned",
                                                                            egui::FontId::proportional(11.0),
                                                                            p.success,
                                                                        );
                                                                    }

                                                                    if r_resp
                                                                        .on_hover_cursor(
                                                                            egui::CursorIcon::PointingHand,
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        picked_new =
                                                                            Some(op.id.clone());
                                                                    }
                                                                    ui.add_space(4.0);
                                                                }
                                                            },
                                                        );
                                                }
                                            });
                                    }

                                    if let Some(new_id) = picked_new
                                        && let Some(new_draft) =
                                            make_new_goal_draft(&new_id, app_state, data)
                                    {
                                        *draft = new_draft;
                                    }

                                    if let Some(op_data) = data.operator_map.get(&draft.op_id) {
                                        if draft.editing_id.is_none()
                                            && app_state.goals.iter().any(|g| g.op_id == op_data.id)
                                        {
                                            ui.label(
                                                RichText::new(
                                                    "This operator already has a goal — adding another sums materials from both.",
                                                )
                                                .color(p.warning)
                                                .small(),
                                            );
                                        }

                                        let base = app_state
                                            .roster
                                            .get(&op_data.id)
                                            .cloned()
                                            .unwrap_or_else(|| default_operator_object(op_data, false));
                                        let max_promo = max_promotion(op_data.rarity);
                                        let cur_elite = clamp(0, base.elite.max(0), max_promo);
                                        let cur_level = clamp(
                                            1,
                                            base.level.max(1),
                                            max_level(op_data.rarity, cur_elite),
                                        );
                                        let cur_skill = if op_data.rarity > 2 {
                                            clamp(1, base.skill_level.max(1), 7)
                                        } else {
                                            0
                                        };

                                        draft.elite = clamp(cur_elite, draft.elite, max_promo);
                                        let min_lv =
                                            if draft.elite == cur_elite { cur_level } else { 1 };
                                        let max_lv = max_level(op_data.rarity, draft.elite);
                                        draft.level = clamp(min_lv, draft.level, max_lv);

                                        ui.horizontal(|ui| {
                                            ui.label("Elite:");
                                            neu_well(p).inner_margin(Margin::same(4)).show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    for e in 0..=max_promo {
                                                        ui.add_enabled_ui(e >= cur_elite, |ui| {
                                                            if seg_pill(
                                                                ui,
                                                                p,
                                                                draft.elite == e,
                                                                format!("E{e}"),
                                                            )
                                                            .clicked()
                                                            {
                                                                draft.elite = e;
                                                                let new_min = if e == cur_elite {
                                                                    cur_level
                                                                } else {
                                                                    1
                                                                };
                                                                let new_max =
                                                                    max_level(op_data.rarity, e);
                                                                draft.level = clamp(
                                                                    new_min,
                                                                    if e > cur_elite {
                                                                        new_max
                                                                    } else {
                                                                        draft.level
                                                                    },
                                                                    new_max,
                                                                );
                                                                if op_data.rarity > 2 {
                                                                    draft.skill_level = clamp(
                                                                        cur_skill,
                                                                        draft.skill_level,
                                                                        max_skill_level(e)
                                                                            .max(cur_skill),
                                                                    );
                                                                }
                                                            }
                                                        });
                                                    }
                                                });
                                            });
                                            if compact_button(ui, p, "Max all").clicked() {
                                                draft.elite = max_promo;
                                                draft.level = max_level(op_data.rarity, max_promo);
                                                draft.skill_level =
                                                    if op_data.rarity > 2 { 7 } else { 0 };
                                                if max_promo >= 2 && op_data.rarity > 3 {
                                                    for i in 0..op_data.skill_data.len() {
                                                        draft.masteries.insert(i.to_string(), 3);
                                                    }
                                                    for m in &op_data.module_data {
                                                        draft.modules.insert(m.module_id.clone(), 3);
                                                    }
                                                }
                                            }
                                        });

                                        ui.horizontal(|ui| {
                                            ui.label("Level:");
                                            ui.add(egui::Slider::new(
                                                &mut draft.level,
                                                min_lv..=max_lv,
                                            ));
                                            if compact_button(ui, p, "Max").clicked() {
                                                draft.level = max_lv;
                                            }
                                        });

                                        if op_data.rarity > 2 {
                                            let max_sl = max_skill_level(draft.elite);
                                            ui.horizontal(|ui| {
                                                ui.label("Skill Lv:");
                                                neu_well(p).inner_margin(Margin::same(4)).show(
                                                    ui,
                                                    |ui| {
                                                        ui.horizontal(|ui| {
                                                            for sl in 1..=7 {
                                                                ui.add_enabled_ui(
                                                                    sl >= cur_skill && sl <= max_sl,
                                                                    |ui| {
                                                                        if seg_pill(
                                                                            ui,
                                                                            p,
                                                                            draft.skill_level == sl,
                                                                            sl.to_string(),
                                                                        )
                                                                        .clicked()
                                                                        {
                                                                            draft.skill_level = sl;
                                                                        }
                                                                    },
                                                                );
                                                            }
                                                        });
                                                    },
                                                );
                                            });
                                        }

                                        if !op_data.skill_data.is_empty() && max_promo >= 2 {
                                            let m_ready =
                                                draft.elite >= 2 && draft.skill_level >= 7;
                                            ui.add_enabled_ui(m_ready, |ui| {
                                                for (idx, sk) in
                                                    op_data.skill_data.iter().enumerate()
                                                {
                                                    let cur_m = clamp(
                                                        0,
                                                        base.masteries.get(idx).copied().unwrap_or(0),
                                                        3,
                                                    );
                                                    let key = idx.to_string();
                                                    let target_m = draft
                                                        .masteries
                                                        .get(&key)
                                                        .copied()
                                                        .unwrap_or(cur_m)
                                                        .max(cur_m);
                                                    ui.horizontal_wrapped(|ui| {
                                                        ui.label(format!(
                                                            "S{} · {}:",
                                                            idx + 1,
                                                            sk.skill_name
                                                        ));
                                                        neu_well(p).inner_margin(Margin::same(4)).show(
                                                            ui,
                                                            |ui| {
                                                                ui.horizontal(|ui| {
                                                                    for m in 0..=3 {
                                                                        ui.add_enabled_ui(
                                                                            m >= cur_m,
                                                                            |ui| {
                                                                                if seg_pill(
                                                                                    ui,
                                                                                    p,
                                                                                    target_m == m,
                                                                                    format!("M{m}"),
                                                                                )
                                                                                .clicked()
                                                                                {
                                                                                    if m <= cur_m {
                                                                                        draft.masteries.remove(&key);
                                                                                    } else {
                                                                                        draft.masteries.insert(key.clone(), m);
                                                                                    }
                                                                                }
                                                                            },
                                                                        );
                                                                    }
                                                                });
                                                            },
                                                        );
                                                    });
                                                }
                                            });
                                        }

                                        if !op_data.module_data.is_empty() {
                                            let req_lv = module_level_requirement(op_data.rarity);
                                            let mod_ready =
                                                draft.elite >= 2 && draft.level >= req_lv;
                                            ui.add_enabled_ui(mod_ready, |ui| {
                                                for m in &op_data.module_data {
                                                    let cur_st = clamp(
                                                        0,
                                                        base.modules
                                                            .get(&m.module_id)
                                                            .copied()
                                                            .unwrap_or(0),
                                                        3,
                                                    );
                                                    let target_st = draft
                                                        .modules
                                                        .get(&m.module_id)
                                                        .copied()
                                                        .unwrap_or(cur_st)
                                                        .max(cur_st);
                                                    ui.horizontal_wrapped(|ui| {
                                                        ui.label(format!(
                                                            "{} · {}:",
                                                            m.type_name, m.module_name
                                                        ));
                                                        neu_well(p).inner_margin(Margin::same(4)).show(
                                                            ui,
                                                            |ui| {
                                                                ui.horizontal(|ui| {
                                                                    for st in 0..=3 {
                                                                        ui.add_enabled_ui(
                                                                            st >= cur_st,
                                                                            |ui| {
                                                                                if seg_pill(
                                                                                    ui,
                                                                                    p,
                                                                                    target_st == st,
                                                                                    format!("Stg {st}"),
                                                                                )
                                                                                .clicked()
                                                                                {
                                                                                    if st <= cur_st {
                                                                                        draft.modules.remove(&m.module_id);
                                                                                    } else {
                                                                                        draft.modules.insert(m.module_id.clone(), st);
                                                                                    }
                                                                                }
                                                                            },
                                                                        );
                                                                    }
                                                                });
                                                            },
                                                        );
                                                    });
                                                }
                                            });
                                        }

                                        let has_changes = draft.elite > cur_elite
                                            || (draft.elite == cur_elite && draft.level > cur_level)
                                            || draft.skill_level > cur_skill
                                            || !draft.masteries.is_empty()
                                            || !draft.modules.is_empty();

                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            ui.add_enabled_ui(has_changes, |ui| {
                                                if primary_button(ui, p, "Save Goal").clicked() {
                                                    let id = draft
                                                        .editing_id
                                                        .clone()
                                                        .unwrap_or_else(|| {
                                                            state.next_goal_counter += 1;
                                                            format!(
                                                                "goal-{}-{}",
                                                                draft.op_id,
                                                                state.next_goal_counter
                                                            )
                                                        });
                                                    let order = draft
                                                        .editing_id
                                                        .as_ref()
                                                        .and_then(|eid| {
                                                            app_state
                                                                .goals
                                                                .iter()
                                                                .find(|g| &g.id == eid)
                                                                .map(|g| g.order)
                                                        })
                                                        .unwrap_or_else(|| {
                                                            app_state
                                                                .goals
                                                                .iter()
                                                                .map(|g| g.order)
                                                                .max()
                                                                .unwrap_or(0)
                                                                + 1
                                                        });

                                                    save_draft = Some(PlannerGoal {
                                                        id,
                                                        op_id: draft.op_id.clone(),
                                                        order,
                                                        elite: Some(draft.elite),
                                                        level: Some(draft.level),
                                                        skill_level: if op_data.rarity > 2 {
                                                            Some(draft.skill_level)
                                                        } else {
                                                            None
                                                        },
                                                        masteries: if draft.masteries.is_empty() {
                                                            None
                                                        } else {
                                                            Some(draft.masteries.clone())
                                                        },
                                                        modules: if draft.modules.is_empty() {
                                                            None
                                                        } else {
                                                            Some(draft.modules.clone())
                                                        },
                                                    });
                                                    close_draft = true;
                                                }
                                            });
                                            if secondary_button(ui, p, "Cancel").clicked() {
                                                close_draft = true;
                                            }
                                        });
                                    }
                                });

                                if let Some(goal) = save_draft {
                                    if let Some(pos) =
                                        app_state.goals.iter().position(|g| g.id == goal.id)
                                    {
                                        app_state.goals[pos] = goal;
                                    } else {
                                        app_state.goals.push(goal);
                                    }
                                    action = PlannerAction::Mutated(Some("Goal saved".to_string()));
                                }
                                if close_draft {
                                    state.draft = None;
                                }
                                ui.add_space(8.0);
                            }

                            if app_state.goals.is_empty() {
                                neu_well(p).show(ui, |ui| {
                                    ui.label(
                                        RichText::new(
                                            "No goals yet. Click '+ New Goal' or add one from Roster / Input.",
                                        )
                                        .color(p.text_soft),
                                    );
                                });
                                return;
                            }

                            let mut delete_goal_id: Option<String> = None;
                            let mut edit_goal: Option<PlannerGoal> = None;
                            let mut apply_goal: Option<PlannerGoal> = None;

                            for goal in &app_state.goals {
                                let Some(view) = goal_view(goal, &app_state.roster, data) else {
                                    continue;
                                };
                                let owned = view.op_state.potential > 0;
                                let av_url = avatar_url(
                                    &view.op_data.id,
                                    if owned { view.op_state.elite } else { 0 },
                                    if owned {
                                        view.op_state.skin.as_deref()
                                    } else {
                                        None
                                    },
                                );
                                neu_well(p).show(ui, |ui| {
                                    ui.set_width(goal_inner_w);
                                    ui.set_max_width(goal_inner_w);
                                    ui.horizontal(|ui| {
                                        let (rect, _) = ui.allocate_exact_size(
                                            Vec2::splat(42.0),
                                            egui::Sense::hover(),
                                        );
                                        paint_portrait(
                                            ui,
                                            rect,
                                            images.get(&av_url),
                                            &view.op_data.name,
                                            owned,
                                            rarity_color(view.op_data.rarity, mode),
                                            p,
                                        );

                                        let header_text_w = (goal_inner_w - 224.0).max(80.0);
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(header_text_w, 42.0),
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.add(
                                                        egui::Label::new(semibold_text(
                                                            &view.op_data.name,
                                                            14.0,
                                                            rarity_color(view.op_data.rarity, mode),
                                                        ))
                                                        .truncate(),
                                                    )
                                                    .on_hover_text(&view.op_data.name);
                                                    if view.complete {
                                                        badge_pill(
                                                            ui,
                                                            "DONE",
                                                            p.success_soft,
                                                            p.success,
                                                        );
                                                    }
                                                });
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(format!(
                                                            "{} → {}",
                                                            view.from_label, view.to_label
                                                        ))
                                                        .color(p.text_soft)
                                                        .small(),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if icon_close_button(ui, p, "Remove goal").clicked() {
                                                    delete_goal_id = Some(goal.id.clone());
                                                }
                                                if compact_button(ui, p, "Edit").clicked() {
                                                    edit_goal = Some(goal.clone());
                                                }
                                                if !view.complete
                                                    && compact_button(ui, p, "Apply")
                                                        .on_hover_text(
                                                            "Update roster operator to this goal's target",
                                                        )
                                                        .clicked()
                                                {
                                                    apply_goal = Some(goal.clone());
                                                }
                                            },
                                        );
                                    });

                                    for w in &view.warnings {
                                        ui.label(
                                            RichText::new(format!("⚠ {w}"))
                                                .color(p.warning)
                                                .small(),
                                        );
                                    }

                                    let expanded = state.expanded_goals.contains(&goal.id);
                                    let toggle_lbl = format!(
                                        "{} {} task{}",
                                        if expanded { "Hide" } else { "Show" },
                                        view.tasks.len(),
                                        if view.tasks.len() == 1 { "" } else { "s" }
                                    );
                                    if chevron_button(ui, p, expanded, &toggle_lbl).clicked() {
                                        if expanded {
                                            state.expanded_goals.remove(&goal.id);
                                        } else {
                                            state.expanded_goals.insert(goal.id.clone());
                                        }
                                    }

                                    if expanded {
                                        ui.add_space(4.0);
                                        let task_inner_w = (goal_inner_w - 26.0).max(160.0);
                                        for task in &view.tasks {
                                            let title_col = if task.complete {
                                                p.success
                                            } else {
                                                p.text
                                            };
                                            egui::Frame::new()
                                                .fill(p.surface)
                                                .corner_radius(CornerRadius::same(10))
                                                .inner_margin(Margin::symmetric(12, 10))
                                                .show(ui, |ui| {
                                                    ui.set_width(task_inner_w);
                                                    ui.set_max_width(task_inner_w);
                                                    ui.horizontal(|ui| {
                                                        ui.label(semibold_text(
                                                            &task.title,
                                                            13.0,
                                                            title_col,
                                                        ));
                                                        if task.complete {
                                                            badge_pill(
                                                                ui,
                                                                "DONE",
                                                                p.success_soft,
                                                                p.success,
                                                            );
                                                        }
                                                        if let Some(w) = &task.warning {
                                                            badge_pill(
                                                                ui,
                                                                w,
                                                                p.warning_soft,
                                                                p.warning,
                                                            );
                                                        }
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                badge_pill(
                                                                    ui,
                                                                    format!(
                                                                        "{} → {}",
                                                                        task.from_label,
                                                                        task.to_label
                                                                    ),
                                                                    p.surface_raised,
                                                                    p.text_soft,
                                                                );
                                                            },
                                                        );
                                                    });

                                                    if !task.ingredients.is_empty() {
                                                        ui.add_space(6.0);
                                                        let pill_gap = 6.0_f32;
                                                        let mut rows: Vec<Vec<usize>> = Vec::new();
                                                        let mut cur_row: Vec<usize> = Vec::new();
                                                        let mut cur_w = 0.0_f32;
                                                        for (idx, ing) in
                                                            task.ingredients.iter().enumerate()
                                                        {
                                                            let item = data.item_map.get(&ing.id);
                                                            let name = item
                                                                .map(|i| i.name.as_str())
                                                                .unwrap_or(&ing.id);
                                                            let qty = format!(
                                                                "×{}",
                                                                format_number(ing.quantity)
                                                            );
                                                            let pw = item_qty_pill_width(
                                                                ui, name, &qty,
                                                            );
                                                            let needed = if cur_row.is_empty() {
                                                                pw
                                                            } else {
                                                                cur_w + pill_gap + pw
                                                            };
                                                            if !cur_row.is_empty()
                                                                && needed > task_inner_w
                                                            {
                                                                rows.push(std::mem::take(
                                                                    &mut cur_row,
                                                                ));
                                                                cur_w = pw;
                                                                cur_row.push(idx);
                                                            } else {
                                                                cur_w = needed;
                                                                cur_row.push(idx);
                                                            }
                                                        }
                                                        if !cur_row.is_empty() {
                                                            rows.push(cur_row);
                                                        }

                                                        for r_indices in rows {
                                                            ui.horizontal(|ui| {
                                                                ui.spacing_mut().item_spacing.x =
                                                                    pill_gap;
                                                                for idx in r_indices {
                                                                    let ing =
                                                                        &task.ingredients[idx];
                                                                    let item =
                                                                        data.item_map.get(&ing.id);
                                                                    let name = item
                                                                        .map(|i| i.name.as_str())
                                                                        .unwrap_or(&ing.id);
                                                                    let qty = format!(
                                                                        "×{}",
                                                                        format_number(ing.quantity)
                                                                    );
                                                                    item_qty_pill(
                                                                        ui,
                                                                        item.map(|i| {
                                                                            i.icon_id.as_str()
                                                                        }),
                                                                        item.map(|i| i.tier)
                                                                            .unwrap_or(1),
                                                                        images,
                                                                        p,
                                                                        p.bg_sunken,
                                                                        name,
                                                                        &qty,
                                                                        p.text,
                                                                    );
                                                                }
                                                            });
                                                        }
                                                    }
                                                });
                                        }
                                    }
                                });
                                ui.add_space(8.0);
                            }

                            if let Some(del_id) = delete_goal_id {
                                app_state.goals.retain(|g| g.id != del_id);
                                action = PlannerAction::Mutated(Some("Goal removed".to_string()));
                            } else if let Some(g) = edit_goal {
                                state.open_edit_goal(&g, app_state, data);
                            } else if let Some(g) = apply_goal
                                && let Some(op_data) = data.operator_map.get(&g.op_id)
                            {
                                let mut op = app_state
                                    .roster
                                    .get(&g.op_id)
                                    .cloned()
                                    .unwrap_or_else(|| default_operator_object(op_data, true));
                                if op.potential <= 0 {
                                    op = change_owned(&op, true);
                                }
                                let skins = data.skins.get(&op_data.id).map(Vec::as_slice);
                                if let Some(e) = g.elite {
                                    op = change_promotion(&op, op_data, e, skins);
                                }
                                if let Some(lv) = g.level {
                                    op = change_level(&op, op_data, lv);
                                }
                                if let Some(sl) = g.skill_level {
                                    op = change_skill_level(&op, op_data, sl);
                                }
                                if let Some(mast) = &g.masteries {
                                    for (k, &v) in mast {
                                        if let Ok(idx) = k.parse::<usize>() {
                                            op = change_mastery(&op, op_data, idx, v);
                                        }
                                    }
                                }
                                if let Some(mods) = &g.modules {
                                    for (mid, &v) in mods {
                                        op = change_module(&op, op_data, mid, v);
                                    }
                                }
                                app_state.roster.insert(g.op_id.clone(), op);
                                action = PlannerAction::Mutated(Some(format!(
                                    "Applied goal to {}",
                                    op_data.name
                                )));
                            }
                        });
                });

    action
}

#[allow(clippy::too_many_arguments)]
fn draw_materials_panel(
    ui: &mut egui::Ui,
    state: &mut PlannerViewState,
    app_state: &mut AppState,
    data: &GameData,
    plan: &MaterialPlan,
    images: &mut ImageCache,
    p: Palette,
    panel_w: f32,
    scroll_max_h: f32,
) -> PlannerAction {
    let mut action = PlannerAction::None;
    let right_inner_w = (panel_w - 50.0).max(210.0);

    neu_card(p).show(ui, |ui| {
        ui.set_width(right_inner_w);
        ui.set_max_width(right_inner_w);
        ui.horizontal_wrapped(|ui| {
            if neu_chip(
                ui,
                p,
                state.material_tab == MaterialTab::Farm,
                format!("Farm ({})", plan.farm_rows.len()),
            )
            .clicked()
            {
                state.material_tab = MaterialTab::Farm;
                action = PlannerAction::PrefsChanged;
            }
            if neu_chip(
                ui,
                p,
                state.material_tab == MaterialTab::All,
                format!("All ({})", plan.rows.len()),
            )
            .clicked()
            {
                state.material_tab = MaterialTab::All;
                action = PlannerAction::PrefsChanged;
            }
            if neu_chip(
                ui,
                p,
                state.material_tab == MaterialTab::Depot,
                "Depot Stock",
            )
            .clicked()
            {
                state.material_tab = MaterialTab::Depot;
                action = PlannerAction::PrefsChanged;
            }
        });

        ui.add_space(8.0);

        if state.material_tab == MaterialTab::Depot {
            if show_depot(ui, &mut state.depot_state, app_state, data, images, p) {
                action = PlannerAction::Mutated(None);
            }
            return;
        }

        ui.horizontal_wrapped(|ui| {
            if neu_switch(ui, p, &mut app_state.planner_settings.include_crafting).changed() {
                action = PlannerAction::Mutated(None);
            }
            ui.label("Crafting");
            ui.add_space(4.0);
            if neu_switch(ui, p, &mut app_state.planner_settings.ignore_lmd).changed() {
                action = PlannerAction::Mutated(None);
            }
            ui.label("Ignore LMD");
            ui.add_space(4.0);
            if neu_switch(ui, p, &mut app_state.planner_settings.show_battle_records).changed() {
                action = PlannerAction::Mutated(None);
            }
            ui.label("Battle Records");
        });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if neu_chip(ui, p, state.only_missing, "Only missing").clicked() {
                state.only_missing = !state.only_missing;
                action = PlannerAction::PrefsChanged;
            }

            let all_craft = all_craftable_ids(data);
            let craft_count = app_state.planner_settings.crafting_items.len();
            let tri_label = if !app_state.planner_settings.include_crafting || craft_count == 0 {
                "Crafting: off"
            } else if craft_count >= all_craft.len() {
                "Crafting: all"
            } else {
                "Crafting: auto"
            };
            if compact_button(ui, p, tri_label).clicked() {
                if !app_state.planner_settings.include_crafting || craft_count == 0 {
                    app_state.planner_settings.include_crafting = true;
                    app_state.planner_settings.crafting_items = auto_detect_craftable(plan);
                } else if craft_count < all_craft.len() {
                    app_state.planner_settings.include_crafting = true;
                    app_state.planner_settings.crafting_items = all_craft;
                } else {
                    app_state.planner_settings.crafting_items.clear();
                }
                action = PlannerAction::Mutated(None);
            }
            if craft_count > 0 && compact_button(ui, p, "Reset craft").clicked() {
                app_state.planner_settings.crafting_items.clear();
                action = PlannerAction::Mutated(None);
            }

            if compact_button(ui, p, "Copy list").clicked() {
                let mut lines = vec!["ZOOT — planner materials".to_string(), String::new()];
                if plan.total_lmd > 0 {
                    lines.push(format!("LMD: {}", format_number(plan.total_lmd)));
                }
                if plan.total_exp > 0 {
                    lines.push(format!("EXP: {}", format_number(plan.total_exp)));
                }
                let farm: Vec<_> = plan
                    .farm_rows
                    .iter()
                    .filter(|r| r.id != LMD_ID && r.id != EXP_ID)
                    .collect();
                if !farm.is_empty() {
                    lines.push(String::new());
                    lines.push("Farm:".to_string());
                    for r in farm {
                        let n = r.item.as_ref().map(|i| i.name.as_str()).unwrap_or(&r.id);
                        lines.push(format!("- {n} ×{}", r.missing));
                    }
                }
                ui.ctx().copy_text(lines.join("\n"));
                action = PlannerAction::Toast("Shopping list copied to clipboard".to_string());
            }
            if compact_button(ui, p, "Copy Penguin").clicked() {
                let export = penguin_stats_export(plan, &app_state.depot, data);
                if let Ok(json) = serde_json::to_string_pretty(&export) {
                    ui.ctx().copy_text(json);
                    action = PlannerAction::Toast(
                        "Copied Penguin Statistics JSON to clipboard".to_string(),
                    );
                }
            }
            if compact_button(ui, p, "Save Penguin…").clicked() {
                let export = penguin_stats_export(plan, &app_state.depot, data);
                if let Ok(json) = serde_json::to_string_pretty(&export)
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("JSON", &["json"])
                        .set_file_name("zoot-penguin-stats.json")
                        .save_file()
                {
                    match std::fs::write(&path, json) {
                        Ok(()) => {
                            action = PlannerAction::Toast(format!("Saved {}", path.display()));
                        }
                        Err(err) => {
                            action = PlannerAction::Toast(format!("Save failed: {err}"));
                        }
                    }
                }
            }
        });

        // LMD & EXP + Battle Records summary
        if plan.total_lmd > 0 || plan.total_exp > 0 {
            ui.add_space(4.0);
            neu_well(p).show(ui, |ui| {
                let lmd_miss =
                    (plan.total_lmd - app_state.depot.get(LMD_ID).copied().unwrap_or(0)).max(0);
                ui.horizontal_wrapped(|ui| {
                    let lmd_icon = data.item_map.get(LMD_ID).map(|i| i.icon_id.as_str());
                    paint_item_icon(ui, 20.0, lmd_icon, 4, images, p);
                    ui.label(
                        RichText::new(format!("LMD: {}", format_number(plan.total_lmd))).small(),
                    );
                    if !app_state.planner_settings.ignore_lmd && lmd_miss > 0 {
                        ui.label(
                            RichText::new(format!("(missing {})", format_number(lmd_miss)))
                                .color(p.danger)
                                .small(),
                        );
                    }
                    ui.separator();
                    let exp_icon = data.item_map.get(EXP_ID).map(|i| i.icon_id.as_str());
                    paint_item_icon(ui, 20.0, exp_icon, 4, images, p);
                    ui.label(
                        RichText::new(format!("EXP: {}", format_number(plan.total_exp))).small(),
                    );
                });

                if app_state.planner_settings.show_battle_records && plan.total_exp > 0 {
                    let br = battle_record_plan(plan.total_exp, &app_state.depot);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("Battle records needed:")
                                .small()
                                .color(p.text_soft),
                        );
                        if br.iter().all(|r| r.need == 0) {
                            badge_pill(ui, "Covered by depot", p.success_soft, p.success);
                        } else {
                            for rec in br.into_iter().filter(|r| r.need > 0) {
                                let item = data.item_map.get(rec.id);
                                let name = item.map(|i| i.name.as_str()).unwrap_or(rec.id);
                                let qty = format!("×{}", rec.need);
                                item_qty_pill(
                                    ui,
                                    item.map(|i| i.icon_id.as_str()),
                                    item.map(|i| i.tier).unwrap_or(3),
                                    images,
                                    p,
                                    p.surface_raised,
                                    name,
                                    &qty,
                                    p.danger,
                                );
                            }
                        }
                    });
                }
            });
        }

        ui.add_space(8.0);
        let base_rows = match state.material_tab {
            MaterialTab::Farm => &plan.farm_rows,
            MaterialTab::All => &plan.rows,
            MaterialTab::Depot => &plan.rows,
        };
        let visible_rows: Vec<_> = base_rows
            .iter()
            .filter(|r| r.id != LMD_ID && r.id != EXP_ID)
            .filter(|r| !state.only_missing || r.missing > 0)
            .collect();

        let mat_inner_w = (right_inner_w - 30.0).max(180.0);
        let mat_row_w = (mat_inner_w - 14.0).max(160.0);
        neu_well(p).show(ui, |ui| {
            ui.set_width(mat_inner_w);
            ui.set_max_width(mat_inner_w);
            egui::ScrollArea::vertical()
                .id_salt("planner_materials_scroll")
                .auto_shrink([false, false])
                .max_width(mat_inner_w)
                .max_height(scroll_max_h)
                .show(ui, |ui| {
                    ui.set_width(mat_inner_w);
                    ui.set_max_width(mat_inner_w);
                    if visible_rows.is_empty() {
                        ui.label(RichText::new("Nothing to farm here!").color(p.text_soft));
                        return;
                    }
                    for row in visible_rows {
                        let name = row
                            .item
                            .as_ref()
                            .map(|i| i.name.as_str())
                            .unwrap_or(&row.id);
                        let tier = row.item.as_ref().map(|i| i.tier).unwrap_or(1);
                        let icon_id = row.item.as_ref().map(|i| i.icon_id.as_str());
                        let miss_color = if row.missing > 0 { p.danger } else { p.success };

                        if mat_row_w >= 540.0 {
                            let right_reserve = 195.0
                                + if row.crafts.is_some() { 76.0 } else { 0.0 }
                                + if row.can_craft { 146.0 } else { 0.0 };
                            let left_w = (mat_row_w - right_reserve).max(120.0);

                            ui.horizontal(|ui| {
                                ui.set_width(mat_row_w);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(left_w, 28.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        paint_item_icon(ui, 26.0, icon_id, tier, images, p);
                                        ui.label(
                                            RichText::new(format!("T{tier}"))
                                                .color(tier_color(tier))
                                                .small()
                                                .strong(),
                                        );
                                        ui.add(
                                            egui::Label::new(RichText::new(name).strong())
                                                .truncate(),
                                        )
                                        .on_hover_text(name);
                                    },
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if row.can_craft {
                                            draw_row_craft_controls(
                                                ui,
                                                &row.id,
                                                name,
                                                app_state,
                                                data,
                                                p,
                                                &mut action,
                                            );
                                        }
                                        ui.label(
                                            RichText::new(format!(
                                                "Need {} · Have {} · Miss {}",
                                                format_number(row.required),
                                                format_number(row.have),
                                                format_number(row.missing),
                                            ))
                                            .color(miss_color)
                                            .small(),
                                        );
                                        if let Some(c) = row.crafts {
                                            badge_pill(
                                                ui,
                                                format!("craft ×{c}"),
                                                p.accent_soft,
                                                p.accent_text,
                                            );
                                        }
                                    },
                                );
                            });
                        } else {
                            ui.vertical(|ui| {
                                ui.set_width(mat_row_w);
                                ui.spacing_mut().item_spacing.y = 4.0;
                                let badge_reserve = 96.0;
                                let left_w = (mat_row_w - badge_reserve).max(110.0);

                                ui.horizontal(|ui| {
                                    ui.set_width(mat_row_w);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(left_w, 28.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            paint_item_icon(ui, 26.0, icon_id, tier, images, p);
                                            ui.label(
                                                RichText::new(format!("T{tier}"))
                                                    .color(tier_color(tier))
                                                    .small()
                                                    .strong(),
                                            );
                                            ui.add(
                                                egui::Label::new(RichText::new(name).strong())
                                                    .truncate(),
                                            )
                                            .on_hover_text(name);
                                        },
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if row.missing > 0 {
                                                badge_pill(
                                                    ui,
                                                    format!("Miss {}", format_number(row.missing)),
                                                    p.danger_soft,
                                                    p.danger,
                                                );
                                            } else {
                                                badge_pill(ui, "Ready", p.success_soft, p.success);
                                            }
                                        },
                                    );
                                });

                                ui.horizontal(|ui| {
                                    ui.set_width(mat_row_w);
                                    ui.add_space(32.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Need {} · Have {}",
                                            format_number(row.required),
                                            format_number(row.have),
                                        ))
                                        .color(p.text_soft)
                                        .small(),
                                    );
                                    if let Some(c) = row.crafts {
                                        badge_pill(
                                            ui,
                                            format!("craft ×{c}"),
                                            p.accent_soft,
                                            p.accent_text,
                                        );
                                    }
                                    if row.can_craft {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                draw_row_craft_controls(
                                                    ui,
                                                    &row.id,
                                                    name,
                                                    app_state,
                                                    data,
                                                    p,
                                                    &mut action,
                                                );
                                            },
                                        );
                                    }
                                });
                            });
                        }
                        neu_divider(ui, p);
                    }
                });
        });
    });

    action
}

fn draw_row_craft_controls(
    ui: &mut egui::Ui,
    row_id: &str,
    name: &str,
    app_state: &mut AppState,
    data: &GameData,
    p: Palette,
    action: &mut PlannerAction,
) {
    let can_one = can_craft_one(
        row_id,
        &app_state.depot,
        data,
        app_state.planner_settings.ignore_lmd,
    );
    ui.add_enabled_ui(can_one, |ui| {
        if compact_button(ui, p, "+1 Craft").clicked()
            && craft_one(row_id, &mut app_state.depot, data)
        {
            *action = PlannerAction::Mutated(Some(format!("Crafted 1× {name}")));
        }
    });

    let mut is_crafting = app_state
        .planner_settings
        .crafting_items
        .iter()
        .any(|id| id == row_id);
    if ui.checkbox(&mut is_crafting, "Craft").changed() {
        if is_crafting {
            if !app_state
                .planner_settings
                .crafting_items
                .iter()
                .any(|id| id == row_id)
            {
                app_state
                    .planner_settings
                    .crafting_items
                    .push(row_id.to_string());
            }
        } else {
            app_state
                .planner_settings
                .crafting_items
                .retain(|id| id != row_id);
        }
        *action = PlannerAction::Mutated(None);
    }
}
