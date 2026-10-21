//! Tableau : un tableau blanc local, sans compte, sans réseau.
//! Les fichiers .board sont du JSON lisible, stockés où tu veux.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod board;
mod export;
mod files;
mod fonts;
mod images;
mod layout;
mod lists;
mod route;
mod text;

fn main() -> eframe::Result {
    // Un fichier peut être passé en argument : `tableau mon-plan.board`
    let open = std::env::args_os().nth(1).map(std::path::PathBuf::from);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tableau")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native("Tableau", options, Box::new(move |cc| Ok(Box::new(app::TableauApp::new(cc, open)))))
}
