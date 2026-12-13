use crate::image_cache::{ImageCache, avatar_url, module_art_url, skill_url};
use crate::theme::{
    Palette, ThemeMode, badge_pill, compact_button, danger_button, neu_card, neu_chip, neu_divider,
    neu_input, neu_switch, neu_well, primary_button, progress_bar, rarity_color, secondary_button,
    seg_pill, semibold_text,
};
use crate::views::roster::paint_portrait;
use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Stroke, Vec2};
use zoot_core::constants::get_max_potential;
use zoot_core::operator::{
    change_favorite, change_level, change_mastery, change_module, change_owned, change_potential,
    change_promotion, change_skill_level, change_skin, completion, default_operator_object,
    max_level, max_promotion, max_skill_level, module_level_requirement,
};
use zoot_core::types::{AppState, GameData, Operator};

#[derive(Default)]
pub struct InputState {
    pub search: String,
    pub owned_only: bool,
    pub selected_op_id: Option<String>,
}

pub enum InputAction {
    None,
    Mutated,
    AddGoalFor(String),
    ImportSave,
    ExportSave,
}

pub fn show_input(
    ui: &mut egui::Ui,
    state: &mut InputState,
    app_state: &mut AppState,
    data: &GameData,
    images: &mut ImageCache,
    p: Palette,
    mode: ThemeMode,
) -> InputAction {
    let mut action = InputAction::None;
    let q = state.search.trim().to_lowercase();

    let mut filtered: Vec<_> = data
        .operators
        .iter()
        .filter(|op| {
            if state.owned_only {
                let owned = app_state
                    .roster
                    .get(&op.id)
                    .is_some_and(|s| s.potential > 0);
                if !owned {
                    return false;
                }
            }
            if !q.is_empty() {
                return op.name.to_lowercase().contains(&q)
                    || op.cn_name.to_lowercase().contains(&q)
                    || op.class.to_lowercase().contains(&q);
            }
            true
        })
        .collect();

    filtered.sort_by(|a, b| {
        let a_owned = app_state.roster.get(&a.id).is_some_and(|s| s.potential > 0);
        let b_owned = app_state.roster.get(&b.id).is_some_and(|s| s.potential > 0);
        b_owned
            .cmp(&a_owned)
            .then_with(|| b.rarity.cmp(&a.rarity))
            .then_with(|| a.name.cmp(&b.name))
    });

    if state.selected_op_id.is_none()
        && let Some(first) = filtered.first()
    {
        state.selected_op_id = Some(first.id.clone());
    }

    // Quick Save Transfer row matching InputPage top actions
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if primary_button(ui, p, "Import JSON…").clicked() {
                action = InputAction::ImportSave;
            }
            if secondary_button(ui, p, "Export JSON…").clicked() {
                action = InputAction::ExportSave;
            }
        });
    });
    ui.add_space(6.0);

    let avail_w = ui.available_width();
    let left_w = (avail_w * 0.34).clamp(240.0, 350.0);
    let right_w = (avail_w - left_w - 18.0).max(320.0);
    let avail_h = ui.available_height().max(320.0);

    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                neu_card(p).show(ui, |ui| {
                    let inner_lw = (left_w - 48.0).max(180.0);
                    ui.set_width(inner_lw);
                    ui.set_max_width(inner_lw);
                    ui.horizontal(|ui| {
                        neu_input(
                            ui,
                            p,
                            &mut state.search,
                            "Filter operators…",
                            (inner_lw - 86.0).max(100.0),
                            false,
                            true,
                        );
                        if neu_chip(ui, p, state.owned_only, "Owned").clicked() {
                            state.owned_only = !state.owned_only;
                        }
                    });
                    ui.add_space(6.0);
                    let well_inner_w = (inner_lw - 30.0).max(160.0);
                    let row_w = (well_inner_w - 14.0).max(140.0);
                    neu_well(p).show(ui, |ui| {
                        ui.set_width(well_inner_w);
                        ui.set_max_width(well_inner_w);
                        egui::ScrollArea::vertical()
                            .id_salt("input_op_picker")
                            .auto_shrink([false, false])
                            .max_width(well_inner_w)
                            .max_height(avail_h - 108.0)
                            .show_rows(ui, 44.0, filtered.len(), |ui, range| {
                                ui.set_width(well_inner_w);
                                for idx in range {
                                    let op = filtered[idx];
                                    let sel =
                                        state.selected_op_id.as_deref() == Some(op.id.as_str());
                                    let saved = app_state.roster.get(&op.id);
                                    let owned = saved.is_some_and(|s| s.potential > 0);
                                    let elite = saved.map(|s| s.elite).unwrap_or(0);
                                    let skin = saved.and_then(|s| s.skin.as_deref());
                                    let url = avatar_url(
                                        &op.id,
                                        if owned { elite } else { 0 },
                                        if owned { skin } else { None },
                                    );

                                    let (row_rect, row_resp) = ui.allocate_exact_size(
                                        Vec2::new(row_w, 40.0),
                                        egui::Sense::click(),
                                    );
                                    let row_fill = if sel {
                                        p.accent_soft
                                    } else if row_resp.hovered() {
                                        p.surface_hover
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    ui.painter().rect_filled(
                                        row_rect,
                                        CornerRadius::same(9),
                                        row_fill,
                                    );

                                    let portrait_rect = Rect::from_min_size(
                                        Pos2::new(row_rect.left() + 6.0, row_rect.center().y - 15.0),
                                        Vec2::splat(30.0),
                                    );
                                    paint_portrait(
                                        ui,
                                        portrait_rect,
                                        images.get(&url),
                                        &op.name,
                                        owned,
                                        rarity_color(op.rarity, mode),
                                        p,
                                    );

                                    let check_w = if owned { 22.0 } else { 4.0 };
                                    let label_max_w = (row_w - 44.0 - check_w).max(60.0);
                                    let text_col = if sel { p.accent_text } else { p.text };
                                    let label = format!("{} ({}★)", op.name, op.rarity);
                                    let galley = ui.painter().layout(
                                        label,
                                        egui::FontId::proportional(13.5),
                                        text_col,
                                        label_max_w,
                                    );
                                    ui.painter().galley(
                                        Pos2::new(
                                            row_rect.left() + 44.0,
                                            row_rect.center().y - galley.size().y * 0.5,
                                        ),
                                        galley,
                                        text_col,
                                    );
                                    if owned {
                                        ui.painter().text(
                                            Pos2::new(row_rect.right() - 10.0, row_rect.center().y),
                                            egui::Align2::RIGHT_CENTER,
                                            "✓",
                                            egui::FontId::proportional(13.0),
                                            p.success,
                                        );
                                    }

                                    let resp =
                                        row_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if resp.clicked() {
                                        state.selected_op_id = Some(op.id.clone());
                                    }
                                    ui.add_space(4.0);
                                }
                            });
                    });
                });
            },
        );

        ui.add_space(14.0);

        ui.allocate_ui_with_layout(
            Vec2::new(right_w, avail_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                let right_inner_w = (right_w - 50.0).max(260.0);
                neu_card(p).show(ui, |ui| {
                    ui.set_width(right_inner_w);
                    ui.set_max_width(right_inner_w);
                    egui::ScrollArea::vertical()
                        .id_salt("input_editor_scroll")
                        .auto_shrink([false, false])
                        .max_width(right_inner_w)
                        .max_height(avail_h - 48.0)
                        .show(ui, |ui| {
                            ui.set_width(right_inner_w);
                            ui.set_max_width(right_inner_w);
                            let Some(sel_id) = state.selected_op_id.clone() else {
                                ui.label("Pick an operator from the left list.");
                                return;
                            };
                            let Some(op_data) = data.operator_map.get(&sel_id) else {
                                ui.label("Operator not found.");
                                return;
                            };

                            let current: Operator = app_state
                                .roster
                                .get(&sel_id)
                                .cloned()
                                .unwrap_or_else(|| default_operator_object(op_data, false));
                            let mut next = current.clone();
                            let mut changed = false;
                            let mut remove_entry = false;
                            let owned = next.potential > 0;
                            let url = avatar_url(
                                &op_data.id,
                                if owned { next.elite } else { 0 },
                                if owned { next.skin.as_deref() } else { None },
                            );

                            ui.horizontal(|ui| {
                                let (rect, _) = ui.allocate_exact_size(
                                    Vec2::splat(68.0),
                                    egui::Sense::hover(),
                                );
                                paint_portrait(
                                    ui,
                                    rect,
                                    images.get(&url),
                                    &op_data.name,
                                    owned,
                                    rarity_color(op_data.rarity, mode),
                                    p,
                                );

                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.heading(&op_data.name);
                                        badge_pill(
                                            ui,
                                            format!("{}★ {}", op_data.rarity, op_data.class),
                                            p.bg_sunken,
                                            rarity_color(op_data.rarity, mode),
                                        );
                                    });
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {}",
                                            op_data.cn_name, op_data.branch.name
                                        ))
                                        .color(p.text_soft)
                                        .small(),
                                    );
                                    if owned {
                                        let comp = completion(op_data, &next);
                                        progress_bar(
                                            ui,
                                            p,
                                            comp as f32,
                                            format!("{:.0}%", comp * 100.0),
                                            None,
                                        );
                                    }
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if primary_button(ui, p, "+ Plan Goal").clicked() {
                                            action = InputAction::AddGoalFor(sel_id.clone());
                                        }
                                    },
                                );
                            });

                            ui.add_space(8.0);

                            let mut owned_flag = next.potential > 0;
                            ui.horizontal(|ui| {
                                if neu_switch(ui, p, &mut owned_flag).changed() {
                                    next = change_owned(&next, owned_flag);
                                    changed = true;
                                }
                                ui.label(semibold_text("Owned", 13.5, p.text));
                                if owned_flag
                                    && neu_chip(ui, p, next.favorite, "★ Favorite").clicked()
                                {
                                    next = change_favorite(&next, !next.favorite);
                                    changed = true;
                                }
                            });

                            if !owned_flag {
                                ui.add_space(10.0);
                                neu_well(p).show(ui, |ui| {
                                    ui.label(
                                        RichText::new(
                                            "Flip the Owned switch to track promotion, level, skills, masteries, modules, and skins.",
                                        )
                                        .color(p.text_soft),
                                    );
                                });
                                if changed {
                                    app_state.roster.remove(&sel_id);
                                    action = InputAction::Mutated;
                                }
                                return;
                            }

                            neu_divider(ui, p);

                            // Promotion
                            let max_promo = max_promotion(op_data.rarity);
                            let skins = data.skins.get(&op_data.id).map(Vec::as_slice);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(semibold_text("Promotion", 13.5, p.text));
                                neu_well(p).inner_margin(Margin::same(4)).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        for e in 0..=max_promo {
                                            if seg_pill(ui, p, next.elite == e, format!("E{e}"))
                                                .clicked()
                                            {
                                                next = change_promotion(&next, op_data, e, skins);
                                                changed = true;
                                            }
                                        }
                                    });
                                });
                                ui.label(
                                    RichText::new(format!(
                                        "Max L{}",
                                        max_level(op_data.rarity, next.elite)
                                    ))
                                    .color(p.text_faint)
                                    .small(),
                                );
                            });

                            // Level slider + stepper
                            let max_lv = max_level(op_data.rarity, next.elite);
                            ui.horizontal(|ui| {
                                ui.label(semibold_text("Level", 13.5, p.text));
                                let mut lv = next.level;
                                if ui.add(egui::Slider::new(&mut lv, 1..=max_lv)).changed() {
                                    next = change_level(&next, op_data, lv);
                                    changed = true;
                                }
                                if compact_button(ui, p, "-").clicked() && next.level > 1 {
                                    next = change_level(&next, op_data, next.level - 1);
                                    changed = true;
                                }
                                if compact_button(ui, p, "+").clicked() && next.level < max_lv {
                                    next = change_level(&next, op_data, next.level + 1);
                                    changed = true;
                                }
                                if compact_button(ui, p, "Max").clicked() {
                                    next = change_level(&next, op_data, max_lv);
                                    changed = true;
                                }
                            });

                            // Skill level 7-button segmented control (`InputPage.tsx` parity)
                            if op_data.rarity > 2 {
                                let max_sl = max_skill_level(next.elite);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(semibold_text("Skill level", 13.5, p.text));
                                    neu_well(p).inner_margin(Margin::same(4)).show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            for sl in 1..=7 {
                                                ui.add_enabled_ui(sl <= max_sl, |ui| {
                                                    if seg_pill(
                                                        ui,
                                                        p,
                                                        next.skill_level == sl,
                                                        sl.to_string(),
                                                    )
                                                    .clicked()
                                                    {
                                                        next = change_skill_level(
                                                            &next, op_data, sl,
                                                        );
                                                        changed = true;
                                                    }
                                                });
                                            }
                                        });
                                    });
                                    ui.label(
                                        RichText::new(format!("SL{}", next.skill_level))
                                            .color(p.text_faint)
                                            .small(),
                                    );
                                });
                            }

                            // Masteries with skill icons
                            if !op_data.skill_data.is_empty() && op_data.rarity > 3 {
                                ui.add_space(6.0);
                                let can_mastery = next.elite == 2 && next.skill_level == 7;
                                ui.horizontal(|ui| {
                                    ui.label(semibold_text("Masteries", 13.5, p.text));
                                    if !can_mastery {
                                        ui.label(
                                            RichText::new("(Unlocks at Elite 2 with Skill Level 7)")
                                                .color(p.text_faint)
                                                .small(),
                                        );
                                    }
                                });
                                ui.add_enabled_ui(can_mastery, |ui| {
                                    for (idx, skill) in op_data.skill_data.iter().enumerate() {
                                        let cur_m = next.masteries.get(idx).copied().unwrap_or(0);
                                        let s_icon =
                                            skill.icon_id.as_deref().unwrap_or(&skill.skill_id);
                                        let s_url = skill_url(s_icon);
                                        let s_tex = images.get(&s_url).map(|t| t.id());
                                        ui.horizontal(|ui| {
                                            let (ir, _) = ui.allocate_exact_size(
                                                Vec2::splat(24.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                ir,
                                                CornerRadius::same(5),
                                                p.bg_sunken,
                                            );
                                            if let Some(tid) = s_tex {
                                                ui.painter().image(
                                                    tid,
                                                    ir,
                                                    Rect::from_min_max(
                                                        Pos2::ZERO,
                                                        Pos2::new(1.0, 1.0),
                                                    ),
                                                    Color32::WHITE,
                                                );
                                            }
                                            ui.label(format!("S{} · {}", idx + 1, skill.skill_name));
                                            neu_well(p).inner_margin(Margin::same(4)).show(
                                                ui,
                                                |ui| {
                                                    ui.horizontal(|ui| {
                                                        for m in 0..=3 {
                                                            if seg_pill(
                                                                ui,
                                                                p,
                                                                cur_m == m,
                                                                format!("M{m}"),
                                                            )
                                                            .clicked()
                                                            {
                                                                next = change_mastery(
                                                                    &next, op_data, idx, m,
                                                                );
                                                                changed = true;
                                                            }
                                                        }
                                                    });
                                                },
                                            );
                                        });
                                    }
                                });
                            }

                            // Modules with module art
                            if !op_data.module_data.is_empty() {
                                ui.add_space(6.0);
                                let req_lv = module_level_requirement(op_data.rarity);
                                let can_module = next.elite == 2 && next.level >= req_lv;
                                ui.horizontal(|ui| {
                                    ui.label(semibold_text("Modules", 13.5, p.text));
                                    if !can_module {
                                        ui.label(
                                            RichText::new(format!("(Requires E2 Lv {req_lv})"))
                                                .color(p.text_faint)
                                                .small(),
                                        );
                                    }
                                });
                                ui.add_enabled_ui(can_module, |ui| {
                                    for mod_data in &op_data.module_data {
                                        let cur_st = next
                                            .modules
                                            .get(&mod_data.module_id)
                                            .copied()
                                            .unwrap_or(0);
                                        let m_url = module_art_url(&mod_data.module_id);
                                        let m_tex = images.get(&m_url).map(|t| t.id());
                                        ui.horizontal(|ui| {
                                            let (ir, _) = ui.allocate_exact_size(
                                                Vec2::splat(24.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                ir,
                                                CornerRadius::same(5),
                                                p.bg_sunken,
                                            );
                                            if let Some(tid) = m_tex {
                                                ui.painter().image(
                                                    tid,
                                                    ir,
                                                    Rect::from_min_max(
                                                        Pos2::ZERO,
                                                        Pos2::new(1.0, 1.0),
                                                    ),
                                                    Color32::WHITE,
                                                );
                                            }
                                            ui.label(format!(
                                                "{} · {}{}",
                                                mod_data.type_name,
                                                mod_data.module_name,
                                                if mod_data.is_cn_only { " (CN)" } else { "" }
                                            ));
                                            neu_well(p).inner_margin(Margin::same(4)).show(
                                                ui,
                                                |ui| {
                                                    ui.horizontal(|ui| {
                                                        for st in 0..=3 {
                                                            if seg_pill(
                                                                ui,
                                                                p,
                                                                cur_st == st,
                                                                format!("Stg {st}"),
                                                            )
                                                            .clicked()
                                                            {
                                                                next = change_module(
                                                                    &next,
                                                                    op_data,
                                                                    &mod_data.module_id,
                                                                    st,
                                                                );
                                                                changed = true;
                                                            }
                                                        }
                                                    });
                                                },
                                            );
                                        });
                                    }
                                });
                            }

                            // Potential + effect description
                            let max_pot = get_max_potential(&op_data.id);
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(semibold_text("Potential", 13.5, p.text));
                                if compact_button(ui, p, "-").clicked() && next.potential > 1 {
                                    next = change_potential(&next, next.potential - 1);
                                    changed = true;
                                }
                                neu_well(p).inner_margin(Margin::same(4)).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        for pot in 1..=max_pot {
                                            if seg_pill(ui, p, next.potential == pot, format!("P{pot}"))
                                                .clicked()
                                            {
                                                next = change_potential(&next, pot);
                                                changed = true;
                                            }
                                        }
                                    });
                                });
                                if compact_button(ui, p, "+").clicked() && next.potential < max_pot {
                                    next = change_potential(&next, next.potential + 1);
                                    changed = true;
                                }
                                if let Some(desc) = usize::try_from(next.potential - 1)
                                    .ok()
                                    .and_then(|i| op_data.potentials.get(i))
                                {
                                    ui.label(RichText::new(desc).color(p.text_faint).small());
                                }
                            });

                            // Skins with avatar preview chips
                            if let Some(skin_list) = skins {
                                let alt_skins: Vec<_> = skin_list
                                    .iter()
                                    .filter(|s| !(s.skin_name.is_none() && s.avatar_id == op_data.id))
                                    .collect();
                                if !alt_skins.is_empty() {
                                    ui.add_space(6.0);
                                    ui.label(semibold_text("Skin", 13.5, p.text));
                                    ui.horizontal_wrapped(|ui| {
                                        if neu_chip(ui, p, next.skin.is_none(), "Default art")
                                            .clicked()
                                        {
                                            next = change_skin(&next, None);
                                            changed = true;
                                        }
                                        for sk in alt_skins {
                                            let locked = (sk.sort_id == -1 && next.elite < 2)
                                                || (sk.sort_id == -2 && next.elite < 1);
                                            let sk_name = sk.skin_name.as_deref().unwrap_or("Alt art");
                                            let sel = next.skin.as_deref() == Some(&sk.avatar_id);
                                            let sk_url = avatar_url(&op_data.id, 0, Some(&sk.avatar_id));
                                            let tid = images.get(&sk_url).map(|t| t.id());
                                            ui.add_enabled_ui(!locked, |ui| {
                                                let fill = if sel { p.accent_soft } else { p.surface_raised };
                                                let stroke = if sel { p.accent_line } else { p.line };
                                                let resp = egui::Frame::new()
                                                    .fill(fill)
                                                    .stroke(Stroke::new(1.0_f32, stroke))
                                                    .corner_radius(CornerRadius::same(8))
                                                    .inner_margin(Margin::symmetric(8, 4))
                                                    .show(ui, |ui| {
                                                        ui.horizontal(|ui| {
                                                            if let Some(id) = tid {
                                                                let (ir, _) = ui.allocate_exact_size(
                                                                    Vec2::splat(20.0),
                                                                    egui::Sense::hover(),
                                                                );
                                                                ui.painter().image(
                                                                    id,
                                                                    ir,
                                                                    Rect::from_min_max(
                                                                        Pos2::ZERO,
                                                                        Pos2::new(1.0, 1.0),
                                                                    ),
                                                                    Color32::WHITE,
                                                                );
                                                            }
                                                            ui.label(semibold_text(
                                                                sk_name,
                                                                12.5,
                                                                if sel { p.accent_text } else { p.text_soft },
                                                            ));
                                                        });
                                                    })
                                                    .response
                                                    .interact(egui::Sense::click());
                                                if resp.clicked() {
                                                    next = change_skin(&next, Some(sk.avatar_id.clone()));
                                                    changed = true;
                                                }
                                            });
                                        }
                                    });
                                }
                            }

                            neu_divider(ui, p);
                            ui.horizontal_wrapped(|ui| {
                                if secondary_button(ui, p, "Mark maxed").clicked() {
                                    let elite = max_promotion(op_data.rarity);
                                    next.potential = get_max_potential(&op_data.id);
                                    next.elite = elite;
                                    next.level = max_level(op_data.rarity, elite);
                                    next.skill_level = if op_data.rarity > 2 { 7 } else { 0 };
                                    next.masteries = vec![
                                        if elite == 2 { 3 } else { 0 };
                                        op_data.skill_data.len()
                                    ];
                                    next.modules = op_data
                                        .module_data
                                        .iter()
                                        .map(|m| (m.module_id.clone(), if elite == 2 { 3 } else { 0 }))
                                        .collect();
                                    changed = true;
                                }
                                if secondary_button(ui, p, "Mark unowned").clicked() {
                                    next = change_owned(&next, false);
                                    changed = true;
                                }
                                if danger_button(ui, p, "Reset entry").clicked() {
                                    remove_entry = true;
                                }
                            });

                            if remove_entry {
                                app_state.roster.remove(&sel_id);
                                action = InputAction::Mutated;
                            } else if changed {
                                app_state.roster.insert(sel_id, next);
                                action = InputAction::Mutated;
                            }
                        });
                });
            },
        );
    });

    action
}
