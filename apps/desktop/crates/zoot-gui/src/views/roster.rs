use crate::image_cache::{
    ImageCache, avatar_url, class_url, module_art_url, module_stage_url, potential_url, rank_url,
    skill_url,
};
use crate::theme::{
    Palette, ThemeMode, badge_pill, icon_close_button, modal_backdrop, neu_card, neu_chip,
    neu_divider, neu_input, neu_well, primary_button, progress_bar, rarity_color, secondary_button,
    seg_pill, semibold_text, stat_tile, stat_tile_width,
};
use eframe::egui::{
    self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Shadow, Stroke, Vec2,
};
use std::collections::HashSet;
use zoot_core::constants::CLASS_LIST;
use zoot_core::operator::{completion, default_operator_object, is_maxed, max_level};
use zoot_core::types::{AppState, GameData, Operator, OperatorData};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnershipFilter {
    All,
    Owned,
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RosterSort {
    Rarity,
    Progress,
    Name,
    Class,
}

impl RosterSort {
    pub fn as_str(self) -> &'static str {
        match self {
            RosterSort::Rarity => "rarity",
            RosterSort::Progress => "level",
            RosterSort::Name => "name",
            RosterSort::Class => "class",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "level" | "progress" => RosterSort::Progress,
            "name" => RosterSort::Name,
            "class" => RosterSort::Class,
            _ => RosterSort::Rarity,
        }
    }
}

pub struct RosterState {
    pub search: String,
    pub rarities: HashSet<u8>,
    pub classes: HashSet<String>,
    pub ownership: OwnershipFilter,
    pub favorites_only: bool,
    pub hide_cn_only: bool,
    pub sort: RosterSort,
    pub peek_op_id: Option<String>,
}

impl Default for RosterState {
    fn default() -> Self {
        Self {
            search: String::new(),
            rarities: HashSet::new(),
            classes: HashSet::new(),
            ownership: OwnershipFilter::All,
            favorites_only: false,
            hide_cn_only: false,
            sort: RosterSort::Rarity,
            peek_op_id: None,
        }
    }
}

pub enum RosterAction {
    None,
    EditInInput(String),
    AddGoalFor(String),
    PrefsChanged,
}

pub fn show_roster(
    ui: &mut egui::Ui,
    state: &mut RosterState,
    app_state: &AppState,
    data: &GameData,
    images: &mut ImageCache,
    p: Palette,
    mode: ThemeMode,
) -> RosterAction {
    let mut action = RosterAction::None;

    let mut owned_count = 0usize;
    let mut e2_count = 0usize;
    let mut maxed_count = 0usize;
    let mut six_count = 0usize;
    for op_data in &data.operators {
        if let Some(op) = app_state.roster.get(&op_data.id)
            && op.potential > 0
        {
            owned_count += 1;
            if op.elite == 2 {
                e2_count += 1;
            }
            if op_data.rarity == 6 {
                six_count += 1;
            }
            if is_maxed(op_data, op) {
                maxed_count += 1;
            }
        }
    }

    let avail_w = ui.available_width();
    let cols = if avail_w >= 600.0 { 4 } else { 2 };
    let tile_w = stat_tile_width(avail_w, cols, 12.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(12.0);
        stat_tile(
            ui,
            p,
            "Owned",
            &owned_count.to_string(),
            Some(&format!("of {} operators", data.operators.len())),
            tile_w,
        );
        stat_tile(ui, p, "Elite 2", &e2_count.to_string(), None, tile_w);
        stat_tile(ui, p, "Maxed", &maxed_count.to_string(), None, tile_w);
        stat_tile(ui, p, "6★ owned", &six_count.to_string(), None, tile_w);
    });

    ui.add_space(10.0);

    // Filter card
    let filter_w = (avail_w - 48.0).max(240.0);
    neu_card(p).show(ui, |ui| {
        ui.set_width(filter_w);
        ui.horizontal(|ui| {
            let filters_active = !state.search.is_empty()
                || !state.classes.is_empty()
                || !state.rarities.is_empty()
                || state.ownership != OwnershipFilter::All
                || state.favorites_only
                || state.hide_cn_only;
            let search_w = if filters_active {
                (filter_w - 92.0).max(160.0)
            } else {
                filter_w
            };
            let search_resp = neu_input(
                ui,
                p,
                &mut state.search,
                "Search operators…  (press / to focus)",
                search_w,
                false,
                true,
            );
            if !ui.ctx().wants_keyboard_input()
                && ui.ctx().input(|i| i.key_pressed(egui::Key::Slash))
            {
                search_resp.request_focus();
            }

            if filters_active && secondary_button(ui, p, "Reset").clicked() {
                state.search.clear();
                state.classes.clear();
                state.rarities.clear();
                state.ownership = OwnershipFilter::All;
                state.favorites_only = false;
                if state.hide_cn_only {
                    state.hide_cn_only = false;
                    action = RosterAction::PrefsChanged;
                }
            }
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(semibold_text("Class", 12.0, p.text_faint));
            for cls in CLASS_LIST {
                let pressed = state.classes.contains(cls);
                let fill = if pressed {
                    p.accent_soft
                } else {
                    p.surface_raised
                };
                let text_col = if pressed { p.accent_text } else { p.text_soft };
                let cls_icon_url = class_url(cls);
                let tex_id = images.get(&cls_icon_url).map(|t| t.id());

                let resp = egui::Frame::new()
                    .fill(fill)
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if let Some(tid) = tex_id {
                                let (irec, _) =
                                    ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                                ui.painter().image(
                                    tid,
                                    irec,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            }
                            ui.label(semibold_text(cls, 12.5, text_col));
                        });
                    })
                    .response
                    .interact(egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    if pressed {
                        state.classes.remove(cls);
                    } else {
                        state.classes.insert(cls.to_string());
                    }
                }
            }
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(semibold_text("Rarity", 12.0, p.text_faint));
            for r in (1..=6u8).rev() {
                let pressed = state.rarities.contains(&r);
                let fill = if pressed {
                    p.accent_soft
                } else {
                    p.surface_raised
                };
                let stroke_col = if pressed {
                    rarity_color(r, mode)
                } else {
                    p.line
                };
                let btn =
                    egui::Button::new(semibold_text(format!("★ {r}"), 12.5, rarity_color(r, mode)))
                        .fill(fill)
                        .stroke(Stroke::new(1.0_f32, stroke_col))
                        .corner_radius(CornerRadius::same(8));
                if ui.add(btn).clicked() {
                    if pressed {
                        state.rarities.remove(&r);
                    } else {
                        state.rarities.insert(r);
                    }
                }
            }

            ui.add_space(4.0);
            ui.label(semibold_text("Show", 12.0, p.text_faint));
            neu_well(p).inner_margin(Margin::same(4)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (opt, lbl) in [
                        (OwnershipFilter::All, "All"),
                        (OwnershipFilter::Owned, "Owned"),
                        (OwnershipFilter::Missing, "Missing"),
                    ] {
                        if seg_pill(ui, p, state.ownership == opt, lbl).clicked() {
                            state.ownership = opt;
                        }
                    }
                });
            });

            if neu_chip(ui, p, state.favorites_only, "★ Favorites").clicked() {
                state.favorites_only = !state.favorites_only;
            }
            if neu_chip(ui, p, state.hide_cn_only, "Global only").clicked() {
                state.hide_cn_only = !state.hide_cn_only;
                action = RosterAction::PrefsChanged;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let sort_lbl = match state.sort {
                    RosterSort::Rarity => "Rarity",
                    RosterSort::Progress => "Progress",
                    RosterSort::Name => "Name",
                    RosterSort::Class => "Class",
                };
                egui::ComboBox::from_id_salt("roster_sort_combo")
                    .selected_text(sort_lbl)
                    .show_ui(ui, |ui| {
                        for (s, lbl) in [
                            (RosterSort::Rarity, "Rarity"),
                            (RosterSort::Progress, "Progress"),
                            (RosterSort::Name, "Name"),
                            (RosterSort::Class, "Class"),
                        ] {
                            if ui.selectable_label(state.sort == s, lbl).clicked() {
                                state.sort = s;
                                action = RosterAction::PrefsChanged;
                            }
                        }
                    });
                ui.label(semibold_text("Sort", 12.0, p.text_faint));
            });
        });
    });

    ui.add_space(8.0);

    let needle = state.search.trim().to_lowercase();
    let mut filtered: Vec<(&OperatorData, Operator)> = data
        .operators
        .iter()
        .filter_map(|op_data| {
            if state.hide_cn_only && op_data.is_cn_only {
                return None;
            }
            if !state.rarities.is_empty() && !state.rarities.contains(&op_data.rarity) {
                return None;
            }
            if !state.classes.is_empty() && !state.classes.contains(&op_data.class) {
                return None;
            }
            let saved = app_state
                .roster
                .get(&op_data.id)
                .cloned()
                .unwrap_or_else(|| default_operator_object(op_data, false));
            let owned = saved.potential > 0;
            match state.ownership {
                OwnershipFilter::All => {}
                OwnershipFilter::Owned if !owned => return None,
                OwnershipFilter::Missing if owned => return None,
                _ => {}
            }
            if state.favorites_only && !saved.favorite {
                return None;
            }
            if !needle.is_empty() {
                let hit = op_data.name.to_lowercase().contains(&needle)
                    || op_data.cn_name.to_lowercase().contains(&needle)
                    || op_data.branch.name.to_lowercase().contains(&needle);
                if !hit {
                    return None;
                }
            }
            Some((op_data, saved))
        })
        .collect();

    filtered.sort_by(|(a_data, a_op), (b_data, b_op)| match state.sort {
        RosterSort::Rarity => b_data
            .rarity
            .cmp(&a_data.rarity)
            .then_with(|| a_data.name.cmp(&b_data.name)),
        RosterSort::Name => a_data.name.to_lowercase().cmp(&b_data.name.to_lowercase()),
        RosterSort::Progress => (b_op.elite * 1000 + b_op.level)
            .cmp(&(a_op.elite * 1000 + a_op.level))
            .then_with(|| b_data.rarity.cmp(&a_data.rarity))
            .then_with(|| a_data.name.cmp(&b_data.name)),
        RosterSort::Class => {
            let ca = CLASS_LIST
                .iter()
                .position(|&c| c == a_data.class)
                .unwrap_or(99);
            let cb = CLASS_LIST
                .iter()
                .position(|&c| c == b_data.class)
                .unwrap_or(99);
            ca.cmp(&cb)
                .then_with(|| b_data.rarity.cmp(&a_data.rarity))
                .then_with(|| a_data.name.cmp(&b_data.name))
        }
    });

    ui.label(
        RichText::new(format!("{} shown", filtered.len()))
            .color(p.text_soft)
            .small(),
    );
    ui.add_space(4.0);

    let card_w = 128.0_f32;
    let gap = 12.0_f32;
    let grid_w = ui.available_width();
    let cols = ((grid_w + gap) / (card_w + gap)).floor().max(2.0) as usize;
    let actual_card_w = ((grid_w - gap * (cols as f32 - 1.0)) / cols as f32).max(106.0);
    let card_h = actual_card_w + 48.0;
    let total_rows = filtered.len().div_ceil(cols);

    egui::ScrollArea::vertical()
        .id_salt("roster_card_grid")
        .auto_shrink([false, false])
        .max_width(grid_w)
        .show_rows(ui, card_h + gap, total_rows, |ui, row_range| {
            ui.set_width(grid_w);
            for row_idx in row_range {
                let start = row_idx * cols;
                let end = (start + cols).min(filtered.len());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (op_data, op_state) in &filtered[start..end] {
                        if draw_operator_card(ui, op_data, op_state, actual_card_w, images, p, mode)
                            .clicked()
                        {
                            state.peek_op_id = Some(op_data.id.clone());
                        }
                    }
                });
                ui.add_space(gap);
            }
        });

    // Operator Peek modal dialog (`OperatorPeek.tsx` parity)
    if let Some(peek_id) = state.peek_op_id.clone()
        && let Some(op_data) = data.operator_map.get(&peek_id)
    {
        let mut open = !ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        if modal_backdrop(ui.ctx(), "operator_peek_backdrop") {
            open = false;
        }
        egui::Window::new(&op_data.name)
            .id(egui::Id::new("operator_peek_modal"))
            .order(egui::Order::Foreground)
            .title_bar(false)
            .frame(neu_card(p))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(520.0)
            .show(ui.ctx(), |ui| {
                ui.set_width(472.0);
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                let op_state = app_state
                    .roster
                    .get(&peek_id)
                    .cloned()
                    .unwrap_or_else(|| default_operator_object(op_data, false));
                let owned = op_state.potential > 0;
                let url = avatar_url(
                    &op_data.id,
                    if owned { op_state.elite } else { 0 },
                    if owned {
                        op_state.skin.as_deref()
                    } else {
                        None
                    },
                );

                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(92.0), egui::Sense::hover());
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
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.heading(&op_data.name);
                            ui.label(
                                RichText::new("★".repeat(usize::from(op_data.rarity)))
                                    .color(rarity_color(op_data.rarity, mode))
                                    .strong(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_close_button(ui, p, "Close (Esc)").clicked() {
                                        open = false;
                                    }
                                },
                            );
                        });
                        ui.label(
                            RichText::new(format!(
                                "{} · {} · {}",
                                op_data.cn_name, op_data.class, op_data.branch.name
                            ))
                            .color(p.text_soft),
                        );
                        if owned {
                            let max_lv = max_level(op_data.rarity, op_state.elite);
                            ui.horizontal(|ui| {
                                badge_pill(ui, "Owned", p.success_soft, p.success);
                                ui.label(format!(
                                    "E{} · L{}/{}{}",
                                    op_state.elite,
                                    op_state.level,
                                    max_lv,
                                    if op_data.rarity > 2 {
                                        format!(" · SL{}", op_state.skill_level)
                                    } else {
                                        String::new()
                                    }
                                ));
                                let pot_url = potential_url(op_state.potential);
                                if let Some(ptex) = images.get(&pot_url) {
                                    let (pr, _) = ui.allocate_exact_size(
                                        Vec2::new(16.0, 20.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().image(
                                        ptex.id(),
                                        pr,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                }
                                ui.label(format!("P{}", op_state.potential));
                            });
                            let comp = completion(op_data, &op_state);
                            progress_bar(
                                ui,
                                p,
                                comp as f32,
                                format!("{:.0}% complete", comp * 100.0),
                                None,
                            );
                        } else {
                            badge_pill(ui, "Not owned", p.bg_sunken, p.text_faint);
                        }
                    });
                });

                if !op_data.factions.is_empty() || !op_data.pools.is_empty() {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for fid in &op_data.factions {
                            let fname = data
                                .factions
                                .get(fid)
                                .map(|f| f.power_name.as_str())
                                .unwrap_or(fid);
                            badge_pill(ui, fname, p.bg_sunken, p.text_soft);
                        }
                        for pool in &op_data.pools {
                            badge_pill(ui, pool, p.accent_soft, p.accent_text);
                        }
                    });
                }

                if !op_data.skill_data.is_empty() {
                    neu_divider(ui, p);
                    ui.label(semibold_text("Skills", 14.5, p.text));
                    for (idx, sk) in op_data.skill_data.iter().enumerate() {
                        let s_icon = sk.icon_id.as_deref().unwrap_or(&sk.skill_id);
                        let s_url = skill_url(s_icon);
                        let s_tex = images.get(&s_url).map(|t| t.id());
                        let m = op_state.masteries.get(idx).copied().unwrap_or(0);
                        egui::Frame::new()
                            .fill(p.bg_sunken)
                            .stroke(Stroke::new(1.0_f32, p.line))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (ir, _) = ui.allocate_exact_size(
                                        Vec2::splat(26.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        ir,
                                        CornerRadius::same(6),
                                        p.surface_raised,
                                    );
                                    if let Some(tid) = s_tex {
                                        ui.painter().image(
                                            tid,
                                            ir,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    }
                                    ui.label(format!("S{} · {}", idx + 1, sk.skill_name));
                                    if owned && m > 0 {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                badge_pill(
                                                    ui,
                                                    format!("M{m}"),
                                                    p.accent_soft,
                                                    p.accent_text,
                                                );
                                            },
                                        );
                                    }
                                });
                            });
                    }
                }

                if !op_data.module_data.is_empty() {
                    neu_divider(ui, p);
                    ui.label(semibold_text("Modules", 14.5, p.text));
                    for mod_data in &op_data.module_data {
                        let m_url = module_art_url(&mod_data.module_id);
                        let m_tex = images.get(&m_url).map(|t| t.id());
                        let st = op_state
                            .modules
                            .get(&mod_data.module_id)
                            .copied()
                            .unwrap_or(0);
                        egui::Frame::new()
                            .fill(p.bg_sunken)
                            .stroke(Stroke::new(1.0_f32, p.line))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (ir, _) = ui.allocate_exact_size(
                                        Vec2::splat(26.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        ir,
                                        CornerRadius::same(6),
                                        p.surface_raised,
                                    );
                                    if let Some(tid) = m_tex {
                                        ui.painter().image(
                                            tid,
                                            ir,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    }
                                    ui.label(format!(
                                        "{} · {}",
                                        mod_data.type_name, mod_data.module_name
                                    ));
                                    if owned && st > 0 {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                badge_pill(
                                                    ui,
                                                    format!("Stage {st}"),
                                                    p.accent_soft,
                                                    p.accent_text,
                                                );
                                            },
                                        );
                                    }
                                });
                            });
                    }
                }

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, p, "Edit in Input").clicked() {
                        action = RosterAction::EditInInput(op_data.id.clone());
                        state.peek_op_id = None;
                    }
                    if secondary_button(ui, p, "+ Plan Goal").clicked() {
                        action = RosterAction::AddGoalFor(op_data.id.clone());
                        state.peek_op_id = None;
                    }
                });
            });
        if !open {
            state.peek_op_id = None;
        }
    }

    action
}

pub fn paint_portrait(
    ui: &mut egui::Ui,
    rect: Rect,
    tex: Option<&egui::TextureHandle>,
    name: &str,
    owned: bool,
    rarity_col: Color32,
    p: Palette,
) {
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), p.bg_sunken);
    if let Some(t) = tex {
        let tint = if owned {
            Color32::WHITE
        } else {
            Color32::from_rgba_unmultiplied(170, 175, 185, 140)
        };
        painter.image(
            t.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            tint,
        );
    } else {
        let initials: String = name
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect();
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            initials,
            egui::FontId::proportional(18.0),
            p.text_faint,
        );
    }

    let bar = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 3.0), rect.max);
    painter.rect_filled(bar, CornerRadius::ZERO, rarity_col);
}

fn draw_operator_card(
    ui: &mut egui::Ui,
    op_data: &OperatorData,
    op_state: &Operator,
    card_w: f32,
    images: &mut ImageCache,
    p: Palette,
    mode: ThemeMode,
) -> egui::Response {
    let owned = op_state.potential > 0;
    let maxed = owned && is_maxed(op_data, op_state);
    let r_col = rarity_color(op_data.rarity, mode);
    let media_size = (card_w - 18.0).max(64.0);
    let total_h = media_size + 52.0;

    let (outer_rect, resp) =
        ui.allocate_exact_size(Vec2::new(card_w, total_h), egui::Sense::click());
    let hovered = resp.hovered();

    let bg = if owned { p.surface } else { p.bg_sunken };
    let border = if maxed {
        Stroke::new(1.4_f32, r_col)
    } else if hovered {
        Stroke::new(1.2_f32, p.accent)
    } else {
        Stroke::new(1.0_f32, p.line)
    };

    let painter = ui.painter();
    if owned {
        let shadow = Shadow {
            offset: [0, if hovered { 4 } else { 2 }],
            blur: if hovered { 12 } else { 8 },
            spread: 0,
            color: p.shadow_dark,
        };
        painter.add(shadow.as_shape(outer_rect, CornerRadius::same(12)));
    }
    painter.rect(
        outer_rect,
        CornerRadius::same(12),
        bg,
        border,
        egui::StrokeKind::Inside,
    );

    let media_rect = Rect::from_min_size(
        Pos2::new(outer_rect.left() + 9.0, outer_rect.top() + 9.0),
        Vec2::splat(media_size),
    );
    let url = avatar_url(
        &op_data.id,
        if owned { op_state.elite } else { 0 },
        if owned {
            op_state.skin.as_deref()
        } else {
            None
        },
    );
    paint_portrait(
        ui,
        media_rect,
        images.get(&url),
        &op_data.name,
        owned,
        r_col,
        p,
    );

    // Pre-fetch skill & module stage textures before borrowing painter
    let mut pip_tex_ids = Vec::new();
    if owned && op_state.skill_level > 1 {
        for idx in 0..op_data.skill_data.len() {
            if op_state.elite >= (idx as i32).min(2) {
                let m = op_state.masteries.get(idx).copied().unwrap_or(0);
                let u = rank_url(op_state.skill_level, m);
                pip_tex_ids.push(images.get(&u).map(|t| t.id()));
            }
        }
    }
    let mut mod_badges: Vec<(i32, Option<egui::TextureId>)> = Vec::new();
    if owned && op_state.elite == 2 {
        for mod_data in &op_data.module_data {
            let st = op_state
                .modules
                .get(&mod_data.module_id)
                .copied()
                .unwrap_or(0);
            if st > 0 {
                let u = module_stage_url(st);
                mod_badges.push((st, images.get(&u).map(|t| t.id())));
            }
        }
    }

    let painter = ui.painter();

    if owned && op_state.elite > 0 {
        let e_rect = Rect::from_min_size(
            Pos2::new(media_rect.left() + 5.0, media_rect.top() + 5.0),
            Vec2::new(26.0, 17.0),
        );
        painter.rect_filled(
            e_rect,
            CornerRadius::same(5),
            Color32::from_rgba_unmultiplied(20, 24, 30, 215),
        );
        painter.text(
            e_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("E{}", op_state.elite),
            egui::FontId::proportional(10.5),
            Color32::WHITE,
        );
    }

    if op_state.favorite {
        let fav_center = Pos2::new(media_rect.right() - 13.0, media_rect.top() + 13.0);
        painter.circle_filled(
            fav_center,
            9.0,
            Color32::from_rgba_unmultiplied(20, 24, 30, 205),
        );
        painter.text(
            fav_center,
            egui::Align2::CENTER_CENTER,
            "★",
            egui::FontId::proportional(11.0),
            p.accent,
        );
    }

    if owned && op_state.level > 0 {
        let lv_rect = Rect::from_min_size(
            Pos2::new(media_rect.right() - 34.0, media_rect.bottom() - 22.0),
            Vec2::new(29.0, 17.0),
        );
        painter.rect_filled(
            lv_rect,
            CornerRadius::same(5),
            Color32::from_rgba_unmultiplied(20, 24, 30, 215),
        );
        painter.text(
            lv_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("L{}", op_state.level),
            egui::FontId::proportional(10.5),
            Color32::WHITE,
        );
    }

    // Skill rank pips (bottom-left stack)
    for (i, tid_opt) in pip_tex_ids.into_iter().enumerate() {
        let pip_rect = Rect::from_min_size(
            Pos2::new(
                media_rect.left() + 5.0,
                media_rect.bottom() - 21.0 - (i as f32) * 16.0,
            ),
            Vec2::splat(14.0),
        );
        painter.rect_filled(
            pip_rect,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(18, 22, 28, 210),
        );
        if let Some(tid) = tid_opt {
            painter.image(
                tid,
                pip_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }

    // Module stage badges (right side)
    for (i, (st, tid_opt)) in mod_badges.into_iter().enumerate() {
        let mod_rect = Rect::from_min_size(
            Pos2::new(
                media_rect.right() - 21.0,
                media_rect.top() + 26.0 + (i as f32) * 18.0,
            ),
            Vec2::splat(16.0),
        );
        painter.rect_filled(
            mod_rect,
            CornerRadius::same(5),
            Color32::from_rgba_unmultiplied(20, 24, 30, 215),
        );
        if let Some(tid) = tid_opt {
            painter.image(
                tid,
                mod_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            painter.text(
                mod_rect.center(),
                egui::Align2::CENTER_CENTER,
                st.to_string(),
                egui::FontId::proportional(9.5),
                Color32::WHITE,
            );
        }
    }

    let name_pos = Pos2::new(outer_rect.left() + 10.0, media_rect.bottom() + 6.0);
    let max_chars = ((card_w - 20.0) / 7.2).max(10.0) as usize;
    let trunc_name: String = if op_data.name.chars().count() > max_chars {
        op_data
            .name
            .chars()
            .take(max_chars.saturating_sub(1))
            .chain(std::iter::once('…'))
            .collect()
    } else {
        op_data.name.clone()
    };
    painter.text(
        name_pos,
        egui::Align2::LEFT_TOP,
        trunc_name,
        egui::FontId::proportional(13.0),
        if owned { p.text } else { p.text_soft },
    );

    let sub_pos = Pos2::new(outer_rect.left() + 10.0, media_rect.bottom() + 23.0);
    let sub_text = if maxed {
        "MAXED".to_string()
    } else {
        format!("{} · {}", op_data.class, op_data.branch.name)
    };
    let trunc_sub: String = if sub_text.chars().count() > max_chars + 3 {
        sub_text
            .chars()
            .take(max_chars + 2)
            .chain(std::iter::once('…'))
            .collect()
    } else {
        sub_text
    };
    painter.text(
        sub_pos,
        egui::Align2::LEFT_TOP,
        trunc_sub,
        egui::FontId::proportional(10.5),
        if maxed { p.accent_text } else { p.text_faint },
    );

    resp
}
