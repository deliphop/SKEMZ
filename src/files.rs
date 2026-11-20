//! Accès disque : boîtes de dialogue, écriture atomique, fichier de récupération.
//! Tout reste sur la machine. Aucun accès réseau.

use crate::board::Board;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const EXTENSION: &str = "board";

// Boîtes de dialogue du système : AppKit (macOS), Windows, et sous Linux le
// « portail » du bureau (GNOME, KDE…) avec repli sur zenity.
//
// Pour les tests automatisés uniquement : avec SKEMZ_SANS_DIALOGUE=1, pas de
// dialogue, des fichiers fixes dans le dossier personnel.

fn without_dialogs() -> bool {
    std::env::var_os("SKEMZ_SANS_DIALOGUE").is_some()
}

/// Sous Linux, un dialogue a-t-il une chance de s'ouvrir ? (portail joignable
/// par D-Bus, ou zenity installé). Sinon, l'interface l'explique au lieu de
/// ne rien faire.
pub fn dialogs_available() -> bool {
    if without_dialogs() || !cfg!(target_os = "linux") {
        return true;
    }
    let has_bus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some()
        || std::env::var_os("XDG_RUNTIME_DIR").is_some_and(|d| Path::new(&d).join("bus").exists());
    let has_zenity = std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("zenity").is_file()));
    has_bus || has_zenity
}

/// Dialogue « Ouvrir ».
pub fn pick_open() -> Option<PathBuf> {
    if without_dialogs() {
        let p = home().join(format!("skemz.{EXTENSION}"));
        return p.exists().then_some(p);
    }
    rfd::FileDialog::new().add_filter("Schéma SKEMZ", &[EXTENSION]).pick_file()
}

/// Dialogue « Enregistrer sous ».
pub fn pick_save(current: Option<&Path>) -> Option<PathBuf> {
    if without_dialogs() {
        return Some(current.map(Path::to_path_buf).unwrap_or_else(|| home().join(format!("skemz.{EXTENSION}"))));
    }
    let mut d = rfd::FileDialog::new().add_filter("Schéma SKEMZ", &[EXTENSION]);
    match current {
        Some(p) => {
            if let Some(dir) = p.parent() {
                d = d.set_directory(dir);
            }
            if let Some(name) = p.file_name() {
                d = d.set_file_name(name.to_string_lossy());
            }
        }
        None => d = d.set_file_name(format!("Sans titre.{EXTENSION}")),
    }
    d.save_file().map(with_extension)
}

/// Dialogue « Importer une image ».
pub fn pick_image() -> Option<PathBuf> {
    if without_dialogs() {
        return ["png", "svg", "jpg"].iter().map(|e| home().join(format!("logo.{e}"))).find(|p| p.exists());
    }
    rfd::FileDialog::new().add_filter("Image", &crate::images::EXTENSIONS).pick_file()
}

/// Dialogue « Enregistrer le PDF ».
pub fn pick_save_pdf(name: &str, dir: Option<&Path>) -> Option<PathBuf> {
    if without_dialogs() {
        return Some(home().join(name));
    }
    let mut d = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(name);
    if let Some(dir) = dir {
        d = d.set_directory(dir);
    }
    d.save_file().map(|p| if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) { p } else { p.with_extension("pdf") })
}

/// Dialogue « Ajouter des images » (plusieurs à la fois).
pub fn pick_images() -> Vec<PathBuf> {
    if without_dialogs() {
        return pick_image().into_iter().collect();
    }
    rfd::FileDialog::new().add_filter("Image", &crate::images::EXTENSIONS).pick_files().unwrap_or_default()
}

/// Dialogue « Choisir un dossier ».
pub fn pick_folder(start: Option<&Path>) -> Option<PathBuf> {
    if without_dialogs() {
        return std::env::var_os("SKEMZ_DOSSIER_TEST").map(PathBuf::from);
    }
    let mut d = rfd::FileDialog::new();
    if let Some(s) = start {
        d = d.set_directory(s);
    }
    d.pick_folder()
}

/// Montre un fichier ou un dossier dans le Finder / l'Explorateur / le gestionnaire de fichiers.
pub fn reveal(path: &Path) -> Result<(), String> {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let r = if path.is_file() { Command::new("open").arg("-R").arg(path).spawn() } else { Command::new("open").arg(path).spawn() };
    #[cfg(target_os = "windows")]
    let r = if path.is_file() {
        Command::new("explorer").arg(format!("/select,{}", path.display())).spawn()
    } else {
        Command::new("explorer").arg(path).spawn()
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let r = Command::new("xdg-open").arg(if path.is_file() { path.parent().unwrap_or(path) } else { path }).spawn();
    r.map(|_| ()).map_err(|e| format!("Impossible d'ouvrir le dossier : {e}"))
}

fn with_extension(p: PathBuf) -> PathBuf {
    if p.extension().is_some_and(|e| e == EXTENSION) { p } else { p.with_extension(EXTENSION) }
}

pub(crate) fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Écrit d'abord dans un fichier temporaire puis le renomme :
/// une coupure en plein enregistrement ne corrompt pas le fichier existant.
pub fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("{EXTENSION}.tmp"));
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)
}

/// Comme `write_atomic`, pour un contenu binaire (PDF).
pub fn write_bytes_atomic(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp-skemz");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)
}

pub fn load(path: &Path) -> Result<Board, String> {
    let s = std::fs::read_to_string(path).map_err(|e| format!("Impossible de lire {} : {e}", path.display()))?;
    Board::from_json(&s)
}

// ---------------------------------------------------------------- Récupération

/// État de la session, réécrit régulièrement pour ne rien perdre
/// si l'app est fermée ou plante avant un enregistrement.
#[derive(Serialize, Deserialize)]
pub struct Session {
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub board: Board,
}

/// macOS : ~/Library/Application Support/SKEMZ/session.json
pub fn session_path() -> PathBuf {
    session_dir("SKEMZ", "skemz").join("session.json")
}

/// Emplacement utilisé avant le changement de nom (app « Tableau »).
fn legacy_session_path() -> PathBuf {
    session_dir("Tableau", "tableau").join("session.json")
}

/// Dossier des données de l'app (session, réglages, bibliothèque par défaut).
pub fn app_dir() -> PathBuf {
    session_dir("SKEMZ", "skemz")
}

fn session_dir(name: &str, linux_name: &str) -> PathBuf {
    #[cfg(target_os = "macos")]
    let base = home().join("Library/Application Support").join(name);
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(home).join(name);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let base = home().join(".local/share").join(linux_name);
    let _ = (name, linux_name);
    base
}

pub fn save_session(s: &Session) -> std::io::Result<()> {
    let json = serde_json::to_string(s).map_err(std::io::Error::other)?;
    write_atomic(&session_path(), &json)
}

/// La session de SKEMZ, ou à défaut celle laissée par l'ancienne app
/// « Tableau » : le travail en cours survit au changement de nom.
pub fn load_session() -> Option<Session> {
    [session_path(), legacy_session_path()]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_then_load() {
        let dir = std::env::temp_dir().join(format!("skemz-test-{}", std::process::id()));
        let path = dir.join("essai.board");
        let mut b = Board::default();
        b.add_node(crate::board::Kind::Sticky, egui::Rect::from_min_size(egui::pos2(0., 0.), egui::vec2(1., 1.)), [0; 4]);
        write_atomic(&path, &b.to_json()).unwrap();
        assert_eq!(load(&path).unwrap(), b);
        assert!(!path.with_extension("board.tmp").exists());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn extension_is_enforced() {
        assert_eq!(with_extension(PathBuf::from("/a/b")), PathBuf::from("/a/b.board"));
        assert_eq!(with_extension(PathBuf::from("/a/b.board")), PathBuf::from("/a/b.board"));
    }
}
