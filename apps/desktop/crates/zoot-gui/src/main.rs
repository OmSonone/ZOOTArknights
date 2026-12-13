#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cloud_sync;
mod deep_link;
mod image_cache;
mod theme;
mod updater_ui;
mod views;

use app::ZootApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let initial_deep_link = std::env::args()
        .skip(1)
        .find(|arg| arg.starts_with("zoot://"));

    if deep_link::try_forward_to_existing(initial_deep_link.as_deref()) {
        return Ok(());
    }

    deep_link::register_windows_url_protocol();

    let mut viewport = egui::ViewportBuilder::default()
        .with_decorations(cfg!(target_os = "macos"))
        .with_resizable(true)
        .with_inner_size([1340.0, 860.0])
        .with_min_inner_size([920.0, 620.0])
        .with_title("ZOOT — Zeroth Order Oil Tank");

    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "ZOOT — Zeroth Order Oil Tank",
        options,
        Box::new(move |cc| Ok(Box::new(ZootApp::new(cc, initial_deep_link)))),
    )
}
