//! Modern layered Light & Dark desktop theme preserving ZOOT's layout & accent identity.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Pos2, Rect, RichText, Shadow, Stroke, TextEdit, TextStyle, Vec2, Visuals,
};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub mode: ThemeMode,
    pub bg: Color32,
    pub bg_sunken: Color32,
    pub surface: Color32,
    pub surface_raised: Color32,
    pub surface_hover: Color32,
    pub surface_active: Color32,
    pub text: Color32,
    pub text_soft: Color32,
    pub text_faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_soft: Color32,
    pub accent_text: Color32,
    pub accent_line: Color32,
    pub on_accent: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub line: Color32,
    pub shadow_dark: Color32,
}

pub fn palette(mode: ThemeMode) -> Palette {
    match mode {
        ThemeMode::Light => Palette {
            mode,
            bg: Color32::from_rgb(0xf2, 0xf4, 0xf8),
            bg_sunken: Color32::from_rgb(0xe9, 0xed, 0xf3),
            surface: Color32::from_rgb(0xff, 0xff, 0xff),
            surface_raised: Color32::from_rgb(0xf4, 0xf6, 0xfa),
            surface_hover: Color32::from_rgb(0xea, 0xee, 0xf5),
            surface_active: Color32::from_rgb(0xdf, 0xe4, 0xee),
            text: Color32::from_rgb(0x18, 0x1e, 0x29),
            text_soft: Color32::from_rgb(0x4f, 0x5b, 0x6e),
            text_faint: Color32::from_rgb(0x82, 0x8e, 0xa0),
            accent: Color32::from_rgb(0xeb, 0x6f, 0x38),
            accent_hover: Color32::from_rgb(0xf2, 0x7b, 0x45),
            accent_soft: Color32::from_rgba_unmultiplied(0xeb, 0x6f, 0x38, 30),
            accent_text: Color32::from_rgb(0xc8, 0x52, 0x1e),
            accent_line: Color32::from_rgba_unmultiplied(0xeb, 0x6f, 0x38, 170),
            on_accent: Color32::WHITE,
            success: Color32::from_rgb(0x23, 0x94, 0x5f),
            success_soft: Color32::from_rgba_unmultiplied(0x23, 0x94, 0x5f, 30),
            warning: Color32::from_rgb(0xc4, 0x82, 0x0e),
            warning_soft: Color32::from_rgba_unmultiplied(0xc4, 0x82, 0x0e, 30),
            danger: Color32::from_rgb(0xc9, 0x43, 0x43),
            danger_soft: Color32::from_rgba_unmultiplied(0xc9, 0x43, 0x43, 24),
            line: Color32::from_rgb(0xdd, 0xe2, 0xeb),
            shadow_dark: Color32::from_rgba_unmultiplied(20, 30, 50, 18),
        },
        ThemeMode::Dark => Palette {
            mode,
            bg: Color32::from_rgb(0x16, 0x19, 0x1e),
            bg_sunken: Color32::from_rgb(0x11, 0x13, 0x17),
            surface: Color32::from_rgb(0x1d, 0x21, 0x28),
            surface_raised: Color32::from_rgb(0x25, 0x2a, 0x33),
            surface_hover: Color32::from_rgb(0x2f, 0x35, 0x41),
            surface_active: Color32::from_rgb(0x37, 0x3e, 0x4b),
            text: Color32::from_rgb(0xee, 0xf1, 0xf6),
            text_soft: Color32::from_rgb(0xa2, 0xac, 0xbd),
            text_faint: Color32::from_rgb(0x6d, 0x77, 0x88),
            accent: Color32::from_rgb(0xf2, 0x88, 0x52),
            accent_hover: Color32::from_rgb(0xf7, 0x97, 0x64),
            accent_soft: Color32::from_rgba_unmultiplied(0xf2, 0x88, 0x52, 34),
            accent_text: Color32::from_rgb(0xf6, 0x9d, 0x6d),
            accent_line: Color32::from_rgba_unmultiplied(0xf2, 0x88, 0x52, 165),
            on_accent: Color32::from_rgb(0x16, 0x19, 0x1e),
            success: Color32::from_rgb(0x4f, 0xb8, 0x85),
            success_soft: Color32::from_rgba_unmultiplied(0x4f, 0xb8, 0x85, 32),
            warning: Color32::from_rgb(0xe0, 0xad, 0x4c),
            warning_soft: Color32::from_rgba_unmultiplied(0xe0, 0xad, 0x4c, 32),
            danger: Color32::from_rgb(0xe0, 0x6c, 0x6c),
            danger_soft: Color32::from_rgba_unmultiplied(0xe0, 0x6c, 0x6c, 28),
            line: Color32::from_rgb(0x2b, 0x31, 0x3c),
            shadow_dark: Color32::from_rgba_unmultiplied(0, 0, 0, 90),
        },
    }
}

pub fn rarity_color(rarity: u8, mode: ThemeMode) -> Color32 {
    match (rarity, mode) {
        (1, ThemeMode::Light) => Color32::from_rgb(0x8e, 0x98, 0xa8),
        (2, ThemeMode::Light) => Color32::from_rgb(0x9f, 0xb0, 0x1e),
        (3, ThemeMode::Light) => Color32::from_rgb(0x12, 0x97, 0xce),
        (4, ThemeMode::Light) => Color32::from_rgb(0xa4, 0x65, 0xb0),
        (5, ThemeMode::Light) => Color32::from_rgb(0xd4, 0x95, 0x0e),
        (6, ThemeMode::Light) => Color32::from_rgb(0xe6, 0x63, 0x26),
        (1, ThemeMode::Dark) => Color32::from_rgb(0x8f, 0x9b, 0xab),
        (2, ThemeMode::Dark) => Color32::from_rgb(0xb8, 0xc9, 0x3a),
        (3, ThemeMode::Dark) => Color32::from_rgb(0x38, 0xb6, 0xe6),
        (4, ThemeMode::Dark) => Color32::from_rgb(0xc1, 0x84, 0xcc),
        (5, ThemeMode::Dark) => Color32::from_rgb(0xf0, 0xb3, 0x2c),
        (6, ThemeMode::Dark) => Color32::from_rgb(0xf5, 0x8a, 0x52),
        _ => Color32::GRAY,
    }
}

pub fn tier_color(tier: i32) -> Color32 {
    match tier {
        5 => Color32::from_rgb(0xf5, 0x8a, 0x52),
        4 => Color32::from_rgb(0xe2, 0xa3, 0x18),
        3 => Color32::from_rgb(0xb2, 0x77, 0xbd),
        2 => Color32::from_rgb(0x16, 0xa6, 0xdd),
        _ => Color32::from_rgb(0x8f, 0x9b, 0xab),
    }
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    #[cfg(target_os = "windows")]
    {
        if let Ok(regular) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
            fonts.font_data.insert(
                "segoe_ui".to_owned(),
                Arc::new(FontData::from_owned(regular)),
            );
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                fam.insert(0, "segoe_ui".to_owned());
            }
        }
        if let Ok(semibold) = std::fs::read("C:\\Windows\\Fonts\\seguisb.ttf") {
            fonts.font_data.insert(
                "segoe_ui_sb".to_owned(),
                Arc::new(FontData::from_owned(semibold)),
            );
            let mut sb = vec!["segoe_ui_sb".to_owned()];
            if fonts.font_data.contains_key("segoe_ui") {
                sb.push("segoe_ui".to_owned());
            }
            fonts
                .families
                .insert(FontFamily::Name("semibold".into()), sb);
        }
        if let Ok(sym) = std::fs::read("C:\\Windows\\Fonts\\seguisym.ttf") {
            fonts
                .font_data
                .insert("segoe_sym".to_owned(), Arc::new(FontData::from_owned(sym)));
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                fam.push("segoe_sym".to_owned());
            }
        }
        for (idx, cjk_path) in [
            "C:\\Windows\\Fonts\\msyh.ttc",
            "C:\\Windows\\Fonts\\YuGothR.ttc",
            "C:\\Windows\\Fonts\\meiryo.ttc",
        ]
        .into_iter()
        .enumerate()
        {
            if let Ok(bytes) = std::fs::read(cjk_path) {
                let key = format!("cjk_fallback_{idx}");
                fonts
                    .font_data
                    .insert(key.clone(), Arc::new(FontData::from_owned(bytes)));
                if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                    fam.push(key);
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        for (idx, ui_path) in [
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/HelveticaNeue.ttc",
        ]
        .into_iter()
        .enumerate()
        {
            if let Ok(bytes) = std::fs::read(ui_path) {
                let key = format!("macos_ui_{idx}");
                fonts
                    .font_data
                    .insert(key.clone(), Arc::new(FontData::from_owned(bytes)));
                if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                    fam.insert(0, key);
                }
                break;
            }
        }
        for (idx, fallback_path) in [
            "/System/Library/Fonts/Apple Symbols.ttf",
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        ]
        .into_iter()
        .enumerate()
        {
            if let Ok(bytes) = std::fs::read(fallback_path) {
                let key = format!("macos_fallback_{idx}");
                fonts
                    .font_data
                    .insert(key.clone(), Arc::new(FontData::from_owned(bytes)));
                if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                    fam.push(key);
                }
            }
        }
    }

    // Ensure "semibold" family exists across all platforms and inherits fallback fonts.
    let prop_fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let entry = fonts
        .families
        .entry(FontFamily::Name("semibold".into()))
        .or_default();
    for name in prop_fallbacks {
        if !entry.contains(&name) {
            entry.push(name);
        }
    }

    ctx.set_fonts(fonts);
}

pub fn semibold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn semibold_text(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text.into())
        .font(semibold_font(size))
        .color(color)
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let p = palette(mode);
    let mut visuals = match mode {
        ThemeMode::Light => Visuals::light(),
        ThemeMode::Dark => Visuals::dark(),
    };
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.surface;
    visuals.extreme_bg_color = p.bg_sunken;
    visuals.faint_bg_color = p.surface_raised;
    visuals.override_text_color = Some(p.text);
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    visuals.widgets.noninteractive.bg_fill = p.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);

    visuals.widgets.inactive.bg_fill = p.surface_raised;
    visuals.widgets.inactive.weak_bg_fill = p.surface_raised;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(10);

    visuals.widgets.hovered.bg_fill = p.surface_hover;
    visuals.widgets.hovered.weak_bg_fill = p.surface_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(10);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = p.surface_active;
    visuals.widgets.active.weak_bg_fill = p.surface_active;
    visuals.widgets.active.bg_stroke = Stroke::NONE;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.accent_text);
    visuals.widgets.active.corner_radius = CornerRadius::same(10);
    visuals.widgets.active.expansion = 0.0;

    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.window_stroke = Stroke::new(1.0_f32, p.line);
    visuals.window_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: p.shadow_dark,
    };

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(12.0));
    style
        .text_styles
        .insert(TextStyle::Heading, semibold_font(22.0));
    style.spacing.item_spacing = Vec2::new(11.0, 11.0);
    style.spacing.button_padding = Vec2::new(15.0, 8.0);
    style.spacing.window_margin = Margin::same(20);
    style.spacing.indent = 20.0;
    style.spacing.interact_size.y = 34.0;
    style.spacing.slider_width = 160.0;
    style.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 6.0,
        handle_min_length: 24.0,
        bar_inner_margin: 4.0,
        bar_outer_margin: 2.0,
        ..egui::style::ScrollStyle::floating()
    };
    ctx.set_style(style);
}

/// Clean modern card with crisp 1px border and subtle elevation.
pub fn neu_card(p: Palette) -> Frame {
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(24))
        .shadow(Shadow {
            offset: [0, 2],
            blur: 10,
            spread: 0,
            color: p.shadow_dark,
        })
}

pub fn neu_card_tight(p: Palette) -> Frame {
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(18))
}

/// Recessed container with crisp hairline border.
pub fn neu_well(p: Palette) -> Frame {
    Frame::new()
        .fill(p.bg_sunken)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
}

pub fn neu_divider(ui: &mut egui::Ui, p: Palette) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 14.0), egui::Sense::hover());
    let y = rect.center().y;
    ui.painter().line_segment(
        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
        Stroke::new(1.0_f32, p.line),
    );
}

pub fn badge_pill(ui: &mut egui::Ui, text: impl Into<String>, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(semibold_text(text, 11.5, fg));
        });
}

pub fn field_label(ui: &mut egui::Ui, p: Palette, label: &str) {
    ui.label(semibold_text(label.to_uppercase(), 11.0, p.text_faint));
}

/// Clean modern desktop text input with crisp 1px border, full-box click-to-focus, and accent focus ring.
pub fn neu_input(
    ui: &mut egui::Ui,
    p: Palette,
    value: &mut String,
    hint: &str,
    width: f32,
    centered: bool,
    enabled: bool,
) -> egui::Response {
    let inner_w = (width - 24.0).max(60.0);
    let mut inner_resp: Option<egui::Response> = None;
    let frame = Frame::new()
        .fill(p.bg_sunken)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 11));

    let frame_resp = frame.show(ui, |ui| {
        ui.set_width(inner_w);
        let mut te = TextEdit::singleline(value)
            .hint_text(RichText::new(hint).color(p.text_faint))
            .frame(false)
            .desired_width(inner_w)
            .min_size(Vec2::new(inner_w, 20.0));
        if centered {
            te = te.horizontal_align(egui::Align::Center);
        }
        inner_resp = Some(ui.add_enabled(enabled, te));
    });

    let resp = inner_resp.unwrap();
    let box_rect = frame_resp.response.rect;
    if enabled
        && !resp.has_focus()
        && ui.input(|i| {
            i.pointer.primary_clicked()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|pos| box_rect.contains(pos))
        })
    {
        resp.request_focus();
    }

    if resp.has_focus() {
        ui.painter().rect_stroke(
            box_rect,
            CornerRadius::same(10),
            Stroke::new(1.5_f32, p.accent),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

/// Clean modern pill switch (`44x24`): solid accent track when ON, muted track when OFF, crisp thumb.
pub fn neu_switch(ui: &mut egui::Ui, p: Palette, checked: &mut bool) -> egui::Response {
    let size = Vec2::new(44.0, 24.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.clicked() {
        *checked = !*checked;
        resp.mark_changed();
    }

    let painter = ui.painter();
    let track_bg = if *checked {
        if resp.hovered() {
            p.accent_hover
        } else {
            p.accent
        }
    } else if resp.hovered() {
        p.surface_hover
    } else {
        p.surface_raised
    };
    painter.rect_filled(rect, CornerRadius::same(12), track_bg);

    let knob_x = if *checked {
        rect.right() - 12.0
    } else {
        rect.left() + 12.0
    };
    let knob_col = if *checked {
        Color32::WHITE
    } else {
        p.text_soft
    };
    painter.circle_filled(Pos2::new(knob_x, rect.center().y), 8.5, knob_col);

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn neu_switch_row(
    ui: &mut egui::Ui,
    p: Palette,
    checked: &mut bool,
    title: &str,
    description: &str,
) -> egui::Response {
    let mut changed_resp = None;
    ui.horizontal(|ui| {
        let r = neu_switch(ui, p, checked);
        changed_resp = Some(r);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            if description.is_empty() {
                ui.label(RichText::new(title).color(p.text_soft).size(13.5));
            } else {
                ui.label(semibold_text(title, 13.5, p.text));
                ui.label(RichText::new(description).color(p.text_faint).small());
            }
        });
    });
    changed_resp.unwrap()
}

#[allow(clippy::too_many_arguments)]
fn styled_pill_button(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    font_size: f32,
    padding: Vec2,
    radius: u8,
    min_size: Vec2,
    text_col: Color32,
    bg_rest: Color32,
    bg_hover: Color32,
    bg_active: Color32,
) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = padding;
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.bg_fill = bg_rest;
        w.inactive.weak_bg_fill = bg_rest;
        w.inactive.bg_stroke = Stroke::NONE;
        w.hovered.bg_fill = bg_hover;
        w.hovered.weak_bg_fill = bg_hover;
        w.hovered.bg_stroke = Stroke::NONE;
        w.hovered.expansion = 0.0;
        w.active.bg_fill = bg_active;
        w.active.weak_bg_fill = bg_active;
        w.active.bg_stroke = Stroke::NONE;
        w.active.expansion = 0.0;

        let btn = egui::Button::new(semibold_text(label, font_size, text_col))
            .wrap_mode(egui::TextWrapMode::Extend)
            .corner_radius(CornerRadius::same(radius))
            .min_size(min_size);
        ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

pub fn neu_chip(
    ui: &mut egui::Ui,
    p: Palette,
    pressed: bool,
    label: impl Into<String>,
) -> egui::Response {
    if pressed {
        let hover = Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), 48);
        let active = Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), 60);
        styled_pill_button(
            ui,
            label,
            12.5,
            Vec2::new(13.0, 6.0),
            9,
            Vec2::new(0.0, 32.0),
            p.accent_text,
            p.accent_soft,
            hover,
            active,
        )
    } else {
        styled_pill_button(
            ui,
            label,
            12.5,
            Vec2::new(13.0, 6.0),
            9,
            Vec2::new(0.0, 32.0),
            p.text_soft,
            p.surface_raised,
            p.surface_hover,
            p.surface_active,
        )
    }
}

pub fn neu_button(
    ui: &mut egui::Ui,
    p: Palette,
    label: impl Into<String>,
    primary: bool,
    min_width: f32,
    height: f32,
) -> egui::Response {
    if primary {
        styled_pill_button(
            ui,
            label,
            13.5,
            Vec2::new(16.0, 8.0),
            10,
            Vec2::new(min_width, height),
            p.on_accent,
            p.accent,
            p.accent_hover,
            p.accent,
        )
    } else {
        styled_pill_button(
            ui,
            label,
            13.5,
            Vec2::new(16.0, 8.0),
            10,
            Vec2::new(min_width, height),
            p.text,
            p.surface_raised,
            p.surface_hover,
            p.surface_active,
        )
    }
}

pub fn primary_button(ui: &mut egui::Ui, p: Palette, label: impl Into<String>) -> egui::Response {
    neu_button(ui, p, label, true, 0.0, 36.0)
}

/// Standard secondary action button (`34px` tall, clean borderless surface with smooth hover).
pub fn secondary_button(ui: &mut egui::Ui, p: Palette, label: impl Into<String>) -> egui::Response {
    styled_pill_button(
        ui,
        label,
        13.0,
        Vec2::new(15.0, 7.0),
        9,
        Vec2::new(0.0, 34.0),
        p.text,
        p.surface_raised,
        p.surface_hover,
        p.surface_active,
    )
}

/// Compact pill button for dense toolbars, card headers, and steppers (`30px` tall).
pub fn compact_button(ui: &mut egui::Ui, p: Palette, label: impl Into<String>) -> egui::Response {
    styled_pill_button(
        ui,
        label,
        12.5,
        Vec2::new(12.0, 6.0),
        8,
        Vec2::new(0.0, 30.0),
        p.text,
        p.surface_raised,
        p.surface_hover,
        p.surface_active,
    )
}

/// Destructive action button (`34px` tall, soft danger tint).
pub fn danger_button(ui: &mut egui::Ui, p: Palette, label: impl Into<String>) -> egui::Response {
    let hover = Color32::from_rgba_unmultiplied(p.danger.r(), p.danger.g(), p.danger.b(), 44);
    let active = Color32::from_rgba_unmultiplied(p.danger.r(), p.danger.g(), p.danger.b(), 58);
    styled_pill_button(
        ui,
        label,
        13.0,
        Vec2::new(15.0, 7.0),
        9,
        Vec2::new(0.0, 34.0),
        p.danger,
        p.danger_soft,
        hover,
        active,
    )
}

/// Vector-painted `×` icon button (`30x30`) avoiding font-glyph tofu boxes.
pub fn icon_close_button(ui: &mut egui::Ui, p: Palette, hover_text: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), egui::Sense::click());
    let hovered = resp.hovered();
    let fill = if hovered {
        p.danger_soft
    } else {
        p.surface_raised
    };
    let fg = if hovered { p.danger } else { p.text_soft };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    let c = rect.center();
    let r = 4.2_f32;
    let st = Stroke::new(1.6_f32, fg);
    painter.line_segment(
        [Pos2::new(c.x - r, c.y - r), Pos2::new(c.x + r, c.y + r)],
        st,
    );
    painter.line_segment(
        [Pos2::new(c.x + r, c.y - r), Pos2::new(c.x - r, c.y + r)],
        st,
    );

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hover_text)
}

/// Expand/collapse button with a crisp vector-painted chevron (`>` / `v`).
pub fn chevron_button(
    ui: &mut egui::Ui,
    p: Palette,
    expanded: bool,
    label: &str,
) -> egui::Response {
    let font = semibold_font(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, p.text_soft);
    let total_w = 14.0 + 16.0 + galley.size().x + 12.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, 30.0), egui::Sense::click());
    let hovered = resp.hovered();
    let fill = if hovered {
        p.surface_hover
    } else {
        p.surface_raised
    };
    let fg = if hovered { p.text } else { p.text_soft };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), fill);

    let cx = rect.left() + 14.0;
    let cy = rect.center().y;
    let st = Stroke::new(1.6_f32, fg);
    if expanded {
        painter.add(egui::Shape::line(
            vec![
                Pos2::new(cx - 4.0, cy - 2.0),
                Pos2::new(cx, cy + 2.5),
                Pos2::new(cx + 4.0, cy - 2.0),
            ],
            st,
        ));
    } else {
        painter.add(egui::Shape::line(
            vec![
                Pos2::new(cx - 2.0, cy - 4.0),
                Pos2::new(cx + 2.5, cy),
                Pos2::new(cx - 2.0, cy + 4.0),
            ],
            st,
        ));
    }

    painter.galley(
        Pos2::new(rect.left() + 26.0, cy - galley.size().y * 0.5),
        galley,
        fg,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Segmented control option pill for `neu_well` strips (Promotion, Skill Lv, Masteries, Modules, etc.).
pub fn seg_pill(
    ui: &mut egui::Ui,
    p: Palette,
    selected: bool,
    label: impl Into<String>,
) -> egui::Response {
    if selected {
        let hover = Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), 48);
        let active = Color32::from_rgba_unmultiplied(p.accent.r(), p.accent.g(), p.accent.b(), 60);
        styled_pill_button(
            ui,
            label,
            12.5,
            Vec2::new(11.0, 4.0),
            7,
            Vec2::new(0.0, 28.0),
            p.accent_text,
            p.accent_soft,
            hover,
            active,
        )
    } else {
        styled_pill_button(
            ui,
            label,
            12.5,
            Vec2::new(11.0, 4.0),
            7,
            Vec2::new(0.0, 28.0),
            p.text_soft,
            Color32::TRANSPARENT,
            p.surface_hover,
            p.surface_active,
        )
    }
}

/// Modern rounded progress bar with smooth fill and high-contrast label.
pub fn progress_bar(
    ui: &mut egui::Ui,
    p: Palette,
    fraction: f32,
    text: impl Into<String>,
    fill_override: Option<Color32>,
) {
    let frac = fraction.clamp(0.0, 1.0);
    let w = ui.available_width().max(80.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 22.0), egui::Sense::hover());
    let painter = ui.painter();

    painter.rect(
        rect,
        CornerRadius::same(11),
        p.bg_sunken,
        Stroke::new(1.0_f32, p.line),
        egui::StrokeKind::Inside,
    );

    let bar_col = fill_override.unwrap_or(p.accent);
    if frac > 0.01 {
        let fill_w = (rect.width() * frac).max(16.0).min(rect.width());
        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
        let soft_fill = Color32::from_rgba_unmultiplied(bar_col.r(), bar_col.g(), bar_col.b(), 195);
        painter.rect_filled(fill_rect, CornerRadius::same(11), soft_fill);
    }

    let label = text.into();
    let text_col = if frac > 0.52 {
        let lum = 0.2126 * f32::from(bar_col.r())
            + 0.7152 * f32::from(bar_col.g())
            + 0.0722 * f32::from(bar_col.b());
        if lum > 145.0 {
            Color32::from_rgb(0x16, 0x19, 0x1e)
        } else {
            Color32::WHITE
        }
    } else {
        p.text
    };
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        semibold_font(11.5),
        text_col,
    );
}

/// Semi-transparent dimmed modal backdrop. Returns `true` if clicked outside the modal.
pub fn modal_backdrop(ctx: &egui::Context, id_salt: &str) -> bool {
    let screen = ctx.screen_rect();
    let mut clicked_outside = false;
    egui::Area::new(egui::Id::new(id_salt))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(10, 12, 16, 140),
            );
            clicked_outside = resp.clicked();
        });
    clicked_outside
}

pub fn stat_tile_width(avail_w: f32, cols: usize, gap: f32) -> f32 {
    let n = cols.max(1) as f32;
    ((avail_w - gap * (n - 1.0) - 4.0) / n).floor().max(120.0)
}

pub fn stat_tile(
    ui: &mut egui::Ui,
    p: Palette,
    label: &str,
    value: &str,
    hint: Option<&str>,
    width: f32,
) {
    const TILE_HEIGHT: f32 = 108.0;
    let inner_w = (width - 38.0).max(80.0);
    let inner_h = TILE_HEIGHT - 38.0;
    ui.allocate_ui_with_layout(
        Vec2::new(width, TILE_HEIGHT),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_max_width(width);
            neu_card_tight(p).show(ui, |ui| {
                ui.set_min_size(Vec2::new(inner_w, inner_h));
                ui.set_max_width(inner_w);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(semibold_text(label.to_uppercase(), 10.5, p.text_faint));
                    ui.label(semibold_text(value, 22.0, p.text));
                    if let Some(h) = hint {
                        ui.label(RichText::new(h).color(p.text_soft).small());
                    }
                });
            });
        },
    );
}

/// Vector painter for `ZootMark` (`src/components/common/ZootMark.tsx`): hexagon + bold Z.
pub fn draw_zoot_mark(painter: &egui::Painter, rect: Rect, color: Color32) {
    let map = |x: f32, y: f32| -> Pos2 {
        Pos2::new(
            rect.left() + (x / 48.0) * rect.width(),
            rect.top() + (y / 48.0) * rect.height(),
        )
    };
    let hex = vec![
        map(24.0, 4.5),
        map(41.0, 14.0),
        map(41.0, 34.0),
        map(24.0, 43.5),
        map(7.0, 34.0),
        map(7.0, 14.0),
    ];
    let scale = (rect.width() / 48.0).max(0.5);
    painter.add(egui::Shape::closed_line(
        hex,
        Stroke::new(2.6_f32 * scale, color),
    ));
    let z_pts = vec![
        map(16.5, 15.5),
        map(31.5, 15.5),
        map(17.5, 32.5),
        map(32.5, 32.5),
    ];
    painter.add(egui::Shape::line(
        z_pts,
        Stroke::new(3.6_f32 * scale, color),
    ));
}

pub fn format_number(n: i64) -> String {
    let neg = n < 0;
    let s = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3 + 1);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        out.push('-');
    }
    out.chars().rev().collect()
}
