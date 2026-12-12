use crate::image_cache::{ImageCache, avatar_url, class_url};
use crate::theme::{
    Palette, ThemeMode, compact_button, neu_card, neu_divider, primary_button, progress_bar,
    rarity_color, semibold_text, stat_tile, stat_tile_width,
};
use crate::views::roster::paint_portrait;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Vec2};
use std::collections::HashMap;
use zoot_core::constants::CLASS_LIST;
use zoot_core::operator::default_operator_object;
use zoot_core::types::{AppState, GameData, OperatorData};

#[derive(Default)]
pub struct CollectionState {
    pub show_all_six: bool,
}

pub enum CollectionAction {
    None,
    OpenInput,
    InspectOperator(String),
}

pub fn show_collection(
    ui: &mut egui::Ui,
    state: &mut CollectionState,
    app_state: &AppState,
    data: &GameData,
    images: &mut ImageCache,
    p: Palette,
    mode: ThemeMode,
) -> CollectionAction {
    let mut action = CollectionAction::None;

    let mut owned_ops: Vec<(&OperatorData, _)> = Vec::new();
    let mut by_class: HashMap<&str, usize> = HashMap::new();
    let mut by_rarity: HashMap<u8, usize> = HashMap::new();
    let mut e2 = 0usize;
    let mut e1 = 0usize;
    let mut e0 = 0usize;
    let mut sl7 = 0usize;
    let mut m3_skills = 0usize;
    let mut mod_stages = 0i32;
    let mut favorites = 0usize;
    let mut e2_level_sum = 0i64;
    let mut missing_six: Vec<&OperatorData> = Vec::new();

    for op_data in &data.operators {
        let saved = app_state
            .roster
            .get(&op_data.id)
            .cloned()
            .unwrap_or_else(|| default_operator_object(op_data, false));
        if saved.potential > 0 {
            *by_class.entry(op_data.class.as_str()).or_insert(0) += 1;
            *by_rarity.entry(op_data.rarity).or_insert(0) += 1;
            match saved.elite {
                2 => {
                    e2 += 1;
                    e2_level_sum += i64::from(saved.level);
                }
                1 => e1 += 1,
                _ => e0 += 1,
            }
            if saved.skill_level == 7 {
                sl7 += 1;
            }
            if saved.favorite {
                favorites += 1;
            }
            m3_skills += saved.masteries.iter().filter(|&&m| m == 3).count();
            mod_stages += saved.modules.values().filter(|&&v| v > 0).sum::<i32>();
            owned_ops.push((op_data, saved));
        } else if op_data.rarity == 6 {
            missing_six.push(op_data);
        }
    }

    if owned_ops.is_empty() {
        neu_card(p).show(ui, |ui| {
            ui.set_width((ui.available_width() - 48.0).max(240.0));
            ui.heading("Your collection is empty");
            ui.label(
                RichText::new(
                    "Mark operators as owned in Input or sync from Import and your collection summary will appear here.",
                )
                .color(p.text_soft),
            );
            ui.add_space(8.0);
            if primary_button(ui, p, "Open Input").clicked() {
                action = CollectionAction::OpenInput;
            }
        });
        return action;
    }

    let total = data.operators.len().max(1);
    let owned_len = owned_ops.len();
    let coverage = owned_len as f32 / total as f32;
    let avg_e2_lv = if e2 > 0 {
        (e2_level_sum as f64 / e2 as f64).round() as i64
    } else {
        0
    };

    let full_w = ui.available_width();
    egui::ScrollArea::vertical()
        .id_salt("collection_scroll")
        .auto_shrink([false, false])
        .max_width(full_w)
        .show(ui, |ui| {
            ui.set_width(full_w);
            let cols = if full_w >= 600.0 { 4 } else { 2 };
            let tile_w = stat_tile_width(full_w, cols, 12.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(12.0);
                stat_tile(
                    ui,
                    p,
                    "Coverage",
                    &format!("{:.0}%", coverage * 100.0),
                    Some(&format!("{owned_len} / {total}")),
                    tile_w,
                );
                stat_tile(
                    ui,
                    p,
                    "Elite 2",
                    &e2.to_string(),
                    Some(&format!("avg Lv {avg_e2_lv} · {favorites} fav")),
                    tile_w,
                );
                stat_tile(ui, p, "M3 Skills", &m3_skills.to_string(), None, tile_w);
                stat_tile(ui, p, "Module Stages", &mod_stages.to_string(), None, tile_w);
            });

            ui.add_space(16.0);
            let gap = 18.0;
            let col_w = ((full_w - gap) / 2.0).max(280.0);
            let inner_cw = (col_w - 48.0).max(200.0);

            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, 290.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        neu_card(p).show(ui, |ui| {
                            ui.set_width(inner_cw);
                            ui.label(semibold_text("Coverage & Progression", 15.5, p.text));
                            ui.add_space(6.0);
                            progress_bar(
                                ui,
                                p,
                                coverage,
                                format!("Owned: {owned_len} / {total}"),
                                None,
                            );
                            progress_bar(
                                ui,
                                p,
                                e2 as f32 / owned_len as f32,
                                format!("Elite 2: {e2}"),
                                None,
                            );
                            progress_bar(
                                ui,
                                p,
                                sl7 as f32 / owned_len as f32,
                                format!("Skill Lv 7: {sl7}"),
                                None,
                            );
                            ui.label(
                                RichText::new(format!(
                                    "E1: {e1}   ·   E0: {e0}   ·   Avg E2 Lv: {avg_e2_lv}   ·   Favorites: {favorites}"
                                ))
                                .color(p.text_soft)
                                .small(),
                            );

                            neu_divider(ui, p);
                            ui.label(semibold_text("Owned by Rarity", 14.5, p.text));
                            for r in (1..=6u8).rev() {
                                let cnt = by_rarity.get(&r).copied().unwrap_or(0);
                                ui.horizontal(|ui| {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(34.0, 22.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.label(semibold_text(
                                                format!("{r}★"),
                                                13.0,
                                                rarity_color(r, mode),
                                            ));
                                        },
                                    );
                                    progress_bar(
                                        ui,
                                        p,
                                        cnt as f32 / owned_len as f32,
                                        cnt.to_string(),
                                        Some(rarity_color(r, mode)),
                                    );
                                });
                            }
                        });
                    },
                );

                ui.add_space(gap);

                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, 290.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        neu_card(p).show(ui, |ui| {
                            ui.set_width(inner_cw);
                            ui.label(semibold_text("Owned by Class", 15.5, p.text));
                            ui.add_space(6.0);
                            for cls in CLASS_LIST {
                                let cnt = by_class.get(cls).copied().unwrap_or(0);
                                let cls_u = class_url(cls);
                                let tid = images.get(&cls_u).map(|t| t.id());
                                ui.horizontal(|ui| {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(104.0, 20.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            if let Some(id) = tid {
                                                let (ir, _) = ui.allocate_exact_size(
                                                    Vec2::splat(16.0),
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
                                            ui.label(cls);
                                        },
                                    );
                                    progress_bar(
                                        ui,
                                        p,
                                        cnt as f32 / owned_len as f32,
                                        cnt.to_string(),
                                        None,
                                    );
                                });
                            }
                        });
                    },
                );
            });

            if !missing_six.is_empty() {
                ui.add_space(16.0);
                neu_card(p).show(ui, |ui| {
                    ui.set_width((full_w - 48.0).max(240.0));
                    ui.horizontal(|ui| {
                        ui.label(semibold_text(
                            format!("Missing 6★ Operators ({})", missing_six.len()),
                            15.5,
                            p.text,
                        ));
                        if missing_six.len() > 24 {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let lbl = if state.show_all_six {
                                        "Show fewer"
                                    } else {
                                        "Show all"
                                    };
                                    if compact_button(ui, p, lbl).clicked() {
                                        state.show_all_six = !state.show_all_six;
                                    }
                                },
                            );
                        }
                    });
                    ui.add_space(6.0);
                    let limit = if state.show_all_six {
                        missing_six.len()
                    } else {
                        24
                    };
                    ui.horizontal_wrapped(|ui| {
                        for op_data in missing_six.iter().take(limit) {
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::splat(58.0), egui::Sense::click());
                            let url = avatar_url(&op_data.id, 0, None);
                            paint_portrait(
                                ui,
                                rect,
                                images.get(&url),
                                &op_data.name,
                                false,
                                rarity_color(6, mode),
                                p,
                            );
                            if resp.on_hover_text(&op_data.name).clicked() {
                                action = CollectionAction::InspectOperator(op_data.id.clone());
                            }
                        }
                    });
                });
            }
        });

    action
}
