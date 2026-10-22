//! Accès disque : boîtes de dialogue, écriture atomique, fichier de récupération.
//! Tout reste sur la machine. Aucun accès réseau.

use crate::board::Board;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const EXTENSION: &str = "board";

/// Dialogue "Ouvrir" natif.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn pick_open() -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter("Schéma SKEMZ", &[EXTENSION]).pick_file()
}

/// Dialogue "Enregistrer sous" natif.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn pick_save(current: Option<&Path>) -> Option<PathBuf> {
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
    d.save_file().map(|p| with_extension(p))
}

/// Dialogue « Importer une image ».
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn pick_image() -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter("Image", &crate::images::EXTENSIONS).pick_file()
}

/// Dialogue « Enregistrer le PDF ».
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn pick_save_pdf(name: &str, dir: Option<&Path>) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(name);
    if let Some(dir) = dir {
        d = d.set_directory(dir);
    }
    d.save_file().map(|p| if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) { p } else { p.with_extension("pdf") })
}

// Sous Linux (machine de développement uniquement), pas de dialogue natif :
// on utilise un fichier fixe dans le dossier personnel.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn pick_open() -> Option<PathBuf> {
    let p = home().join(format!("skemz.{EXTENSION}"));
    p.exists().then_some(p)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn pick_image() -> Option<PathBuf> {
    ["png", "svg", "jpg"].iter().map(|e| home().join(format!("logo.{e}"))).find(|p| p.exists())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn pick_save_pdf(name: &str, _dir: Option<&Path>) -> Option<PathBuf> {
    Some(home().join(name))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn pick_save(current: Option<&Path>) -> Option<PathBuf> {
    Some(current.map(Path::to_path_buf).unwrap_or_else(|| home().join(format!("skemz.{EXTENSION}"))))
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
fn with_extension(p: PathBuf) -> PathBuf {
    if p.extension().is_some_and(|e| e == EXTENSION) { p } else { p.with_extension(EXTENSION) }
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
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
