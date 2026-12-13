use crate::cloud_sync::{CloudController, CloudStatus};
use crate::image_cache::{ImageCache, avatar_url};
use crate::theme::{
    Palette, ThemeMode, badge_pill, compact_button, danger_button, field_label, neu_button,
    neu_card, neu_divider, neu_input, neu_switch_row, neu_well, primary_button, progress_bar,
    rarity_color, secondary_button, seg_pill, semibold_text,
};
use crate::updater_ui::{
    CURRENT_VERSION, UpdateController, UpdateStatus, format_bytes, format_download_progress,
};
use crate::views::roster::paint_portrait;
use eframe::egui::{self, Margin, RichText, Vec2};
use std::path::Path;
use zoot_core::cloud::OAuthProvider;
use zoot_core::constants::SERVERS;
use zoot_core::storage::{backup_path_for, create_default_state};
use zoot_core::types::{AppState, GameData, Server, SupportSlot};

#[derive(Default)]
pub struct ProfileViewState {
    pub reset_armed: bool,
    pub oauth_redirect_input: String,
}

pub enum ProfileAction {
    None,
    Mutated,
    ImportJson,
    ExportJson,
    CopySaveJson,
    CopyProfileText,
    OpenSaveFolder,
    ChangeSaveFile,
    ResetSaveLocation,
    RestoreBackup,
    ResetAll,
    CloudSignIn(OAuthProvider),
    CloudCancelSignIn,
    CloudReopenBrowser,
    CloudCompleteManual(String),
    CloudSyncNow,
    CloudSignOut,
    CheckUpdates,
    OpenUpdateModal,
    ToggleAutoUpdates(bool),
}

#[allow(clippy::too_many_arguments)]
pub fn show_profile(
    ui: &mut egui::Ui,
    view_state: &mut ProfileViewState,
    app_state: &mut AppState,
    data: &GameData,
    images: &mut ImageCache,
    cloud: &CloudController,
    updater: &UpdateController,
    auto_check_updates: bool,
    save_path: Option<&Path>,
    has_custom_save_path: bool,
    p: Palette,
    mode: ThemeMode,
) -> ProfileAction {
    let mut action = ProfileAction::None;
    let full_w = ui.available_width();

    egui::ScrollArea::vertical()
        .id_salt("profile_scroll")
        .auto_shrink([false, false])
        .max_width(full_w)
        .show(ui, |ui| {
            ui.set_width(full_w);
            let inner_w = (full_w - 48.0).max(260.0);

            // 1. Cloud Sync Card (mirrors CloudCard.tsx)
            neu_card(p).show(ui, |ui| {
                ui.set_width(inner_w);
                ui.horizontal(|ui| {
                    ui.label(semibold_text("Cloud save", 16.0, p.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (bg, fg) = match cloud.status {
                            CloudStatus::Synced => (p.success_soft, p.success),
                            CloudStatus::Conflict | CloudStatus::Error => (p.warning_soft, p.warning),
                            CloudStatus::SigningIn | CloudStatus::Syncing => {
                                (p.accent_soft, p.accent_text)
                            }
                            _ => (p.bg_sunken, p.text_soft),
                        };
                        badge_pill(ui, cloud.status.label(), bg, fg);
                    });
                });
                ui.add_space(4.0);

                if !cloud.is_enabled() {
                    ui.label(
                        RichText::new(
                            "Cloud sync is not configured. Set VITE_SUPABASE_URL and VITE_SUPABASE_ANON_KEY in .env.local to enable Google & Discord sync.",
                        )
                        .color(p.text_faint)
                        .small(),
                    );
                } else if let Some(sess) = &cloud.session {
                    ui.horizontal(|ui| {
                        let av_tex = sess
                            .user
                            .avatar
                            .as_deref()
                            .and_then(|url| images.get(url))
                            .map(|t| t.id());
                        if let Some(tid) = av_tex {
                            let (ar, _) =
                                ui.allocate_exact_size(Vec2::splat(38.0), egui::Sense::hover());
                            ui.painter().image(
                                tid,
                                ar,
                                egui::Rect::from_min_max(
                                    egui::Pos2::ZERO,
                                    egui::Pos2::new(1.0, 1.0),
                                ),
                                egui::Color32::WHITE,
                            );
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let display = sess
                                .user
                                .name
                                .as_deref()
                                .or(sess.user.email.as_deref())
                                .unwrap_or("Signed in");
                            ui.label(semibold_text(display, 14.0, p.text));
                            if let (Some(_), Some(email)) = (&sess.user.name, &sess.user.email) {
                                ui.label(RichText::new(email).color(p.text_faint).small());
                            }
                            if let Some(t) = cloud.last_synced {
                                let secs = t.elapsed().as_secs();
                                let msg = if secs < 5 {
                                    "Synced just now".to_string()
                                } else if secs < 60 {
                                    format!("Synced {secs}s ago")
                                } else {
                                    format!("Synced {}m ago", secs / 60)
                                };
                                ui.label(RichText::new(msg).color(p.text_soft).small());
                            }
                        });
                    });
                    ui.add_space(6.0);
                    let busy = matches!(cloud.status, CloudStatus::Syncing | CloudStatus::SigningIn);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!busy, |ui| {
                            if neu_button(ui, p, "Sync now", false, 96.0, 34.0).clicked() {
                                action = ProfileAction::CloudSyncNow;
                            }
                        });
                        if secondary_button(ui, p, "Sign out").clicked() {
                            action = ProfileAction::CloudSignOut;
                        }
                    });
                } else {
                    ui.label(
                        RichText::new(
                            "Sign in to keep your save synced across web and desktop. Without signing in, your save stays local.",
                        )
                        .color(p.text_faint)
                        .small(),
                    );
                    ui.add_space(6.0);
                    let signing_in = matches!(cloud.status, CloudStatus::SigningIn);
                    ui.add_enabled_ui(!signing_in, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if primary_button(ui, p, "Continue with Discord").clicked() {
                                action = ProfileAction::CloudSignIn(OAuthProvider::Discord);
                            }
                            if neu_button(ui, p, "Continue with Google", false, 168.0, 36.0)
                                .clicked()
                            {
                                action = ProfileAction::CloudSignIn(OAuthProvider::Google);
                            }
                        });
                    });
                    if let Some(hint) = &cloud.oauth_hint {
                        ui.add_space(4.0);
                        ui.label(RichText::new(hint).color(p.accent_text).small());
                    }
                    if signing_in {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if neu_button(ui, p, "Cancel", false, 88.0, 32.0).clicked() {
                                action = ProfileAction::CloudCancelSignIn;
                            }
                            if neu_button(ui, p, "Open browser again", false, 152.0, 32.0).clicked()
                            {
                                action = ProfileAction::CloudReopenBrowser;
                            }
                        });
                        ui.add_space(6.0);
                        neu_well(p).show(ui, |ui| {
                            ui.label(
                                RichText::new(
                                    "Did the browser redirect to the web site instead of returning here? Paste the final URL (or code) from the browser address bar:",
                                )
                                .color(p.text_faint)
                                .small(),
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let input_w = (ui.available_width() - 144.0).max(140.0);
                                let resp = neu_input(
                                    ui,
                                    p,
                                    &mut view_state.oauth_redirect_input,
                                    "https://…?code=… or auth code",
                                    input_w,
                                    false,
                                    true,
                                );
                                let can_submit = !view_state.oauth_redirect_input.trim().is_empty();
                                let enter =
                                    can_submit && resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                let clicked = ui
                                    .add_enabled_ui(can_submit, |ui| {
                                        neu_button(ui, p, "Complete sign-in", false, 134.0, 34.0)
                                    })
                                    .inner
                                    .clicked();
                                if enter || clicked {
                                    action = ProfileAction::CloudCompleteManual(
                                        view_state.oauth_redirect_input.clone(),
                                    );
                                }
                            });
                        });
                    }
                }
            });

            ui.add_space(16.0);

            // 2. Doctor Card
            neu_card(p).show(ui, |ui| {
                ui.set_width(inner_w);
                ui.horizontal(|ui| {
                    let asst_id = app_state.profile.assistant.as_deref();
                    let asst_op = asst_id.and_then(|id| data.operator_map.get(id));
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::splat(74.0), egui::Sense::hover());
                    if let Some(op_data) = asst_op {
                        let saved = app_state.roster.get(&op_data.id);
                        let owned = saved.is_some_and(|s| s.potential > 0);
                        let url = avatar_url(
                            &op_data.id,
                            if owned {
                                saved.map(|s| s.elite).unwrap_or(0)
                            } else {
                                0
                            },
                            if owned {
                                saved.and_then(|s| s.skin.as_deref())
                            } else {
                                None
                            },
                        );
                        paint_portrait(
                            ui,
                            rect,
                            images.get(&url),
                            &op_data.name,
                            true,
                            rarity_color(op_data.rarity, mode),
                            p,
                        );
                    } else {
                        paint_portrait(ui, rect, None, "DR", true, p.accent, p);
                    }

                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            let doc_name = if app_state.profile.name.is_empty() {
                                "Doctor"
                            } else {
                                app_state.profile.name.as_str()
                            };
                            ui.heading(doc_name);
                            badge_pill(
                                ui,
                                format!(
                                    "{} · Lv {}",
                                    app_state.profile.server.as_str(),
                                    app_state.profile.level
                                ),
                                p.accent_soft,
                                p.accent_text,
                            );
                        });
                        if !app_state.profile.uid.is_empty() {
                            ui.label(
                                RichText::new(format!("#{}", app_state.profile.uid))
                                    .color(p.text_soft),
                            );
                        }
                        if !app_state.profile.onboard.is_empty() {
                            ui.label(
                                RichText::new(format!("Onboard {}", app_state.profile.onboard))
                                    .color(p.text_faint)
                                    .small(),
                            );
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, p, "Copy profile").clicked() {
                            action = ProfileAction::CopyProfileText;
                        }
                        ui.label(semibold_text(
                            format!("LV{}", app_state.profile.level),
                            28.0,
                            p.text_faint,
                        ));
                    });
                });

                neu_divider(ui, p);

                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        field_label(ui, p, "Doctor Name");
                        if neu_input(
                            ui,
                            p,
                            &mut app_state.profile.name,
                            "Doctor",
                            200.0,
                            false,
                            true,
                        )
                        .changed()
                        {
                            action = ProfileAction::Mutated;
                        }
                    });
                    ui.vertical(|ui| {
                        field_label(ui, p, "UID");
                        if neu_input(
                            ui,
                            p,
                            &mut app_state.profile.uid,
                            "00000000",
                            160.0,
                            false,
                            true,
                        )
                        .changed()
                        {
                            action = ProfileAction::Mutated;
                        }
                    });
                    ui.vertical(|ui| {
                        field_label(ui, p, "Onboard Date");
                        if neu_input(
                            ui,
                            p,
                            &mut app_state.profile.onboard,
                            "YYYY-MM-DD",
                            150.0,
                            false,
                            true,
                        )
                        .changed()
                        {
                            action = ProfileAction::Mutated;
                        }
                    });
                });

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Server:");
                    neu_well(p).inner_margin(Margin::same(4)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for code in SERVERS {
                                if let Some(srv) = Server::from_code(code)
                                    && seg_pill(ui, p, app_state.profile.server == srv, code)
                                        .clicked()
                                {
                                    app_state.profile.server = srv;
                                    action = ProfileAction::Mutated;
                                }
                            }
                        });
                    });

                    ui.label("Doctor Level:");
                    if compact_button(ui, p, "-").clicked() && app_state.profile.level > 1 {
                        app_state.profile.level -= 1;
                        action = ProfileAction::Mutated;
                    }
                    if ui
                        .add(egui::DragValue::new(&mut app_state.profile.level).range(1..=120))
                        .changed()
                    {
                        action = ProfileAction::Mutated;
                    }
                    if compact_button(ui, p, "+").clicked() && app_state.profile.level < 120 {
                        app_state.profile.level += 1;
                        action = ProfileAction::Mutated;
                    }
                });

                ui.add_space(6.0);
                let assistant_name = app_state
                    .profile
                    .assistant
                    .as_deref()
                    .and_then(|id| data.operator_map.get(id))
                    .map(|o| o.name.as_str())
                    .unwrap_or("None");
                ui.horizontal(|ui| {
                    ui.label("Assistant:");
                    egui::ComboBox::from_id_salt("profile_assistant")
                        .width(200.0)
                        .truncate()
                        .selected_text(assistant_name)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(app_state.profile.assistant.is_none(), "None")
                                .clicked()
                            {
                                app_state.profile.assistant = None;
                                action = ProfileAction::Mutated;
                            }
                            for op in &data.operators {
                                let sel =
                                    app_state.profile.assistant.as_deref() == Some(op.id.as_str());
                                if ui.selectable_label(sel, &op.name).clicked() {
                                    app_state.profile.assistant = Some(op.id.clone());
                                    action = ProfileAction::Mutated;
                                }
                            }
                        });
                });

                ui.add_space(8.0);
                ui.label(semibold_text("Support line-up", 14.5, p.text));
                while app_state.profile.supports.len() < 3 {
                    app_state.profile.supports.push(None);
                }
                for (slot_idx, slot_opt) in app_state.profile.supports.iter_mut().enumerate().take(3)
                {
                    let cur = slot_opt.clone();
                    let cur_op = cur.as_ref().and_then(|s| data.operator_map.get(&s.op_id));
                    let cur_name = cur_op.map(|o| o.name.as_str()).unwrap_or("Empty");

                    ui.horizontal_wrapped(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
                        if let Some(op_data) = cur_op {
                            let url = avatar_url(&op_data.id, 2, None);
                            paint_portrait(
                                ui,
                                rect,
                                images.get(&url),
                                &op_data.name,
                                true,
                                rarity_color(op_data.rarity, mode),
                                p,
                            );
                        } else {
                            paint_portrait(ui, rect, None, "-", false, p.line, p);
                        }

                        ui.label(format!("Slot {}:", slot_idx + 1));
                        egui::ComboBox::from_id_salt(("support_slot", slot_idx))
                            .width(185.0)
                            .truncate()
                            .selected_text(cur_name)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(cur.is_none(), "Empty").clicked() {
                                    *slot_opt = None;
                                    action = ProfileAction::Mutated;
                                }
                                for op in &data.operators {
                                    let sel = cur.as_ref().is_some_and(|s| s.op_id == op.id);
                                    if ui.selectable_label(sel, &op.name).clicked() {
                                        *slot_opt = Some(SupportSlot {
                                            op_id: op.id.clone(),
                                            skill: 1,
                                            module: 0,
                                        });
                                        action = ProfileAction::Mutated;
                                    }
                                }
                            });

                        if let Some(slot) = slot_opt {
                            let skill_count = cur_op
                                .map(|o| o.skill_data.len().clamp(1, 3) as i32)
                                .unwrap_or(3);
                            ui.label("Skill:");
                            neu_well(p).inner_margin(Margin::same(4)).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    for sk in 1..=skill_count {
                                        if seg_pill(ui, p, slot.skill == sk, format!("S{sk}"))
                                            .clicked()
                                        {
                                            slot.skill = sk;
                                            action = ProfileAction::Mutated;
                                        }
                                    }
                                });
                            });

                            if let Some(op_data) = cur_op
                                && !op_data.module_data.is_empty()
                            {
                                ui.label("Module:");
                                neu_well(p).inner_margin(Margin::same(4)).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        if seg_pill(ui, p, slot.module == 0, "None").clicked() {
                                            slot.module = 0;
                                            action = ProfileAction::Mutated;
                                        }
                                        for (m_idx, m) in op_data.module_data.iter().enumerate() {
                                            let m_num = (m_idx + 1) as i32;
                                            if seg_pill(
                                                ui,
                                                p,
                                                slot.module == m_num,
                                                &m.type_name,
                                            )
                                            .clicked()
                                            {
                                                slot.module = m_num;
                                                action = ProfileAction::Mutated;
                                            }
                                        }
                                    });
                                });
                            }
                        }
                    });
                }
            });

            ui.add_space(12.0);

            // 3. Local Save Persistence & Portability Card
            neu_card(p).show(ui, |ui| {
                ui.set_width(inner_w);
                ui.label(semibold_text(
                    "Local Save, Backups & Web Compatibility",
                    16.0,
                    p.text,
                ));
                ui.label(
                    RichText::new(
                        "Saves are written atomically with a rolling .backup.json and use the exact `zoot.state.v1` JSON schema from the web app. You can also drag-and-drop a save .json file onto the window.",
                    )
                    .color(p.text_soft)
                    .small(),
                );
                if let Some(path) = save_path {
                    let has_backup = backup_path_for(path).is_file();
                    neu_well(p).show(ui, |ui| {
                        ui.set_width((inner_w - 20.0).max(200.0));
                        ui.label(
                            RichText::new(format!("Active save: {}", path.display()))
                                .color(p.text_soft)
                                .small(),
                        );
                        if has_backup {
                            ui.label(
                                RichText::new("Automatic rolling backup is available.")
                                    .color(p.success)
                                    .small(),
                            );
                        }
                    });
                }

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, p, "Import Save JSON…").clicked() {
                        action = ProfileAction::ImportJson;
                    }
                    if secondary_button(ui, p, "Export Save JSON…").clicked() {
                        action = ProfileAction::ExportJson;
                    }
                    if secondary_button(ui, p, "Copy Save JSON").clicked() {
                        action = ProfileAction::CopySaveJson;
                    }
                    if secondary_button(ui, p, "Open Save Folder").clicked() {
                        action = ProfileAction::OpenSaveFolder;
                    }
                    if secondary_button(ui, p, "Change Save File…").clicked() {
                        action = ProfileAction::ChangeSaveFile;
                    }
                    if has_custom_save_path && secondary_button(ui, p, "Use Default Location").clicked() {
                        action = ProfileAction::ResetSaveLocation;
                    }
                    if save_path.is_some_and(|sp| backup_path_for(sp).is_file())
                        && secondary_button(ui, p, "Restore Backup").clicked()
                    {
                        action = ProfileAction::RestoreBackup;
                    }
                    let reset_lbl = if view_state.reset_armed {
                        "Click again to confirm reset"
                    } else {
                        "Reset Local Save"
                    };
                    if danger_button(ui, p, reset_lbl).clicked() {
                        if view_state.reset_armed {
                            *app_state = create_default_state();
                            view_state.reset_armed = false;
                            action = ProfileAction::ResetAll;
                        } else {
                            view_state.reset_armed = true;
                        }
                    }
                });
            });

            ui.add_space(12.0);

            // 4. App Updates Card (GitHub Releases in-app updater)
            neu_card(p).show(ui, |ui| {
                ui.set_width(inner_w);
                ui.horizontal(|ui| {
                    ui.label(semibold_text("App Updates", 16.0, p.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (bg, fg) = if updater.is_checking {
                            (p.accent_soft, p.accent_text)
                        } else {
                            match &updater.status {
                                UpdateStatus::UpToDate => (p.success_soft, p.success),
                                UpdateStatus::Available(_)
                                | UpdateStatus::Downloading { .. }
                                | UpdateStatus::Installing(_) => (p.accent_soft, p.accent_text),
                                UpdateStatus::Error(_) => (p.warning_soft, p.warning),
                                UpdateStatus::Idle => (p.bg_sunken, p.text_soft),
                            }
                        };
                        badge_pill(ui, updater.badge_label(), bg, fg);
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "Installed v{CURRENT_VERSION} · {}",
                        updater.target.description()
                    ))
                    .color(p.text_soft)
                    .small(),
                );
                ui.add_space(6.0);

                match &updater.status {
                    UpdateStatus::Available(info) => {
                        let can_install = info.can_auto_install(&updater.target);
                        neu_well(p).show(ui, |ui| {
                            ui.set_width((inner_w - 20.0).max(200.0));
                            let heading = if can_install {
                                format!("ZOOT v{} is ready to install", info.latest_version)
                            } else {
                                format!("ZOOT v{} is available on GitHub", info.latest_version)
                            };
                            ui.label(semibold_text(heading, 14.0, p.accent_text));
                            if let Some(asset) = &info.asset {
                                let sha_note = if asset.sha256.is_some() {
                                    ""
                                } else {
                                    " · missing SHA-256 digest"
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "{} ({}){sha_note}",
                                        asset.name,
                                        format_bytes(asset.size)
                                    ))
                                    .color(p.text_soft)
                                    .small(),
                                );
                            } else {
                                ui.label(
                                    RichText::new(
                                        "No auto-update package matches this installation type.",
                                    )
                                    .color(p.text_soft)
                                    .small(),
                                );
                            }
                        });
                        ui.add_space(6.0);
                    }
                    UpdateStatus::Downloading {
                        info,
                        downloaded,
                        total,
                    } => {
                        let (frac, lbl) =
                            format_download_progress(&info.latest_version, *downloaded, *total);
                        progress_bar(ui, p, frac, lbl, None);
                        ui.add_space(6.0);
                    }
                    UpdateStatus::Error(err) => {
                        ui.label(RichText::new(err).color(p.warning).small());
                        ui.add_space(4.0);
                    }
                    _ => {}
                }

                if let Some(err) = &updater.check_error
                    && !matches!(updater.status, UpdateStatus::Error(_))
                {
                    ui.label(RichText::new(err).color(p.warning).small());
                    ui.add_space(4.0);
                }

                let mut auto_chk = auto_check_updates;
                if neu_switch_row(
                    ui,
                    p,
                    &mut auto_chk,
                    "Check for updates on startup",
                    "Checks GitHub Releases automatically without interrupting your session.",
                )
                .changed()
                {
                    action = ProfileAction::ToggleAutoUpdates(auto_chk);
                }

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let busy = updater.is_busy();
                    ui.add_enabled_ui(!busy, |ui| {
                        if secondary_button(ui, p, "Check for Updates").clicked() {
                            action = ProfileAction::CheckUpdates;
                        }
                    });
                    if let UpdateStatus::Available(info) = &updater.status {
                        let btn_label = if info.can_auto_install(&updater.target) {
                            format!("Install v{}…", info.latest_version)
                        } else {
                            format!("View v{}…", info.latest_version)
                        };
                        if primary_button(ui, p, btn_label).clicked() {
                            action = ProfileAction::OpenUpdateModal;
                        }
                    }
                });
            });
        });

    action
}
