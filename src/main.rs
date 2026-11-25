//! SKEMZ : schémas techniques sur un tableau blanc local, sans compte, sans réseau.
//! Les fichiers .board sont du JSON lisible, stockés où tu veux.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod board;
mod export;
mod fiche;
mod files;
mod fonts;
mod images;
mod layout;
mod mcp;
mod library;
mod lists;
mod ouverture;
mod rapport;
mod route;
mod table;
mod text;

fn main() -> eframe::Result {
    // Un fichier peut être passé en argument : `skemz mon-plan.board`
    let open = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    // `skemz mcp` : serveur pour agents (Claude Desktop…), sans fenêtre.
    if open.as_deref() == Some(std::path::Path::new("mcp")) {
        // Les arguments suivants (facultatifs) sont les seuls dossiers où
        // l'agent peut lire et écrire (réglés dans l'extension Claude).
        let roots = std::env::args_os().skip(2).map(std::path::PathBuf::from).collect();
        mcp::run(roots);
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SKEMZ")
            // Icône de la fenêtre (Linux, Windows, et Mac hors du paquet .app).
            .with_icon(std::sync::Arc::new(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon/icon-256.png")).expect("icône valide"),
            ))
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([640.0, 400.0]),
        ..Default::default()
    };
    // macOS : « Ouvrir avec » et double-clic dans le Finder.
    ouverture::install();
    eframe::run_native("SKEMZ", options, Box::new(move |cc| Ok(Box::new(app::SkemzApp::new(cc, open)))))
}
