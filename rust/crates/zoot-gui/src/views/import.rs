use crate::image_cache::ImageCache;
use crate::theme::{
    Palette, badge_pill, chevron_button, field_label, format_number, icon_close_button, neu_button,
    neu_card, neu_divider, neu_input, neu_switch_row, neu_well, secondary_button, semibold_text,
    stat_tile, stat_tile_width,
};
use crate::views::depot::item_qty_pill;
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Pos2, RichText, Stroke, Vec2};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use zoot_core::import::{
    GameImportResponse, ImportError, ImportOptions, ImportServer, ImportSummary, SavedCredentials,
    clear_credentials, fetch_account_with_code, fetch_account_with_token, load_saved_credentials,
    map_imported_account, save_credentials, send_auth_mail,
};
use zoot_core::ocr::{discover_ocr_script, recognize_depot_screenshots};
use zoot_core::planner::goal_view;
use zoot_core::types::{AppState, GameData};

const RESEND_SECONDS: u64 = 30;
const MAX_SCREENSHOTS: usize = 12;

enum WorkerMsg {
    CodeSent(Result<(), String>),
    Synced {
        result: Result<Box<GameImportResponse>, String>,
        server: ImportServer,
    },
    OcrDone(Result<BTreeMap<String, i64>, String>),
}

pub struct ImportViewState {
    pub server: ImportServer,
    pub email: String,
    pub code: String,
    pub code_sent: bool,
    pub cooldown_until: Option<Instant>,
    pub confirmed: bool,
    pub options: ImportOptions,
    pub remember: bool,
    pub prune_goals: bool,
    pub busy_label: Option<&'static str>,
    pub summary: Option<ImportSummary>,
    pub status_banner: Option<(bool, String)>,
    pub saved: Option<SavedCredentials>,
    pub creds_path: Option<PathBuf>,
    pub ocr_files: Vec<PathBuf>,
    pub ocr_busy: bool,
    pub ocr_result: Option<BTreeMap<String, i64>>,
    pub ocr_applied: bool,
    pub show_how_it_works: bool,
    rx: Option<mpsc::Receiver<WorkerMsg>>,
    ocr_rx: Option<mpsc::Receiver<WorkerMsg>>,
}

impl ImportViewState {
    pub fn new(creds_path: Option<PathBuf>) -> Self {
        let saved = creds_path.as_deref().and_then(load_saved_credentials);
        let server = saved.as_ref().map(|s| s.server).unwrap_or(ImportServer::En);
        Self {
            server,
            email: String::new(),
            code: String::new(),
            code_sent: false,
            cooldown_until: None,
            confirmed: false,
            options: ImportOptions::default(),
            remember: true,
            prune_goals: true,
            busy_label: None,
            summary: None,
            status_banner: None,
            saved,
            creds_path,
            ocr_files: Vec::new(),
            ocr_busy: false,
            ocr_result: None,
            ocr_applied: false,
            show_how_it_works: false,
            rx: None,
            ocr_rx: None,
        }
    }
}

pub enum ImportAction {
    None,
    Mutated(String),
    Toast(String),
}

fn is_valid_email(email: &str) -> bool {
    let trimmed = email.trim();
    let Some((local, domain)) = trimmed.split_once('@') else {
        return false;
    };
    !local.is_empty() && domain.contains('.') && !trimmed.contains(char::is_whitespace)
}

fn draw_stepper(
    ui: &mut egui::Ui,
    p: Palette,
    step1_done: bool,
    step2_done: bool,
    step3_active: bool,
) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 32.0), egui::Sense::hover());
    let painter = ui.painter();

    let steps = [
        (1, "Email", step1_done, !step1_done),
        (2, "Code", step2_done, step1_done && !step2_done),
        (3, "Sync", step2_done, step3_active && !step2_done),
    ];

    let x_positions = [
        rect.left() + 16.0,
        rect.left() + w * 0.45,
        rect.right() - 62.0,
    ];
    let y = rect.center().y;

    for i in 0..2 {
        let x1 = x_positions[i] + 58.0;
        let x2 = x_positions[i + 1] - 18.0;
        if x2 > x1 {
            painter.line_segment(
                [Pos2::new(x1, y), Pos2::new(x2, y)],
                Stroke::new(1.0_f32, p.line),
            );
        }
    }

    for (idx, (num, label, done, active)) in steps.into_iter().enumerate() {
        let cx = x_positions[idx];
        let circle_col = if done {
            p.success
        } else if active {
            p.accent
        } else {
            p.text_faint
        };
        let circle_fill = if done { p.success_soft } else { p.bg_sunken };
        painter.circle(
            Pos2::new(cx, y),
            12.0,
            circle_fill,
            Stroke::new(1.4_f32, circle_col),
        );
        painter.text(
            Pos2::new(cx, y),
            egui::Align2::CENTER_CENTER,
            if done {
                "✓".to_string()
            } else {
                num.to_string()
            },
            egui::FontId::proportional(11.5),
            circle_col,
        );
        painter.text(
            Pos2::new(cx + 18.0, y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.0),
            if active || done { p.text } else { p.text_faint },
        );
    }
}

pub fn show_import(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    state: &mut ImportViewState,
    app_state: &mut AppState,
    data: &GameData,
    images: &mut ImageCache,
    p: Palette,
) -> ImportAction {
    let mut action = ImportAction::None;

    if let Some(rx) = &state.rx {
        match rx.try_recv() {
            Ok(WorkerMsg::CodeSent(res)) => {
                state.busy_label = None;
                state.rx = None;
                match res {
                    Ok(()) => {
                        state.code_sent = true;
                        state.cooldown_until =
                            Some(Instant::now() + std::time::Duration::from_secs(RESEND_SECONDS));
                        let msg = "Code sent. It can take a minute — check spam too.".to_string();
                        state.status_banner = Some((false, msg.clone()));
                        action = ImportAction::Toast(msg);
                    }
                    Err(err) => {
                        let msg = format!("Send failed: {err}");
                        state.status_banner = Some((true, msg.clone()));
                        action = ImportAction::Toast(msg);
                    }
                }
            }
            Ok(WorkerMsg::Synced { result, server }) => {
                state.busy_label = None;
                state.rx = None;
                match result {
                    Ok(resp) => {
                        let mapped = map_imported_account(
                            &resp.user,
                            data,
                            &app_state.roster,
                            &app_state.profile,
                            state.options,
                        );
                        if state.options.operators {
                            app_state.roster = mapped.roster.clone();
                        }
                        if state.options.depot {
                            app_state.depot = mapped.depot.clone();
                        }
                        if state.options.profile {
                            let mut prof = mapped.profile.clone();
                            prof.server = server.to_profile_server();
                            prof.supports = mapped.supports.clone();
                            app_state.profile = prof;
                        }
                        if state.prune_goals {
                            let roster_ref = &app_state.roster;
                            app_state.goals.retain(|g| {
                                !goal_view(g, roster_ref, data).is_some_and(|v| v.complete)
                            });
                        }

                        if state.remember {
                            let saved_at = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs();
                            let creds = SavedCredentials {
                                server,
                                token_data: resp.token_data,
                                saved_at,
                            };
                            if let Some(path) = &state.creds_path {
                                let _ = save_credentials(path, &creds);
                            }
                            state.saved = Some(creds);
                        } else {
                            if let Some(path) = &state.creds_path {
                                clear_credentials(path);
                            }
                            state.saved = None;
                        }

                        let msg = format!(
                            "Imported {} operators and {} depot items.",
                            mapped.summary.operators, mapped.summary.depot_items
                        );
                        state.summary = Some(mapped.summary);
                        state.status_banner = Some((false, msg.clone()));
                        state.code.clear();
                        action = ImportAction::Mutated(msg);
                    }
                    Err(err) => {
                        let msg = format!("Import failed: {err}");
                        state.status_banner = Some((true, msg.clone()));
                        action = ImportAction::Toast(msg);
                    }
                }
            }
            Ok(WorkerMsg::OcrDone(_)) => {}
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                state.busy_label = None;
                state.rx = None;
            }
        }
    }

    if let Some(rx) = &state.ocr_rx {
        match rx.try_recv() {
            Ok(WorkerMsg::OcrDone(res)) => {
                state.ocr_busy = false;
                state.ocr_rx = None;
                match res {
                    Ok(items) => {
                        let known: BTreeMap<String, i64> = items
                            .into_iter()
                            .filter(|(id, count)| data.item_map.contains_key(id) && *count > 0)
                            .collect();
                        if known.is_empty() {
                            action = ImportAction::Toast(
                                "No materials recognized. Use full-screen depot screenshots."
                                    .to_string(),
                            );
                        }
                        state.ocr_result = Some(known);
                    }
                    Err(err) => action = ImportAction::Toast(format!("OCR failed: {err}")),
                }
            }
            Ok(_) => {}
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                state.ocr_busy = false;
                state.ocr_rx = None;
            }
        }
    }

    let cooldown_secs = state
        .cooldown_until
        .and_then(|until| until.checked_duration_since(Instant::now()))
        .map(|d| d.as_secs() + 1)
        .unwrap_or(0);
    if cooldown_secs > 0 {
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
    }

    let full_w = ui.available_width();
    egui::ScrollArea::vertical()
        .id_salt("import_scroll")
        .auto_shrink([false, false])
        .max_width(full_w)
        .show(ui, |ui| {
            ui.set_width(full_w);
            // Full-width Warning banner
            neu_card(p).show(ui, |ui| {
                ui.set_width((full_w - 48.0).max(200.0));
                ui.horizontal(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(icon_rect, CornerRadius::same(10), p.warning_soft);
                    ui.painter().text(
                        icon_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "⚠",
                        egui::FontId::proportional(17.0),
                        p.warning,
                    );
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(semibold_text(
                            "Unofficial, use at your own risk",
                            14.5,
                            p.text,
                        ));
                        ui.label(
                            RichText::new(
                                "ZOOT mimics the game login on your own machine. Logging in through Yostar signs the game client out, and Hypergryph/Yostar have not approved tools like this. Your email and code only travel to your device and the official servers — no third party is involved.",
                            )
                            .color(p.text_faint)
                            .small(),
                        );
                    });
                });
            });

            ui.add_space(18.0);

            let gap = 18.0;
            let left_w = ((full_w - gap) * 0.56).clamp(360.0, 740.0);
            let right_w = (full_w - left_w - gap).max(280.0);
            let busy = state.busy_label.is_some();

            ui.horizontal_top(|ui| {
                // Left column: Yostar login card
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 560.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        neu_card(p).show(ui, |ui| {
                            let inner_w = (left_w - 48.0).max(280.0);
                            ui.set_width(inner_w);

                            draw_stepper(
                                ui,
                                p,
                                state.code_sent,
                                state.summary.is_some(),
                                !state.code.is_empty() && state.code.len() >= 4,
                            );

                            ui.add_space(10.0);

                            ui.horizontal(|ui| {
                                ui.label(semibold_text("Account", 16.0, p.text));
                                let seg_w = 136.0;
                                let push = (inner_w - 75.0 - seg_w).max(8.0);
                                ui.add_space(push);
                                Frame::new()
                                    .fill(p.bg_sunken)
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(Margin::same(4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 2.0;
                                            for srv in [
                                                ImportServer::En,
                                                ImportServer::Jp,
                                                ImportServer::Kr,
                                            ] {
                                                let active = state.server == srv;
                                                let btn = egui::Button::new(semibold_text(
                                                    srv.label(),
                                                    12.5,
                                                    if active { p.accent_text } else { p.text_soft },
                                                ))
                                                .fill(if active {
                                                    p.surface_raised
                                                } else {
                                                    Color32::TRANSPARENT
                                                })
                                                .stroke(Stroke::NONE)
                                                .corner_radius(CornerRadius::same(8))
                                                .min_size(Vec2::new(38.0, 26.0));
                                                if ui.add_enabled(!busy, btn).clicked() {
                                                    state.server = srv;
                                                    state.code_sent = false;
                                                    state.code.clear();
                                                    state.cooldown_until = None;
                                                }
                                            }
                                        });
                                    });
                            });

                            ui.add_space(12.0);
                            field_label(ui, p, "Yostar email");
                            let email_valid = is_valid_email(&state.email);
                            let send_w = 108.0;
                            let email_w = (inner_w - send_w - 10.0).max(160.0);
                            ui.horizontal(|ui| {
                                neu_input(
                                    ui,
                                    p,
                                    &mut state.email,
                                    "doctor@example.com",
                                    email_w,
                                    false,
                                    !busy,
                                );

                                let send_lbl = if state.busy_label == Some("sending") {
                                    "Sending…".to_string()
                                } else if cooldown_secs > 0 {
                                    format!("Resend {cooldown_secs}s")
                                } else {
                                    "Send code".to_string()
                                };
                                ui.add_enabled_ui(
                                    email_valid && !busy && cooldown_secs == 0,
                                    |ui| {
                                        if neu_button(ui, p, send_lbl, false, send_w, 40.0)
                                            .clicked()
                                        {
                                            let email = state.email.trim().to_string();
                                            let server = state.server;
                                            let (tx, rx) = mpsc::channel();
                                            state.rx = Some(rx);
                                            state.busy_label = Some("sending");
                                            std::thread::spawn(move || {
                                                let res = send_auth_mail(&email, server)
                                                    .map_err(|e: ImportError| e.to_string());
                                                let _ = tx.send(WorkerMsg::CodeSent(res));
                                            });
                                        }
                                    },
                                );
                            });
                            ui.label(
                                RichText::new(
                                    "Use the email bound in game (User Center → Bind Email), not a Google/Apple login.",
                                )
                                .color(p.text_faint)
                                .small(),
                            );

                            // Always editable when !busy (fixes inability to enter code!)
                            ui.add_space(12.0);
                            field_label(ui, p, "Email code");
                            let code_resp = neu_input(
                                ui,
                                p,
                                &mut state.code,
                                "0 0 0 0 0 0",
                                inner_w,
                                true,
                                !busy,
                            );
                            if code_resp.changed() {
                                state.code.retain(|c| c.is_ascii_digit());
                                if state.code.len() > 8 {
                                    state.code.truncate(8);
                                }
                            }
                            if !state.code_sent {
                                ui.label(
                                    RichText::new(
                                        "Click 'Send code' above, or type an active code you already received.",
                                    )
                                    .color(p.text_faint)
                                    .small(),
                                );
                            }

                            ui.add_space(6.0);
                            let confirm_bg = match p.mode {
                                crate::theme::ThemeMode::Dark => {
                                    Color32::from_rgba_unmultiplied(0xf2, 0x88, 0x52, 20)
                                }
                                crate::theme::ThemeMode::Light => {
                                    Color32::from_rgba_unmultiplied(0xeb, 0x6f, 0x38, 22)
                                }
                            };
                            Frame::new()
                                .fill(confirm_bg)
                                .stroke(Stroke::new(1.0_f32, p.accent_soft))
                                .corner_radius(CornerRadius::same(12))
                                .inner_margin(Margin::symmetric(14, 12))
                                .show(ui, |ui| {
                                    ui.set_width((inner_w - 28.0).max(200.0));
                                    ui.add_enabled_ui(!busy, |ui| {
                                        neu_switch_row(
                                            ui,
                                            p,
                                            &mut state.confirmed,
                                            "This email is bound to my main account",
                                            "An unbound email makes Yostar create a new level-1 account, which the import rejects.",
                                        );
                                    });
                                });

                            ui.add_space(10.0);
                            let can_sync =
                                !busy && email_valid && state.code.len() >= 4 && state.confirmed;
                            ui.add_enabled_ui(can_sync, |ui| {
                                let lbl = if state.busy_label == Some("syncing") {
                                    "Syncing account…"
                                } else {
                                    "Log in and sync"
                                };
                                if neu_button(ui, p, lbl, true, inner_w, 42.0).clicked() {
                                    let email = state.email.trim().to_string();
                                    let code = state.code.clone();
                                    let server = state.server;
                                    let (tx, rx) = mpsc::channel();
                                    state.rx = Some(rx);
                                    state.busy_label = Some("syncing");
                                    std::thread::spawn(move || {
                                        let result = fetch_account_with_code(&email, &code, server)
                                            .map(Box::new)
                                            .map_err(|e| e.to_string());
                                        let _ = tx.send(WorkerMsg::Synced { result, server });
                                    });
                                }
                            });

                            if let Some((is_err, msg)) = &state.status_banner {
                                let (bg, fg) = if *is_err {
                                    (p.warning_soft, p.danger)
                                } else {
                                    (p.success_soft, p.success)
                                };
                                Frame::new()
                                    .fill(bg)
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.set_width((inner_w - 24.0).max(180.0));
                                        ui.label(RichText::new(msg).color(fg).small());
                                    });
                                ui.add_space(6.0);
                            }

                            ui.add_space(6.0);
                            neu_divider(ui, p);

                            if let Some(saved) = state.saved.clone() {
                                neu_well(p).show(ui, |ui| {
                                    ui.set_width((inner_w - 20.0).max(200.0));
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(semibold_text("Saved credentials", 14.0, p.text));
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · UID {}",
                                                    saved.server.label(),
                                                    saved.token_data.token.uid
                                                ))
                                                .color(p.text_faint)
                                                .small(),
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if secondary_button(ui, p, "Forget").clicked() && !busy {
                                                    if let Some(path) = &state.creds_path {
                                                        clear_credentials(path);
                                                    }
                                                    state.saved = None;
                                                    action = ImportAction::Toast(
                                                        "Saved credentials removed.".to_string(),
                                                    );
                                                }
                                                ui.add_enabled_ui(!busy, |ui| {
                                                    if neu_button(ui, p, "Sync", true, 76.0, 34.0)
                                                        .clicked()
                                                    {
                                                        let (tx, rx) = mpsc::channel();
                                                        state.rx = Some(rx);
                                                        state.busy_label = Some("syncing");
                                                        let tok = saved.token_data.clone();
                                                        let srv = saved.server;
                                                        std::thread::spawn(move || {
                                                            let result =
                                                                fetch_account_with_token(&tok, srv)
                                                                    .map(Box::new)
                                                                    .map_err(|e| e.to_string());
                                                            let _ = tx.send(WorkerMsg::Synced {
                                                                result,
                                                                server: srv,
                                                            });
                                                        });
                                                    }
                                                });
                                            },
                                        );
                                    });
                                });
                            } else {
                                ui.label(
                                    RichText::new(
                                        "After a successful sync you can keep the token locally to skip the email step next time.",
                                    )
                                    .color(p.text_faint)
                                    .small(),
                                );
                            }
                        });
                    },
                );

                ui.add_space(gap);

                // Right column: What to import + Before you start + Summary
                ui.allocate_ui_with_layout(
                    Vec2::new(right_w, 560.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        let inner_rw = (right_w - 48.0).max(220.0);
                        neu_card(p).show(ui, |ui| {
                            ui.set_width(inner_rw);
                            ui.label(semibold_text("What to import", 16.0, p.text));
                            ui.add_space(10.0);
                            neu_switch_row(
                                ui,
                                p,
                                &mut state.options.operators,
                                "Operators",
                                "Levels, promotions, skills, masteries, modules, skins",
                            );
                            ui.add_space(6.0);
                            neu_switch_row(
                                ui,
                                p,
                                &mut state.options.profile,
                                "Profile & supports",
                                "Name, UID, level, onboard date, support line-up",
                            );
                            ui.add_space(6.0);
                            neu_switch_row(
                                ui,
                                p,
                                &mut state.options.depot,
                                "Depot",
                                "Material stock and LMD",
                            );
                            ui.add_space(6.0);
                            neu_switch_row(
                                ui,
                                p,
                                &mut state.options.apply_potentials,
                                "Apply unused tokens",
                                "Counts spare potential tokens as potentials",
                            );
                            neu_divider(ui, p);
                            neu_switch_row(
                                ui,
                                p,
                                &mut state.remember,
                                "Keep the token locally for later syncs",
                                "",
                            );
                            ui.add_space(6.0);
                            neu_switch_row(
                                ui,
                                p,
                                &mut state.prune_goals,
                                "Remove planner goals the imported roster already finished",
                                "",
                            );
                        });

                        ui.add_space(16.0);
                        neu_card(p).show(ui, |ui| {
                            ui.set_width(inner_rw);
                            ui.label(semibold_text("Before you start", 16.0, p.text));
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    "Importing replaces the operators it finds; favourites are kept, and your planner goals stay unless they are already complete.",
                                )
                                .color(p.text_faint)
                                .small(),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    "Only EN, JP and KR accounts are supported; CN uses Skland and is not implemented.",
                                )
                                .color(p.text_faint)
                                .small(),
                            );
                        });

                        if let Some(sum) = &state.summary {
                            ui.add_space(16.0);
                            neu_card(p).show(ui, |ui| {
                                ui.set_width(inner_rw);
                                ui.horizontal(|ui| {
                                    badge_pill(ui, "SYNCED", p.success_soft, p.success);
                                    ui.label(semibold_text("Import complete", 15.0, p.text));
                                });
                                ui.add_space(8.0);
                                let tw = stat_tile_width(inner_rw, 2, 12.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::splat(12.0);
                                    stat_tile(
                                        ui,
                                        p,
                                        "Operators",
                                        &sum.operators.to_string(),
                                        None,
                                        tw,
                                    );
                                    stat_tile(ui, p, "Elite 2", &sum.e2.to_string(), None, tw);
                                    stat_tile(
                                        ui,
                                        p,
                                        "Max Pot",
                                        &sum.max_potential.to_string(),
                                        None,
                                        tw,
                                    );
                                    stat_tile(
                                        ui,
                                        p,
                                        "Depot Items",
                                        &sum.depot_items.to_string(),
                                        None,
                                        tw,
                                    );
                                });
                            });
                        }
                    },
                );
            });

            // Depot from screenshots (OCR) card
            ui.add_space(16.0);
            neu_card(p).show(ui, |ui| {
                let inner_fw = (full_w - 48.0).max(200.0);
                ui.set_width(inner_fw);
                ui.horizontal(|ui| {
                    ui.label(semibold_text("Depot from screenshots", 16.0, p.text));
                    badge_pill(ui, "OCR", p.bg_sunken, p.text_soft);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, p, "Choose screenshots…").clicked()
                            && let Some(files) = rfd::FileDialog::new()
                                .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                                .pick_files()
                        {
                            for f in files {
                                if state.ocr_files.len() >= MAX_SCREENSHOTS {
                                    break;
                                }
                                if !state.ocr_files.contains(&f) {
                                    state.ocr_files.push(f);
                                }
                            }
                            state.ocr_result = None;
                            state.ocr_applied = false;
                        }
                    });
                });

                if discover_ocr_script().is_none() {
                    ui.label(
                        RichText::new(
                            "Local OCR uses server/depotOcr.mjs + Node.js when running inside the ZOOTArknights workspace.",
                        )
                        .color(p.text_faint)
                        .small(),
                    );
                } else {
                    ui.label(
                        RichText::new(format!(
                            "Select up to {MAX_SCREENSHOTS} full-screen depot screenshots ({}/{} selected). Runs locally via @arkntools/depot-recognition.",
                            state.ocr_files.len(),
                            MAX_SCREENSHOTS
                        ))
                        .color(p.text_faint)
                        .small(),
                    );
                }

                if !state.ocr_files.is_empty() {
                    ui.add_space(6.0);
                    neu_well(p).show(ui, |ui| {
                        let mut remove_idx = None;
                        for (idx, path) in state.ocr_files.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let name = path
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("screenshot");
                                ui.label(RichText::new(name).small());
                                if icon_close_button(ui, p, "Remove screenshot").clicked() {
                                    remove_idx = Some(idx);
                                }
                            });
                        }
                        if let Some(i) = remove_idx {
                            state.ocr_files.remove(i);
                            state.ocr_result = None;
                            state.ocr_applied = false;
                        }
                    });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!state.ocr_busy, |ui| {
                            let lbl = if state.ocr_busy {
                                "Reading screenshots…".to_string()
                            } else {
                                format!(
                                    "Read {} screenshot{}",
                                    state.ocr_files.len(),
                                    if state.ocr_files.len() == 1 { "" } else { "s" }
                                )
                            };
                            if neu_button(ui, p, lbl, true, 160.0, 36.0).clicked() {
                                let files = state.ocr_files.clone();
                                let (tx, rx) = mpsc::channel();
                                state.ocr_rx = Some(rx);
                                state.ocr_busy = true;
                                state.ocr_applied = false;
                                std::thread::spawn(move || {
                                    let res = recognize_depot_screenshots(&files)
                                        .map_err(|e| e.to_string());
                                    let _ = tx.send(WorkerMsg::OcrDone(res));
                                });
                            }
                        });
                        if secondary_button(ui, p, "Clear").clicked() && !state.ocr_busy {
                            state.ocr_files.clear();
                            state.ocr_result = None;
                            state.ocr_applied = false;
                        }
                    });
                }

                if let Some(res) = &state.ocr_result {
                    ui.add_space(8.0);
                    neu_well(p).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                            for (id, count) in res {
                                let item = data.item_map.get(id);
                                let name = item.map(|i| i.name.as_str()).unwrap_or(id);
                                let qty = format!("×{}", format_number(*count));
                                item_qty_pill(
                                    ui,
                                    item.map(|i| i.icon_id.as_str()),
                                    item.map(|i| i.tier).unwrap_or(1),
                                    images,
                                    p,
                                    p.surface_raised,
                                    name,
                                    &qty,
                                    p.text,
                                );
                            }
                        });
                        if !res.is_empty() {
                            ui.add_space(6.0);
                            ui.add_enabled_ui(!state.ocr_applied, |ui| {
                                let lbl = if state.ocr_applied {
                                    "Applied ✓".to_string()
                                } else {
                                    format!("Apply {} to depot", res.len())
                                };
                                if neu_button(ui, p, lbl, true, 150.0, 34.0).clicked() {
                                    for (id, &qty) in res {
                                        app_state.depot.insert(id.clone(), qty);
                                    }
                                    state.ocr_applied = true;
                                    action = ImportAction::Mutated(format!(
                                        "Applied {} materials from OCR to depot.",
                                        res.len()
                                    ));
                                }
                            });
                        }
                    });
                }
            });

            // Collapsible "How it works"
            ui.add_space(16.0);
            neu_card(p).show(ui, |ui| {
                ui.set_width((full_w - 48.0).max(200.0));
                if chevron_button(ui, p, state.show_how_it_works, "How it works").clicked() {
                    state.show_how_it_works = !state.show_how_it_works;
                }
                if state.show_how_it_works {
                    ui.add_space(10.0);
                    neu_well(p).show(ui, |ui| {
                        ui.label(
                            RichText::new(
                                "1. ZOOT asks Yostar to email a verification code to your bound address.\n2. The code is exchanged for a Yostar token, then a u8 token and a game login secret.\n3. The client calls /account/syncData directly and maps the response into your save.\n4. Depot screenshots are read locally by @arkntools/depot-recognition; nothing is uploaded.",
                            )
                            .color(p.text_soft)
                            .small(),
                        );
                    });
                }
            });
        });

    action
}
