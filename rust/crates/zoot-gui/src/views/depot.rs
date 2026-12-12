use crate::image_cache::{ImageCache, item_url};
use crate::theme::{
    Palette, badge_pill, compact_button, danger_button, format_number, neu_card, neu_chip,
    neu_input, neu_well, semibold_text, tier_color,
};
use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Vec2};
use zoot_core::constants::LMD_ID;
use zoot_core::types::{AppState, GameData};

#[derive(Default)]
pub struct DepotState {
    pub search: String,
    pub tier_filter: Option<i32>,
    pub owned_only: bool,
    pub clear_armed: bool,
}

pub fn paint_item_icon(
    ui: &mut egui::Ui,
    size: f32,
    icon_id: Option<&str>,
    tier: i32,
    images: &mut ImageCache,
    p: Palette,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), p.bg_sunken);
    if let Some(id) = icon_id {
        let url = item_url(id);
        if let Some(tex) = images.get(&url) {
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            return;
        }
    }
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        format!("T{tier}"),
        egui::FontId::proportional(size * 0.36),
        tier_color(tier),
    );
}

/// Returns exact pixel width of `item_qty_pill` so wrapping rows never exceed container width.
pub fn item_qty_pill_width(ui: &egui::Ui, name: &str, qty_text: &str) -> f32 {
    let name_w = ui
        .painter()
        .layout_no_wrap(
            name.to_string(),
            egui::FontId::proportional(12.0),
            egui::Color32::WHITE,
        )
        .size()
        .x;
    let qty_w = ui
        .painter()
        .layout_no_wrap(
            qty_text.to_string(),
            crate::theme::semibold_font(12.0),
            egui::Color32::WHITE,
        )
        .size()
        .x;
    // 18 (h-margin 9*2) + 18 (icon) + 6 + 6 (two item_spacings) + name_w + qty_w + 4 (slack)
    (52.0 + name_w + qty_w).ceil()
}

/// Atomic item pill keeping `[icon] name ×qty` together so wrapped rows never split icon from label.
#[allow(clippy::too_many_arguments)]
pub fn item_qty_pill(
    ui: &mut egui::Ui,
    icon_id: Option<&str>,
    tier: i32,
    images: &mut ImageCache,
    p: Palette,
    bg: Color32,
    name: &str,
    qty_text: &str,
    qty_color: Color32,
) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(9, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                paint_item_icon(ui, 18.0, icon_id, tier, images, p);
                ui.label(RichText::new(name).color(p.text_soft).small());
                ui.label(semibold_text(qty_text, 12.0, qty_color));
            });
        });
}

pub fn show_depot(
    ui: &mut egui::Ui,
    state: &mut DepotState,
    app_state: &mut AppState,
    data: &GameData,
    images: &mut ImageCache,
    p: Palette,
) -> bool {
    let mut mutated = false;

    let full_w = ui.available_width();
    let tracked = app_state.depot.len();
    neu_card(p).show(ui, |ui| {
        ui.set_width((full_w - 48.0).max(200.0));
        ui.horizontal_wrapped(|ui| {
            let lmd = app_state.depot.get(LMD_ID).copied().unwrap_or(0);
            let lmd_icon = data.item_map.get(LMD_ID).map(|i| i.icon_id.as_str());
            paint_item_icon(ui, 26.0, lmd_icon, 4, images, p);
            ui.label(semibold_text(
                format!("LMD: {}", format_number(lmd)),
                14.0,
                p.accent_text,
            ));
            if compact_button(ui, p, "+100k").clicked() {
                app_state.depot.insert(LMD_ID.to_string(), lmd + 100_000);
                mutated = true;
            }
            if compact_button(ui, p, "-100k").clicked() {
                let next = (lmd - 100_000).max(0);
                if next == 0 {
                    app_state.depot.remove(LMD_ID);
                } else {
                    app_state.depot.insert(LMD_ID.to_string(), next);
                }
                mutated = true;
            }
            badge_pill(
                ui,
                format!(
                    "{tracked} item{} tracked",
                    if tracked == 1 { "" } else { "s" }
                ),
                p.bg_sunken,
                p.text_soft,
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(tracked > 0, |ui| {
                    let lbl = if state.clear_armed {
                        "Confirm clear"
                    } else {
                        "Clear all"
                    };
                    if danger_button(ui, p, lbl).clicked() {
                        if state.clear_armed {
                            app_state.depot.clear();
                            state.clear_armed = false;
                            mutated = true;
                        } else {
                            state.clear_armed = true;
                        }
                    }
                });
            });
        });

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            neu_input(
                ui,
                p,
                &mut state.search,
                "Find a material…",
                230.0,
                false,
                true,
            );
            if neu_chip(ui, p, state.tier_filter.is_none(), "All").clicked() {
                state.tier_filter = None;
            }
            for t in (1..=5).rev() {
                if neu_chip(ui, p, state.tier_filter == Some(t), format!("T{t}")).clicked() {
                    state.tier_filter = Some(t);
                }
            }
            if neu_chip(ui, p, state.owned_only, "In stock").clicked() {
                state.owned_only = !state.owned_only;
            }
        });
    });

    ui.add_space(12.0);
    let q = state.search.trim().to_lowercase();
    let items: Vec<_> = data
        .items
        .iter()
        .filter(|item| {
            if let Some(t) = state.tier_filter
                && item.tier != t
            {
                return false;
            }
            if state.owned_only && app_state.depot.get(&item.id).copied().unwrap_or(0) <= 0 {
                return false;
            }
            if !q.is_empty() {
                return item.name.to_lowercase().contains(&q)
                    || item.id.to_lowercase().contains(&q);
            }
            true
        })
        .collect();

    let avail_h = ui.available_height().max(200.0);
    let inner_depot_w = (full_w - 48.0 - 28.0).max(180.0);
    neu_well(p).show(ui, |ui| {
        ui.set_width(inner_depot_w);
        ui.set_max_width(inner_depot_w);
        egui::ScrollArea::vertical()
            .id_salt("depot_items_scroll")
            .auto_shrink([false, false])
            .max_width(inner_depot_w)
            .max_height(avail_h - 24.0)
            .show_rows(ui, 36.0, items.len(), |ui, range| {
                ui.set_width(inner_depot_w);
                let row_w = (inner_depot_w - 14.0).max(140.0);
                for idx in range {
                    let item = items[idx];
                    let mut qty = app_state.depot.get(&item.id).copied().unwrap_or(0);
                    let old = qty;

                    let controls_reserve = 256.0;
                    let left_w = (row_w - controls_reserve).max(90.0);
                    ui.horizontal(|ui| {
                        ui.set_width(row_w);
                        ui.allocate_ui_with_layout(
                            Vec2::new(left_w, 30.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                paint_item_icon(
                                    ui,
                                    28.0,
                                    Some(&item.icon_id),
                                    item.tier,
                                    images,
                                    p,
                                );
                                ui.label(
                                    RichText::new(format!("T{}", item.tier))
                                        .color(tier_color(item.tier))
                                        .small(),
                                );
                                ui.add(
                                    egui::Label::new(RichText::new(&item.name).strong()).truncate(),
                                )
                                .on_hover_text(&item.name);
                            },
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if compact_button(ui, p, "+10").clicked() {
                                qty += 10;
                            }
                            if compact_button(ui, p, "+1").clicked() {
                                qty += 1;
                            }
                            ui.add(
                                egui::DragValue::new(&mut qty)
                                    .range(0..=999_999_999)
                                    .speed(1.0),
                            );
                            if compact_button(ui, p, "-1").clicked() {
                                qty = (qty - 1).max(0);
                            }
                            if compact_button(ui, p, "-10").clicked() {
                                qty = (qty - 10).max(0);
                            }
                        });
                    });

                    if qty != old {
                        if qty <= 0 {
                            app_state.depot.remove(&item.id);
                        } else {
                            app_state.depot.insert(item.id.clone(), qty);
                        }
                        mutated = true;
                    }
                }
            });
    });

    mutated
}
