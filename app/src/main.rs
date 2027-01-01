// Hide the console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cookies;
mod online;
mod player;
mod stream;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("LiteTune")
            .with_inner_size([1040.0, 660.0])
            .with_min_inner_size([780.0, 500.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "LiteTune",
        options,
        Box::new(|cc| Ok(Box::new(app::LiteTuneApp::new(cc)))),
    )
}
