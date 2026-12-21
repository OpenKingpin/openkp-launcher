#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod updater;

use app::LauncherApp;
use eframe::egui::{self, IconData};

fn load_window_icon() -> Option<IconData> {
    let bytes = include_bytes!("../assets/openkp.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(IconData {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    })
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([540.0, 385.0])
        .with_min_inner_size([480.0, 360.0])
        .with_resizable(true);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "OpenKP Launcher",
        options,
        Box::new(|cc| Ok(Box::new(LauncherApp::new(cc)))),
    )
}
