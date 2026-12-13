use crate::cloud_sync::{CloudController, CloudStatus, ConflictChoice};
use crate::deep_link::{IpcEvent, IpcServer};
use crate::image_cache::ImageCache;
use crate::theme::{
    Palette, ThemeMode, apply_theme, badge_pill, draw_zoot_mark, icon_close_button, install_fonts,
    modal_backdrop, neu_button, neu_card, neu_divider, neu_well, palette, primary_button,
    progress_bar, secondary_button, semibold_text,
};
use crate::updater_ui::{
    CURRENT_VERSION, UpdateController, UpdatePollOutcome, UpdateStatus, format_bytes,
    format_download_progress,
};
use crate::views::collection::{CollectionAction, CollectionState, show_collection};
use crate::views::import::{ImportAction, ImportViewState, show_import};
use crate::views::input::{InputAction, InputState, show_input};
use crate::views::planner::{MaterialTab, PlannerAction, PlannerViewState, show_planner};
use crate::views::profile::{ProfileAction, ProfileViewState, show_profile};
use crate::views::roster::{RosterAction, RosterSort, RosterState, show_roster};
use directories::ProjectDirs;
use eframe::egui::{
    self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Stroke, Vec2, ViewportCommand,
};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zoot_core::data::{
    discover_data_dir, has_complete_data_dir, load_game_data, refresh_remote_game_data,
};
use zoot_core::storage::{
    DesktopPrefs, backup_path_for, create_default_state, load_prefs, load_save_from_path,
    load_save_with_backup, parse_save, save_prefs, save_to_path, serialize_save,
};
use zoot_core::types::{AppState, GameData};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageTab {
    Roster,
    Collection,
    Planner,
    Input,
    Import,
    Profile,
}

impl PageTab {
    fn as_str(self) -> &'static str {
        match self {
            PageTab::Roster => "roster",
            PageTab::Collection => "collection",
            PageTab::Planner => "planner",
            PageTab::Input => "input",
            PageTab::Import => "import",
            PageTab::Profile => "profile",
        }
    }

    fn from_code(s: &str) -> Self {
        match s {
            "collection" => PageTab::Collection,
            "planner" => PageTab::Planner,
            "input" => PageTab::Input,
            "import" => PageTab::Import,
            "profile" => PageTab::Profile,
            _ => PageTab::Roster,
        }
    }

    fn meta(self) -> (&'static str, &'static str) {
        match self {
            PageTab::Roster => (
                "Roster",
                "Every operator in the game, with your progress overlaid.",
            ),
            PageTab::Collection => ("Collection", "What you actually own, at a glance."),
            PageTab::Planner => (
                "Planner",
                "Set target states, track materials, and manage your depot.",
            ),
            PageTab::Input => (
                "Input",
                "Track ownership, promotion, level, skills, and modules.",
            ),
            PageTab::Import => (
                "Import",
                "Sync your roster, profile and depot directly from the game account.",
            ),
            PageTab::Profile => (
                "Profile",
                "Doctor identity, support units, cloud sync, and save management.",
            ),
        }
    }
}

fn draw_nav_icon(painter: &egui::Painter, rect: Rect, tab: PageTab, color: Color32) {
    let st = Stroke::new(1.6_f32, color);
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();
    match tab {
        PageTab::Roster => {
            let s = w * 0.34;
            let o = w * 0.24;
            for (dx, dy) in [(-o, -o), (o, -o), (-o, o), (o, o)] {
                painter.rect_stroke(
                    Rect::from_center_size(Pos2::new(c.x + dx, c.y + dy), Vec2::splat(s)),
                    CornerRadius::same(2),
                    st,
                    egui::StrokeKind::Inside,
                );
            }
        }
        PageTab::Collection => {
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
                    Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
                    Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
                ],
                st,
            );
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(rect.left() + 4.0, c.y + 3.0),
                    Pos2::new(c.x - 1.0, c.y - 2.0),
                    Pos2::new(c.x + 2.0, c.y + 1.0),
                    Pos2::new(rect.right() - 3.0, rect.top() + 4.0),
                ],
                st,
            ));
        }
        PageTab::Planner => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(w * 0.68, h * 0.78)),
                CornerRadius::same(3),
                st,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 3.5, c.y - 1.5),
                    Pos2::new(c.x + 3.5, c.y - 1.5),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 3.5, c.y + 2.5),
                    Pos2::new(c.x + 2.0, c.y + 2.5),
                ],
                st,
            );
        }
        PageTab::Input => {
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 3.5, rect.bottom() - 3.5),
                    Pos2::new(rect.right() - 3.5, rect.top() + 3.5),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 3.5, rect.bottom() - 3.5),
                    Pos2::new(rect.left() + 3.5, rect.bottom() - 7.0),
                ],
                st,
            );
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 3.5, rect.bottom() - 3.5),
                    Pos2::new(rect.left() + 7.0, rect.bottom() - 3.5),
                ],
                st,
            );
        }
        PageTab::Import => {
            painter.line_segment(
                [Pos2::new(c.x, rect.top() + 2.5), Pos2::new(c.x, c.y + 2.5)],
                st,
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.5, c.y - 1.0), Pos2::new(c.x, c.y + 2.5)],
                st,
            );
            painter.line_segment(
                [Pos2::new(c.x + 3.5, c.y - 1.0), Pos2::new(c.x, c.y + 2.5)],
                st,
            );
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(rect.left() + 2.5, c.y + 2.5),
                    Pos2::new(rect.left() + 2.5, rect.bottom() - 2.5),
                    Pos2::new(rect.right() - 2.5, rect.bottom() - 2.5),
                    Pos2::new(rect.right() - 2.5, c.y + 2.5),
                ],
                st,
            ));
        }
        PageTab::Profile => {
            painter.circle_stroke(Pos2::new(c.x, c.y - 3.0), w * 0.18, st);
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(rect.left() + 3.5, rect.bottom() - 2.5),
                    Pos2::new(c.x - 3.0, c.y + 2.5),
                    Pos2::new(c.x + 3.0, c.y + 2.5),
                    Pos2::new(rect.right() - 3.5, rect.bottom() - 2.5),
                ],
                st,
            ));
        }
    }
}

fn draw_sidebar_toggle_button(
    ui: &mut egui::Ui,
    p: Palette,
    collapsed: bool,
    size: Vec2,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let fill = if hovered {
        p.surface_hover
    } else {
        p.surface_raised
    };
    let fg = if hovered { p.text } else { p.text_soft };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), fill);

    let c = rect.center();
    let st = Stroke::new(1.5_f32, fg);
    // Double-chevron or single chevron + vertical sidebar bar
    let dir = if collapsed { 1.0_f32 } else { -1.0_f32 };
    let bar_x = c.x - dir * 5.0;
    painter.line_segment(
        [Pos2::new(bar_x, c.y - 5.0), Pos2::new(bar_x, c.y + 5.0)],
        st,
    );
    let tip_x = c.x + dir * 4.5;
    let tail_x = c.x - dir * 0.5;
    painter.add(egui::Shape::line(
        vec![
            Pos2::new(tail_x, c.y - 4.0),
            Pos2::new(tip_x, c.y),
            Pos2::new(tail_x, c.y + 4.0),
        ],
        st,
    ));

    let tip = if collapsed {
        "Expand sidebar"
    } else {
        "Collapse sidebar"
    };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

fn draw_theme_icon_button(ui: &mut egui::Ui, p: Palette, mode: ThemeMode) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(42.0, 34.0), egui::Sense::click());
    let hovered = resp.hovered();
    let fill = if hovered {
        p.surface_hover
    } else {
        p.surface_raised
    };
    let fg = if hovered { p.text } else { p.text_soft };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(9), fill);

    let c = rect.center();
    let st = Stroke::new(1.5_f32, fg);
    match mode {
        ThemeMode::Dark => {
            // Sun icon (switching to Light mode)
            painter.circle_stroke(c, 4.0, st);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (sin, cos) = a.sin_cos();
                painter.line_segment(
                    [
                        Pos2::new(c.x + cos * 6.2, c.y + sin * 6.2),
                        Pos2::new(c.x + cos * 8.2, c.y + sin * 8.2),
                    ],
                    st,
                );
            }
        }
        ThemeMode::Light => {
            // Moon crescent icon (switching to Dark mode)
            painter.circle_filled(c, 6.2, fg);
            painter.circle_filled(Pos2::new(c.x + 2.8, c.y - 2.4), 5.0, fill);
        }
    }

    let tip = match mode {
        ThemeMode::Light => "Switch to Dark mode",
        ThemeMode::Dark => "Switch to Light mode",
    };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

pub struct ZootApp {
    tab: PageTab,
    theme: ThemeMode,
    data: Result<GameData, String>,
    app_state: AppState,
    default_save_path: Option<PathBuf>,
    save_path: Option<PathBuf>,
    prefs_path: Option<PathBuf>,
    prefs: DesktopPrefs,
    sidebar_collapsed: bool,
    cloud: CloudController,
    updater: UpdateController,
    images: ImageCache,
    roster_state: RosterState,
    collection_state: CollectionState,
    input_state: InputState,
    planner_state: PlannerViewState,
    import_state: ImportViewState,
    profile_state: ProfileViewState,
    ipc_rx: mpsc::Receiver<IpcEvent>,
    ipc_server: Option<IpcServer>,
    data_rx: Option<mpsc::Receiver<GameData>>,
    toast: Option<(String, Instant)>,
}

impl ZootApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_deep_link: Option<String>) -> Self {
        let proj_dirs = ProjectDirs::from("com", "zoot", "ZOOTArknights");
        let prefs_path = proj_dirs
            .as_ref()
            .map(|dirs| dirs.config_dir().join("zoot_prefs.json"));
        let prefs = prefs_path.as_deref().map(load_prefs).unwrap_or_default();

        let theme = if prefs.theme == "light" {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        install_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, theme);

        let default_save_path = proj_dirs
            .as_ref()
            .map(|dirs| dirs.data_local_dir().join("zoot_state.json"));
        let save_path = prefs
            .custom_save_path
            .as_ref()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| default_save_path.clone());

        let creds_path = proj_dirs
            .as_ref()
            .map(|dirs| dirs.data_local_dir().join("zoot_import_token.json"));
        let cloud_session_path = proj_dirs
            .as_ref()
            .map(|dirs| dirs.data_local_dir().join("zoot_cloud_session.json"));
        let cache_dir = proj_dirs
            .as_ref()
            .map(|dirs| dirs.cache_dir().join("images"));

        let (app_state, initial_toast) = match save_path
            .as_ref()
            .filter(|p| p.is_file() || backup_path_for(p).is_file())
        {
            Some(path) => match load_save_with_backup(path) {
                Ok((st, false)) => (st, None),
                Ok((st, true)) => (
                    st,
                    Some((
                        "Primary save was unreadable; restored from backup.".to_string(),
                        Instant::now(),
                    )),
                ),
                Err(err) => (
                    create_default_state(),
                    Some((format!("Could not load save: {err}"), Instant::now())),
                ),
            },
            None => (create_default_state(), None),
        };

        let hot_data_dir = proj_dirs
            .as_ref()
            .map(|dirs| dirs.data_local_dir().join("game-data"));
        let bundled_dir = discover_data_dir().ok();
        let data_dir = hot_data_dir
            .as_ref()
            .filter(|d| has_complete_data_dir(d))
            .cloned()
            .or_else(|| bundled_dir.clone());
        let data = data_dir
            .as_deref()
            .map(load_game_data)
            .unwrap_or_else(|| Err(zoot_core::data::DataError::NotFound))
            .map_err(|e| e.to_string());

        let data_rx = hot_data_dir.map(|cache_dir| {
            let (tx, rx) = mpsc::channel();
            let ui_ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                if let Ok(Some(updated)) =
                    refresh_remote_game_data(&cache_dir, bundled_dir.as_deref())
                {
                    let _ = tx.send(updated);
                    ui_ctx.request_repaint();
                }
            });
            rx
        });

        let cloud = CloudController::new(cloud_session_path, &app_state);
        let updater = UpdateController::new(prefs.auto_check_updates, &cc.egui_ctx);

        let roster_state = RosterState {
            hide_cn_only: prefs.hide_cn_only,
            sort: RosterSort::from_code(&prefs.roster_sort),
            ..Default::default()
        };
        let planner_state = PlannerViewState {
            material_tab: MaterialTab::from_code(&prefs.material_tab),
            only_missing: prefs.only_missing,
            ..Default::default()
        };

        let (ipc_tx, ipc_rx) = mpsc::channel();
        let ipc_server = IpcServer::start(ipc_tx.clone(), cc.egui_ctx.clone());
        if let Some(url) = initial_deep_link {
            let _ = ipc_tx.send(IpcEvent::OpenUrl(url));
        }

        let sidebar_collapsed = prefs.sidebar_collapsed;

        Self {
            tab: PageTab::from_code(&prefs.last_tab),
            theme,
            data,
            app_state,
            default_save_path,
            save_path,
            prefs_path,
            prefs,
            sidebar_collapsed,
            cloud,
            updater,
            images: ImageCache::new(cache_dir),
            roster_state,
            collection_state: CollectionState::default(),
            input_state: InputState::default(),
            planner_state,
            import_state: ImportViewState::new(creds_path),
            profile_state: ProfileViewState::default(),
            ipc_rx,
            ipc_server,
            data_rx,
            toast: initial_toast,
        }
    }

    fn persist_local_only(&mut self) {
        if let Some(path) = &self.save_path
            && let Err(err) = save_to_path(path, &self.app_state)
        {
            self.set_toast(format!("Save failed: {err}"));
        }
    }

    fn persist(&mut self) {
        self.persist_local_only();
        self.cloud.notify_local_change();
    }

    fn persist_prefs(&mut self) {
        self.prefs.theme = match self.theme {
            ThemeMode::Light => "light".to_string(),
            ThemeMode::Dark => "dark".to_string(),
        };
        self.prefs.last_tab = self.tab.as_str().to_string();
        self.prefs.hide_cn_only = self.roster_state.hide_cn_only;
        self.prefs.roster_sort = self.roster_state.sort.as_str().to_string();
        self.prefs.material_tab = self.planner_state.material_tab.as_str().to_string();
        self.prefs.only_missing = self.planner_state.only_missing;
        self.prefs.sidebar_collapsed = self.sidebar_collapsed;
        if let Some(path) = &self.prefs_path {
            let _ = save_prefs(path, &self.prefs);
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn import_json_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("ZOOT Save JSON", &["json"])
            .pick_file()
        {
            self.import_from_path(&path);
        }
    }

    fn export_json_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("ZOOT Save JSON", &["json"])
            .set_file_name("zoot-save-rust.json")
            .save_file()
        {
            match serialize_save(&self.app_state)
                .map_err(|e| e.to_string())
                .and_then(|json| std::fs::write(&path, json).map_err(|e| e.to_string()))
            {
                Ok(()) => self.set_toast(format!("Exported {}", path.display())),
                Err(err) => self.set_toast(format!("Export failed: {err}")),
            }
        }
    }

    fn import_from_path(&mut self, path: &std::path::Path) {
        match std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|s| parse_save(&s).map_err(|e| e.to_string()))
        {
            Ok(loaded) => {
                self.app_state = loaded;
                self.persist();
                self.set_toast(format!("Imported {}", path.display()));
            }
            Err(err) => self.set_toast(format!("Import failed: {err}")),
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn draw_frameless_chrome(&mut self, ctx: &egui::Context, p: Palette) {
        use crate::theme::semibold_font;
        use eframe::egui::{CursorIcon, ResizeDirection};

        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

        if !is_maximized {
            let screen = ctx.screen_rect();
            let edge = 5.0_f32;
            if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                let left = pos.x - screen.left() <= edge;
                let right = screen.right() - pos.x <= edge;
                let top = pos.y - screen.top() <= edge;
                let bottom = screen.bottom() - pos.y <= edge;
                let dir = match (left, right, top, bottom) {
                    (true, _, true, _) => {
                        Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe))
                    }
                    (_, true, true, _) => {
                        Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw))
                    }
                    (true, _, _, true) => {
                        Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw))
                    }
                    (_, true, _, true) => {
                        Some((ResizeDirection::SouthEast, CursorIcon::ResizeNwSe))
                    }
                    (true, _, _, _) => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
                    (_, true, _, _) => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
                    (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
                    (_, _, _, true) => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
                    _ => None,
                };
                if let Some((resize_dir, cursor)) = dir {
                    ctx.set_cursor_icon(cursor);
                    if ctx.input(|i| i.pointer.primary_pressed()) {
                        ctx.send_viewport_cmd(ViewportCommand::BeginResize(resize_dir));
                    }
                }
            }
        }

        egui::TopBottomPanel::top("zoot_titlebar")
            .exact_height(40.0)
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ctx, |ui| {
                let bar_rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(bar_rect.left() - 14.0, bar_rect.bottom()),
                        Pos2::new(bar_rect.right() + 14.0, bar_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, p.line),
                );

                ui.horizontal_centered(|ui| {
                    let controls_w = 116.0;
                    let drag_w = (ui.available_width() - controls_w).max(120.0);
                    let (drag_rect, drag_resp) = ui.allocate_exact_size(
                        Vec2::new(drag_w, 40.0),
                        egui::Sense::click_and_drag(),
                    );

                    let logo_rect = Rect::from_center_size(
                        Pos2::new(drag_rect.left() + 10.0, drag_rect.center().y),
                        Vec2::splat(16.0),
                    );
                    draw_zoot_mark(ui.painter(), logo_rect, p.accent);
                    ui.painter().text(
                        Pos2::new(drag_rect.left() + 26.0, drag_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        "ZOOT",
                        semibold_font(12.5),
                        p.text,
                    );
                    ui.painter().text(
                        Pos2::new(drag_rect.left() + 70.0, drag_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        "Zeroth Order Oil Tank",
                        egui::FontId::proportional(12.0),
                        p.text_faint,
                    );

                    if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    if drag_resp.double_clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let btn_size = Vec2::new(32.0, 26.0);
                        let radius = CornerRadius::same(8);

                        // Close pill
                        let (close_rect, close_resp) =
                            ui.allocate_exact_size(btn_size, egui::Sense::click());
                        let close_fill = if close_resp.hovered() {
                            p.danger_soft
                        } else {
                            Color32::TRANSPARENT
                        };
                        let close_col = if close_resp.hovered() {
                            p.danger
                        } else {
                            p.text_soft
                        };
                        ui.painter().rect_filled(close_rect, radius, close_fill);
                        let cc = close_rect.center();
                        let s = 4.2_f32;
                        ui.painter().line_segment(
                            [Pos2::new(cc.x - s, cc.y - s), Pos2::new(cc.x + s, cc.y + s)],
                            Stroke::new(1.5_f32, close_col),
                        );
                        ui.painter().line_segment(
                            [Pos2::new(cc.x + s, cc.y - s), Pos2::new(cc.x - s, cc.y + s)],
                            Stroke::new(1.5_f32, close_col),
                        );
                        if close_resp.hovered() {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if close_resp.clicked() {
                            self.persist_local_only();
                            self.persist_prefs();
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }

                        // Maximize / Restore pill
                        let (max_rect, max_resp) =
                            ui.allocate_exact_size(btn_size, egui::Sense::click());
                        let max_fill = if max_resp.hovered() {
                            p.surface_hover
                        } else {
                            Color32::TRANSPARENT
                        };
                        let max_fg = if max_resp.hovered() {
                            p.text
                        } else {
                            p.text_soft
                        };
                        ui.painter().rect_filled(max_rect, radius, max_fill);
                        let mc = max_rect.center();
                        if is_maximized {
                            let front = Rect::from_center_size(
                                Pos2::new(mc.x - 1.5, mc.y + 1.5),
                                Vec2::splat(7.5),
                            );
                            let back = Rect::from_center_size(
                                Pos2::new(mc.x + 1.5, mc.y - 1.5),
                                Vec2::splat(7.5),
                            );
                            ui.painter().rect_stroke(
                                back,
                                CornerRadius::same(2),
                                Stroke::new(1.2_f32, max_fg),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().rect(
                                front,
                                CornerRadius::same(2),
                                if max_resp.hovered() {
                                    p.surface_hover
                                } else {
                                    p.bg
                                },
                                Stroke::new(1.3_f32, max_fg),
                                egui::StrokeKind::Inside,
                            );
                        } else {
                            ui.painter().rect_stroke(
                                Rect::from_center_size(mc, Vec2::splat(9.0)),
                                CornerRadius::same(2),
                                Stroke::new(1.3_f32, max_fg),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if max_resp.hovered() {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if max_resp.clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                        }

                        // Minimize pill
                        let (min_rect, min_resp) =
                            ui.allocate_exact_size(btn_size, egui::Sense::click());
                        let min_fill = if min_resp.hovered() {
                            p.surface_hover
                        } else {
                            Color32::TRANSPARENT
                        };
                        let min_fg = if min_resp.hovered() {
                            p.text
                        } else {
                            p.text_soft
                        };
                        ui.painter().rect_filled(min_rect, radius, min_fill);
                        let nc = min_rect.center();
                        ui.painter().line_segment(
                            [Pos2::new(nc.x - 4.5, nc.y), Pos2::new(nc.x + 4.5, nc.y)],
                            Stroke::new(1.5_f32, min_fg),
                        );
                        if min_resp.hovered() {
                            ctx.set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if min_resp.clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        }
                    });
                });
            });
    }
}

impl eframe::App for ZootApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(srv) = &mut self.ipc_server {
            srv.shutdown();
        }
        self.persist_local_only();
        self.persist_prefs();
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.images.poll(ctx);

        while let Ok(evt) = self.ipc_rx.try_recv() {
            match evt {
                IpcEvent::OpenUrl(url) => {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                    match self.cloud.complete_manual_redirect(&url) {
                        Ok(()) => self.profile_state.oauth_redirect_input.clear(),
                        Err(err) => self.set_toast(format!("Sign-in failed: {err}")),
                    }
                }
                IpcEvent::Focus => {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
            }
        }

        if let Some(rx) = &self.data_rx {
            match rx.try_recv() {
                Ok(updated) => {
                    self.data = Ok(updated);
                    self.data_rx = None;
                    self.set_toast("Game data updated from ZOOT backend.");
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.data_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        let (adopted_cloud, cloud_toast) = self.cloud.poll(ctx, &self.app_state);
        if let Some(remote_state) = adopted_cloud {
            self.app_state = remote_state;
            self.persist_local_only();
        }
        if let Some(msg) = cloud_toast {
            self.set_toast(msg);
        }

        match self.updater.poll(ctx) {
            UpdatePollOutcome::None => {}
            UpdatePollOutcome::Toast(msg) => self.set_toast(msg),
            UpdatePollOutcome::QuitToApply => {
                self.persist_local_only();
                self.persist_prefs();
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }

        // Drag-and-drop save JSON file import
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(file) = dropped.into_iter().find(|f| {
            f.path.as_ref().is_some_and(|p| {
                p.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            })
        }) && let Some(path) = file.path
        {
            self.import_from_path(&path);
        }

        let p: Palette = palette(self.theme);

        if let Some((_, created)) = &self.toast
            && created.elapsed() > Duration::from_secs(7)
        {
            self.toast = None;
        }

        #[cfg(not(target_os = "macos"))]
        self.draw_frameless_chrome(ctx, p);

        let owned_count = self
            .app_state
            .roster
            .values()
            .filter(|op| op.potential > 0)
            .count();
        let goals_count = self.app_state.goals.len();

        // Left Sidebar (collapsible between full 248px and compact 98px rail)
        let collapsed = self.sidebar_collapsed;
        let sidebar_w = if collapsed { 98.0 } else { 248.0 };
        let card_frame = if collapsed {
            neu_card(p).inner_margin(Margin::symmetric(12, 20))
        } else {
            neu_card(p)
        };

        egui::SidePanel::left("zoot_sidebar")
            .resizable(false)
            .exact_width(sidebar_w)
            .frame(egui::Frame::new().fill(p.bg).inner_margin(Margin::same(16)))
            .show(ctx, |ui| {
                let avail_h = ui.available_height();
                card_frame.show(ui, |ui| {
                    ui.set_min_height((avail_h - 40.0).max(400.0));
                    ui.set_width(ui.available_width());

                    if collapsed {
                        let (mark_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(42.0), egui::Sense::hover());
                        ui.painter().rect_filled(
                            mark_rect,
                            CornerRadius::same(14),
                            p.surface_raised,
                        );
                        ui.painter().rect_stroke(
                            mark_rect,
                            CornerRadius::same(14),
                            Stroke::new(1.0_f32, p.line),
                            egui::StrokeKind::Inside,
                        );
                        draw_zoot_mark(ui.painter(), mark_rect.shrink(9.0), p.accent_text);

                        ui.add_space(8.0);
                        if draw_sidebar_toggle_button(ui, p, true, Vec2::new(42.0, 28.0)).clicked()
                        {
                            self.sidebar_collapsed = false;
                            self.persist_prefs();
                        }
                        ui.add_space(14.0);
                    } else {
                        ui.horizontal(|ui| {
                            let (mark_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(42.0), egui::Sense::hover());
                            ui.painter().rect_filled(
                                mark_rect,
                                CornerRadius::same(14),
                                p.surface_raised,
                            );
                            ui.painter().rect_stroke(
                                mark_rect,
                                CornerRadius::same(14),
                                Stroke::new(1.0_f32, p.line),
                                egui::StrokeKind::Inside,
                            );
                            draw_zoot_mark(ui.painter(), mark_rect.shrink(9.0), p.accent_text);

                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(semibold_text("Z O O T", 16.0, p.text));
                                ui.label(
                                    RichText::new("ZEROTH ORDER\nOIL TANK")
                                        .color(p.text_faint)
                                        .size(9.5),
                                );
                            });

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if draw_sidebar_toggle_button(ui, p, false, Vec2::splat(28.0))
                                        .clicked()
                                    {
                                        self.sidebar_collapsed = true;
                                        self.persist_prefs();
                                    }
                                },
                            );
                        });

                        ui.add_space(18.0);
                    }

                    let nav_items: [(PageTab, &str, Option<usize>); 6] = [
                        (
                            PageTab::Roster,
                            "Roster",
                            (owned_count > 0).then_some(owned_count),
                        ),
                        (PageTab::Collection, "Collection", None),
                        (
                            PageTab::Planner,
                            "Planner",
                            (goals_count > 0).then_some(goals_count),
                        ),
                        (PageTab::Input, "Input", None),
                        (PageTab::Import, "Import", None),
                        (PageTab::Profile, "Profile", None),
                    ];

                    for (tab, label, count) in nav_items {
                        let active = self.tab == tab;
                        let row_w = if collapsed {
                            42.0
                        } else {
                            ui.available_width()
                        };
                        let (row_rect, resp) =
                            ui.allocate_exact_size(Vec2::new(row_w, 42.0), egui::Sense::click());
                        let bg = if active {
                            p.bg_sunken
                        } else if resp.hovered() {
                            p.surface_raised
                        } else {
                            Color32::TRANSPARENT
                        };
                        let painter = ui.painter();
                        painter.rect_filled(row_rect, CornerRadius::same(10), bg);
                        if active {
                            let pill = Rect::from_min_size(
                                Pos2::new(row_rect.left() + 2.0, row_rect.center().y - 10.0),
                                Vec2::new(3.5, 20.0),
                            );
                            painter.rect_filled(pill, CornerRadius::same(3), p.accent);
                        }

                        let icon_col = if active { p.accent_text } else { p.text_soft };
                        let icon_center = if collapsed {
                            row_rect.center()
                        } else {
                            Pos2::new(row_rect.left() + 22.0, row_rect.center().y)
                        };
                        let icon_rect = Rect::from_center_size(icon_center, Vec2::splat(16.0));
                        draw_nav_icon(painter, icon_rect, tab, icon_col);

                        if collapsed {
                            if let Some(c) = count
                                && c > 0
                            {
                                painter.circle_filled(
                                    Pos2::new(row_rect.right() - 7.0, row_rect.top() + 8.0),
                                    3.5,
                                    p.accent,
                                );
                            }
                        } else {
                            painter.text(
                                Pos2::new(row_rect.left() + 42.0, row_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                label,
                                egui::FontId::proportional(14.5),
                                if active { p.accent_text } else { p.text_soft },
                            );

                            if let Some(c) = count {
                                let badge_rect = Rect::from_min_size(
                                    Pos2::new(row_rect.right() - 42.0, row_rect.center().y - 10.0),
                                    Vec2::new(34.0, 20.0),
                                );
                                painter.rect_filled(
                                    badge_rect,
                                    CornerRadius::same(10),
                                    p.accent_soft,
                                );
                                painter.text(
                                    badge_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    c.to_string(),
                                    egui::FontId::proportional(11.5),
                                    p.accent_text,
                                );
                            }
                        }

                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let resp = if collapsed {
                            let tip = match count {
                                Some(c) => format!("{label} ({c})"),
                                None => label.to_string(),
                            };
                            resp.on_hover_text(tip)
                        } else {
                            resp
                        };

                        if resp.clicked() && self.tab != tab {
                            self.tab = tab;
                            self.persist_prefs();
                        }
                        ui.add_space(3.0);
                    }

                    let update_avail = self
                        .updater
                        .available_update()
                        .map(|u| u.latest_version.clone());
                    let footer_reserve = match (collapsed, update_avail.is_some()) {
                        (true, true) => 122.0,
                        (true, false) => 88.0,
                        (false, true) => 152.0,
                        (false, false) => 114.0,
                    };
                    let remaining = (ui.available_height() - footer_reserve).max(16.0);
                    ui.add_space(remaining);
                    neu_divider(ui, p);

                    if let Some(ver) = &update_avail {
                        if collapsed {
                            let upd_resp = neu_button(ui, p, "Upd", true, 42.0, 28.0)
                                .on_hover_text(format!("Update available: v{ver}"));
                            if upd_resp.clicked() {
                                self.updater.modal_open = true;
                            }
                        } else if neu_button(
                            ui,
                            p,
                            format!("Update to v{ver}"),
                            true,
                            ui.available_width(),
                            32.0,
                        )
                        .clicked()
                        {
                            self.updater.modal_open = true;
                        }
                        ui.add_space(4.0);
                    }

                    let sync_lbl = match self.cloud.status {
                        CloudStatus::Synced | CloudStatus::Syncing => "Cloud sync",
                        CloudStatus::Conflict => "Cloud conflict",
                        _ => "Local save",
                    };
                    let sync_col = match self.cloud.status {
                        CloudStatus::Synced => p.success,
                        CloudStatus::Conflict | CloudStatus::Error => p.warning,
                        _ => p.text_faint,
                    };

                    if collapsed {
                        if draw_theme_icon_button(ui, p, self.theme).clicked() {
                            self.theme = match self.theme {
                                ThemeMode::Light => ThemeMode::Dark,
                                ThemeMode::Dark => ThemeMode::Light,
                            };
                            apply_theme(ctx, self.theme);
                            self.persist_prefs();
                        }
                        ui.add_space(4.0);
                        let (dot_rect, dot_resp) =
                            ui.allocate_exact_size(Vec2::new(42.0, 18.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot_rect.center(), 4.5, sync_col);
                        dot_resp.on_hover_text(sync_lbl);
                    } else {
                        let theme_lbl = match self.theme {
                            ThemeMode::Light => "Dark mode",
                            ThemeMode::Dark => "Light mode",
                        };
                        if neu_button(ui, p, theme_lbl, false, ui.available_width(), 34.0).clicked()
                        {
                            self.theme = match self.theme {
                                ThemeMode::Light => ThemeMode::Dark,
                                ThemeMode::Dark => ThemeMode::Light,
                            };
                            apply_theme(ctx, self.theme);
                            self.persist_prefs();
                        }

                        ui.label(RichText::new(sync_lbl).color(sync_col).small());
                        ui.hyperlink_to(
                            RichText::new("Inspired by Krooster")
                                .color(p.text_faint)
                                .small(),
                            "https://krooster.com",
                        );
                    }
                });
            });

        if let Some((msg, _)) = &self.toast {
            egui::TopBottomPanel::bottom("toast_bar").show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    badge_pill(ui, "INFO", p.accent_soft, p.accent_text);
                    ui.label(RichText::new(msg).color(p.text).strong());
                });
            });
        }

        // App Update Modal Dialog
        if self.updater.modal_open {
            let mut open = !ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if modal_backdrop(ctx, "app_update_backdrop") {
                open = false;
            }
            if matches!(
                self.updater.status,
                UpdateStatus::Downloading { .. } | UpdateStatus::Installing(_)
            ) {
                open = true;
            }

            let mut trigger_install = false;
            let mut open_url: Option<String> = None;

            egui::Window::new("Update ZOOT")
                .id(egui::Id::new("app_update_modal"))
                .order(egui::Order::Foreground)
                .title_bar(false)
                .frame(neu_card(p))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(480.0)
                .show(ctx, |ui| {
                    ui.set_width(440.0);
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);

                    ui.horizontal(|ui| {
                        ui.label(semibold_text("Software Update", 17.0, p.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !matches!(
                                self.updater.status,
                                UpdateStatus::Downloading { .. } | UpdateStatus::Installing(_)
                            ) && icon_close_button(ui, p, "Close (Esc)").clicked()
                            {
                                open = false;
                            }
                        });
                    });

                    match &self.updater.status {
                        UpdateStatus::Available(info) => {
                            ui.horizontal(|ui| {
                                badge_pill(
                                    ui,
                                    format!("v{CURRENT_VERSION} -> v{}", info.latest_version),
                                    p.accent_soft,
                                    p.accent_text,
                                );
                                if let Some(asset) = &info.asset {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} ({})",
                                            asset.name,
                                            format_bytes(asset.size)
                                        ))
                                        .color(p.text_soft)
                                        .small(),
                                    );
                                }
                            });

                            if !info.notes.is_empty() {
                                neu_well(p).show(ui, |ui| {
                                    ui.set_width(416.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("update_notes_scroll")
                                        .max_height(180.0)
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(&info.notes)
                                                    .color(p.text_soft)
                                                    .small(),
                                            );
                                        });
                                });
                            }

                            ui.label(
                                RichText::new(self.updater.target.description())
                                    .color(p.text_faint)
                                    .small(),
                            );

                            let can_install = info.can_auto_install(&self.updater.target);
                            if !can_install {
                                let hint = if !self.updater.target.can_auto_apply() {
                                    "In-place auto-update is disabled for this install layout. Download the release manually on GitHub."
                                } else if info.asset.is_none() || info.asset_kind.is_none() {
                                    "No matching installer/archive for this installation type is attached to this release yet."
                                } else {
                                    "Release asset is missing a SHA-256 digest; open GitHub to verify and download manually."
                                };
                                ui.label(RichText::new(hint).color(p.warning).small());
                            }

                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.add_enabled_ui(can_install, |ui| {
                                    if primary_button(ui, p, "Download & Install").clicked() {
                                        trigger_install = true;
                                    }
                                });
                                if secondary_button(ui, p, "Open on GitHub").clicked() {
                                    open_url = Some(info.html_url.clone());
                                }
                                if secondary_button(ui, p, "Later").clicked() {
                                    open = false;
                                }
                            });
                        }
                        UpdateStatus::Downloading {
                            info,
                            downloaded,
                            total,
                        } => {
                            ui.label(semibold_text(
                                format!("Downloading ZOOT v{}…", info.latest_version),
                                14.5,
                                p.text,
                            ));
                            let (frac, lbl) = format_download_progress(
                                &info.latest_version,
                                *downloaded,
                                *total,
                            );
                            progress_bar(ui, p, frac, lbl, None);
                            ui.label(
                                RichText::new(
                                    "ZOOT will close and reopen automatically once the update is verified.",
                                )
                                .color(p.text_soft)
                                .small(),
                            );
                        }
                        UpdateStatus::Installing(ver) => {
                            ui.label(semibold_text(
                                format!("Installing ZOOT v{ver}…"),
                                14.5,
                                p.accent_text,
                            ));
                            progress_bar(ui, p, 1.0, "Restarting…", None);
                        }
                        _ => {
                            open = false;
                        }
                    }
                });

            if trigger_install {
                self.updater.start_install(ctx);
            }
            if let Some(url) = open_url {
                ctx.open_url(egui::OpenUrl::new_tab(url));
            }
            if !open {
                self.updater.modal_open = false;
            }
        }

        // Cloud Conflict Dialog (mirrors src/state/cloud.tsx)
        if self.cloud.conflict.is_some() {
            let mut open = !ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if modal_backdrop(ctx, "cloud_conflict_backdrop") {
                open = false;
            }
            let mut choice: Option<ConflictChoice> = None;
            egui::Window::new("Two different saves")
                .id(egui::Id::new("cloud_conflict_modal"))
                .order(egui::Order::Foreground)
                .title_bar(false)
                .frame(neu_card(p))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(450.0)
                .show(ctx, |ui| {
                    ui.set_width(410.0);
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                    ui.horizontal(|ui| {
                        ui.label(semibold_text("Two different saves", 17.0, p.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_close_button(ui, p, "Close (Esc)").clicked() {
                                open = false;
                            }
                        });
                    });
                    ui.label("This device and your cloud account both have different progress.");
                    ui.label(
                        RichText::new(
                            "Pick which save to keep. The other is replaced. Tip: export a local backup from Profile first if unsure.",
                        )
                        .color(p.text_soft)
                        .small(),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if secondary_button(ui, p, "Use cloud save").clicked() {
                            choice = Some(ConflictChoice::UseCloud);
                        }
                        if primary_button(ui, p, "Overwrite cloud with this app").clicked() {
                            choice = Some(ConflictChoice::UseLocal);
                        }
                    });
                });
            if let Some(c) = choice {
                if let Some(adopted) = self.cloud.resolve_conflict(c, &self.app_state) {
                    self.app_state = adopted;
                    self.persist_local_only();
                    self.set_toast("Loaded save from cloud");
                }
            } else if !open {
                self.cloud.conflict = None;
            }
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(Margin::symmetric(34, 24)),
            )
            .show(ctx, |ui| {
                let avail_w = ui.available_width();
                let content_w = avail_w.min(1380.0);
                let side_pad = ((avail_w - content_w) * 0.5).max(0.0);

                ui.horizontal_top(|ui| {
                    if side_pad > 0.0 {
                        ui.add_space(side_pad);
                    }
                    ui.allocate_ui_with_layout(
                        Vec2::new(content_w, ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(content_w);

                            let (title, subtitle) = self.tab.meta();
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                ui.label(semibold_text(title, 26.0, p.text));
                                ui.label(RichText::new(subtitle).color(p.text_faint).small());
                            });
                            ui.add_space(18.0);

                            let data = match self.data.clone() {
                                Ok(d) => d,
                                Err(err) => {
                                    neu_card(p).show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.heading("Game data not found");
                                        ui.label(RichText::new(&err).color(p.danger));
                                        ui.label(
                                            "Run from the ZOOTArknights repository root or set ZOOT_DATA_DIR to public/data.",
                                        );
                                        if secondary_button(ui, p, "Retry").clicked() {
                                            self.data = discover_data_dir()
                                                .and_then(|dir| load_game_data(&dir))
                                                .map_err(|e| e.to_string());
                                        }
                                    });
                                    return;
                                }
                            };

                            match self.tab {
                                PageTab::Roster => {
                                    match show_roster(
                                        ui,
                                        &mut self.roster_state,
                                        &self.app_state,
                                        &data,
                                        &mut self.images,
                                        p,
                                        self.theme,
                                    ) {
                                        RosterAction::None => {}
                                        RosterAction::EditInInput(op_id) => {
                                            self.input_state.selected_op_id = Some(op_id);
                                            self.tab = PageTab::Input;
                                            self.persist_prefs();
                                        }
                                        RosterAction::AddGoalFor(op_id) => {
                                            self.planner_state.open_new_goal(
                                                &op_id,
                                                &self.app_state,
                                                &data,
                                            );
                                            self.tab = PageTab::Planner;
                                            self.persist_prefs();
                                        }
                                        RosterAction::PrefsChanged => self.persist_prefs(),
                                    }
                                }
                                PageTab::Collection => {
                                    match show_collection(
                                        ui,
                                        &mut self.collection_state,
                                        &self.app_state,
                                        &data,
                                        &mut self.images,
                                        p,
                                        self.theme,
                                    ) {
                                        CollectionAction::None => {}
                                        CollectionAction::OpenInput => {
                                            self.tab = PageTab::Input;
                                            self.persist_prefs();
                                        }
                                        CollectionAction::InspectOperator(op_id) => {
                                            self.roster_state.peek_op_id = Some(op_id);
                                            self.tab = PageTab::Roster;
                                            self.persist_prefs();
                                        }
                                    }
                                }
                                PageTab::Planner => {
                                    match show_planner(
                                        ui,
                                        &mut self.planner_state,
                                        &mut self.app_state,
                                        &data,
                                        &mut self.images,
                                        p,
                                        self.theme,
                                    ) {
                                        PlannerAction::None => {}
                                        PlannerAction::Mutated(msg) => {
                                            self.persist();
                                            if let Some(m) = msg {
                                                self.set_toast(m);
                                            }
                                        }
                                        PlannerAction::Toast(msg) => self.set_toast(msg),
                                        PlannerAction::PrefsChanged => self.persist_prefs(),
                                    }
                                }
                                PageTab::Input => {
                                    match show_input(
                                        ui,
                                        &mut self.input_state,
                                        &mut self.app_state,
                                        &data,
                                        &mut self.images,
                                        p,
                                        self.theme,
                                    ) {
                                        InputAction::None => {}
                                        InputAction::Mutated => self.persist(),
                                        InputAction::AddGoalFor(op_id) => {
                                            self.planner_state.open_new_goal(
                                                &op_id,
                                                &self.app_state,
                                                &data,
                                            );
                                            self.tab = PageTab::Planner;
                                            self.persist_prefs();
                                        }
                                        InputAction::ImportSave => self.import_json_dialog(),
                                        InputAction::ExportSave => self.export_json_dialog(),
                                    }
                                }
                                PageTab::Import => {
                                    match show_import(
                                        ui,
                                        ctx,
                                        &mut self.import_state,
                                        &mut self.app_state,
                                        &data,
                                        &mut self.images,
                                        p,
                                    ) {
                                        ImportAction::None => {}
                                        ImportAction::Mutated(msg) => {
                                            self.persist();
                                            self.set_toast(msg);
                                        }
                                        ImportAction::Toast(msg) => self.set_toast(msg),
                                    }
                                }
                                PageTab::Profile => {
                                    let has_custom = self.prefs.custom_save_path.is_some();
                                    match show_profile(
                                        ui,
                                        &mut self.profile_state,
                                        &mut self.app_state,
                                        &data,
                                        &mut self.images,
                                        &self.cloud,
                                        &self.updater,
                                        self.prefs.auto_check_updates,
                                        self.save_path.as_deref(),
                                        has_custom,
                                        p,
                                        self.theme,
                                    ) {
                                        ProfileAction::None => {}
                                        ProfileAction::Mutated => self.persist(),
                                        ProfileAction::ResetAll => {
                                            self.persist();
                                            self.set_toast("Local save reset");
                                        }
                                        ProfileAction::ImportJson => self.import_json_dialog(),
                                        ProfileAction::ExportJson => self.export_json_dialog(),
                                        ProfileAction::CopySaveJson => {
                                            if let Ok(json) = serialize_save(&self.app_state) {
                                                ctx.copy_text(json);
                                                self.set_toast("Copied save JSON to clipboard");
                                            }
                                        }
                                        ProfileAction::CopyProfileText => {
                                            let prof = &self.app_state.profile;
                                            let doc = if prof.name.is_empty() {
                                                "Doctor"
                                            } else {
                                                prof.name.as_str()
                                            };
                                            let mut lines = vec![
                                                format!(
                                                    "{doc}{}",
                                                    if prof.uid.is_empty() {
                                                        String::new()
                                                    } else {
                                                        format!("#{}", prof.uid)
                                                    }
                                                ),
                                                format!(
                                                    "Server {} · Doctor level {}",
                                                    prof.server.as_str(),
                                                    prof.level
                                                ),
                                            ];
                                            if !prof.onboard.is_empty() {
                                                lines.push(format!("Onboard {}", prof.onboard));
                                            }
                                            if let Some(asst) = prof
                                                .assistant
                                                .as_deref()
                                                .and_then(|id| data.operator_map.get(id))
                                            {
                                                lines.push(format!("Assistant: {}", asst.name));
                                            }
                                            lines.push("Supports:".to_string());
                                            for (i, slot) in prof.supports.iter().enumerate() {
                                                if let Some(s) = slot {
                                                    let name = data
                                                        .operator_map
                                                        .get(&s.op_id)
                                                        .map(|o| o.name.as_str())
                                                        .unwrap_or(&s.op_id);
                                                    lines.push(format!(
                                                        "- {name} · skill {}{}",
                                                        s.skill,
                                                        if s.module > 0 {
                                                            format!(" · module {}", s.module)
                                                        } else {
                                                            String::new()
                                                        }
                                                    ));
                                                } else {
                                                    lines.push(format!("- Slot {}: empty", i + 1));
                                                }
                                            }
                                            ctx.copy_text(lines.join("\n"));
                                            self.set_toast("Profile copied to clipboard");
                                        }
                                        ProfileAction::OpenSaveFolder => {
                                            if let Some(path) = &self.save_path {
                                                if path.is_file() {
                                                    let _ = std::process::Command::new("explorer.exe")
                                                        .arg(format!("/select,{}", path.display()))
                                                        .spawn();
                                                } else if let Some(dir) = path.parent() {
                                                    let _ = std::fs::create_dir_all(dir);
                                                    let _ = std::process::Command::new("explorer.exe")
                                                        .arg(dir)
                                                        .spawn();
                                                }
                                            }
                                        }
                                        ProfileAction::ChangeSaveFile => {
                                            if let Some(path) = rfd::FileDialog::new()
                                                .add_filter("ZOOT Save JSON", &["json"])
                                                .set_file_name("zoot_state.json")
                                                .save_file()
                                            {
                                                if path.is_file() {
                                                    if let Ok(st) = load_save_from_path(&path) {
                                                        self.app_state = st;
                                                    }
                                                } else {
                                                    let _ = save_to_path(&path, &self.app_state);
                                                }
                                                self.save_path = Some(path.clone());
                                                self.prefs.custom_save_path =
                                                    Some(path.to_string_lossy().to_string());
                                                self.persist_prefs();
                                                self.set_toast(format!(
                                                    "Using save file {}",
                                                    path.display()
                                                ));
                                            }
                                        }
                                        ProfileAction::ResetSaveLocation => {
                                            self.prefs.custom_save_path = None;
                                            self.save_path = self.default_save_path.clone();
                                            self.persist_prefs();
                                            self.persist_local_only();
                                            self.set_toast("Switched back to default save path");
                                        }
                                        ProfileAction::RestoreBackup => {
                                            if let Some(path) = &self.save_path {
                                                let bk = backup_path_for(path);
                                                match load_save_from_path(&bk) {
                                                    Ok(st) => {
                                                        self.app_state = st;
                                                        self.persist();
                                                        self.set_toast("Restored save from backup");
                                                    }
                                                    Err(err) => self.set_toast(format!(
                                                        "Backup restore failed: {err}"
                                                    )),
                                                }
                                            }
                                        }
                                        ProfileAction::CloudSignIn(provider) => {
                                            if let Err(err) = self.cloud.start_sign_in(provider) {
                                                self.set_toast(format!(
                                                    "Could not start sign-in: {err}"
                                                ));
                                            }
                                        }
                                        ProfileAction::CloudCancelSignIn => {
                                            self.cloud.cancel_sign_in();
                                            self.profile_state.oauth_redirect_input.clear();
                                            self.set_toast("Sign-in cancelled");
                                        }
                                        ProfileAction::CloudReopenBrowser => {
                                            if let Err(err) = self.cloud.reopen_auth_browser() {
                                                self.set_toast(err);
                                            }
                                        }
                                        ProfileAction::CloudCompleteManual(raw) => {
                                            match self.cloud.complete_manual_redirect(&raw) {
                                                Ok(()) => {
                                                    self.profile_state.oauth_redirect_input.clear();
                                                }
                                                Err(err) => {
                                                    self.set_toast(format!(
                                                        "Sign-in failed: {err}"
                                                    ));
                                                }
                                            }
                                        }
                                        ProfileAction::CloudSyncNow => {
                                            self.cloud.start_reconcile(&self.app_state);
                                        }
                                        ProfileAction::CloudSignOut => {
                                            self.cloud.sign_out();
                                            self.set_toast(
                                                "Signed out. Your save stays local.",
                                            );
                                        }
                                        ProfileAction::CheckUpdates => {
                                            self.updater.start_check(true, ctx);
                                        }
                                        ProfileAction::OpenUpdateModal => {
                                            self.updater.modal_open = true;
                                        }
                                        ProfileAction::ToggleAutoUpdates(enabled) => {
                                            self.prefs.auto_check_updates = enabled;
                                            self.persist_prefs();
                                        }
                                    }
                                }
                            }
                        },
                    );
                });
            });
    }
}
