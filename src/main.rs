#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod app;
mod askpass;
mod avatar;
mod git;
mod graph;
mod i18n;
mod instance;
mod launch;
mod scan;
mod settings;
mod update;
mod worker;

use eframe::egui;

fn main() -> eframe::Result {
    if let Some(code) = askpass::helper() {
        std::process::exit(code);
    }
    if instance::hand_over() {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GitMe")
            .with_app_id("gitme")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([760.0, 420.0])
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).unwrap_or_default()),
        ..Default::default()
    };
    eframe::run_native("GitMe", options, Box::new(|cc| Ok(Box::new(app::GitMe::new(cc)))))
}
