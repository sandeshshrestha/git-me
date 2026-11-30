#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod git;
mod graph;
mod launch;
mod scan;
mod settings;
mod worker;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GitMe")
            .with_app_id("gitme")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([760.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native("GitMe", options, Box::new(|cc| Ok(Box::new(app::GitMe::new(cc)))))
}
