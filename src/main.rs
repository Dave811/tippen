#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod claude;
mod corpus;
mod input;
mod keymap;
mod model;
mod session;
mod storage;
mod stream;
mod textgen;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tippen – 10-Finger-Trainer")
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([1024.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native("Tippen", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
