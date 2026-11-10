//! Bibliothèque d'images : un simple dossier, dont les sous-dossiers sont
//! les catégories. On peut donc la ranger depuis le Finder, l'envoyer à un
//! collègue, ou la placer sur un disque partagé.

use crate::images;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Symboles génériques fournis au premier lancement : (catégorie, fichier, contenu).
const STARTER: &[(&str, &str, &[u8])] = &[
    ("Caméras", "Caméra PTZ.svg", include_bytes!("../assets/bibliotheque/Caméras/Caméra PTZ.svg")),
    ("Caméras", "Caméra.svg", include_bytes!("../assets/bibliotheque/Caméras/Caméra.svg")),
    ("Caméras", "Caméra NDI.svg", include_bytes!("../assets/bibliotheque/Caméras/Caméra NDI.svg")),
    ("Diffusion", "Mur LED.svg", include_bytes!("../assets/bibliotheque/Diffusion/Mur LED.svg")),
    ("Diffusion", "Prompteur.svg", include_bytes!("../assets/bibliotheque/Diffusion/Prompteur.svg")),
    ("Diffusion", "Vidéoprojecteur.svg", include_bytes!("../assets/bibliotheque/Diffusion/Vidéoprojecteur.svg")),
    ("Diffusion", "Écran.svg", include_bytes!("../assets/bibliotheque/Diffusion/Écran.svg")),
    ("Informatique", "Ordinateur portable.svg", include_bytes!("../assets/bibliotheque/Informatique/Ordinateur portable.svg")),
    ("Informatique", "Ordinateur.svg", include_bytes!("../assets/bibliotheque/Informatique/Ordinateur.svg")),
    ("Informatique", "Routeur.svg", include_bytes!("../assets/bibliotheque/Informatique/Routeur.svg")),
    ("Informatique", "Switch réseau.svg", include_bytes!("../assets/bibliotheque/Informatique/Switch réseau.svg")),
    ("Lumière", "Console lumière.svg", include_bytes!("../assets/bibliotheque/Lumière/Console lumière.svg")),
    ("Lumière", "Projecteur de scène.svg", include_bytes!("../assets/bibliotheque/Lumière/Projecteur de scène.svg")),
    ("Son", "Console son.svg", include_bytes!("../assets/bibliotheque/Son/Console son.svg")),
    ("Son", "Enceinte.svg", include_bytes!("../assets/bibliotheque/Son/Enceinte.svg")),
    ("Son", "Micro.svg", include_bytes!("../assets/bibliotheque/Son/Micro.svg")),
    ("Vidéo", "Convertisseur.svg", include_bytes!("../assets/bibliotheque/Vidéo/Convertisseur.svg")),
    ("Vidéo", "Matrice vidéo.svg", include_bytes!("../assets/bibliotheque/Vidéo/Matrice vidéo.svg")),
    ("Vidéo", "Mélangeur vidéo.svg", include_bytes!("../assets/bibliotheque/Vidéo/Mélangeur vidéo.svg")),
];

/// Symboles apparus après la 0.8 : ils sont ajoutés une fois chez ceux
/// qui avaient déjà une bibliothèque (voir `seed`).
const ADDED_AFTER_08: &[&str] = &["Caméras/Caméra NDI.svg", "Diffusion/Mur LED.svg", "Informatique/Routeur.svg"];

fn starter_key(cat: &str, file: &str) -> String {
    format!("{cat}/{file}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    /// Vide pour une image posée directement dans le dossier.
    pub category: String,
    pub path: PathBuf,
}

/// Liste les images du dossier et de ses sous-dossiers directs.
pub fn scan(dir: &Path) -> Vec<Item> {
    let mut items = Vec::new();
    let mut visit = |folder: &Path, category: &str| {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() && images::has_image_extension(&p) && !is_hidden(&p) {
                let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                items.push(Item { name, category: category.to_owned(), path: p });
            }
        }
    };
    visit(dir, "");
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() && !is_hidden(&p) {
                let cat = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                visit(&p, &cat);
            }
        }
    }
    items.sort_by_key(|a| (a.category.to_lowercase(), a.name.to_lowercase()));
    items
}

fn is_hidden(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))
}

/// Empreinte du contenu du dossier (noms, tailles, dates) : sert à détecter
/// qu'un collègue ou le Finder a changé quelque chose.
pub fn fingerprint(dir: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for it in scan(dir) {
        it.path.hash(&mut h);
        if let Ok(m) = std::fs::metadata(&it.path) {
            m.len().hash(&mut h);
            if let Ok(t) = m.modified() {
                t.hash(&mut h);
            }
        }
    }
    h.finish()
}

/// Au tout premier usage (dossier absent) : crée le dossier et y dépose les
/// symboles de départ. Ne fait rien ensuite, même si on les supprime.
#[cfg(test)]
fn seed_if_new(dir: &Path) -> std::io::Result<bool> {
    if dir.exists() {
        return Ok(false);
    }
    add_starter(dir)?;
    Ok(true)
}

/// Dépose les symboles de départ que cette bibliothèque n'a jamais reçus :
/// tous au premier lancement, puis seulement les nouveaux d'une mise à jour.
/// Un symbole déjà proposé puis supprimé ne revient pas. Renvoie le nombre
/// de fichiers ajoutés.
pub fn seed(app_dir: &Path, dir: &Path) -> std::io::Result<usize> {
    let mut c = load_config(app_dir);
    let mut offered: Vec<String> = match c.proposes.take() {
        Some(v) => v,
        None if dir.exists() => STARTER
            .iter()
            .map(|(cat, f, _)| starter_key(cat, f))
            .filter(|k| !ADDED_AFTER_08.contains(&k.as_str()))
            .collect(),
        None => Vec::new(),
    };
    let mut added = 0;
    let mut changed = false;
    for (cat, file, bytes) in STARTER {
        let key = starter_key(cat, file);
        if offered.contains(&key) {
            continue;
        }
        let folder = dir.join(cat);
        std::fs::create_dir_all(&folder)?;
        let p = folder.join(file);
        if !p.exists() {
            std::fs::write(&p, bytes)?;
            added += 1;
        }
        offered.push(key);
        changed = true;
    }
    if changed || !config_path(app_dir).exists() {
        c.proposes = Some(offered);
        save_config(app_dir, &c)?;
    }
    Ok(added)
}

/// Remet les symboles de départ manquants (sans rien écraser).
/// Renvoie le nombre de fichiers ajoutés.
pub fn add_starter(dir: &Path) -> std::io::Result<usize> {
    let mut added = 0;
    for (cat, file, bytes) in STARTER {
        let folder = dir.join(cat);
        std::fs::create_dir_all(&folder)?;
        let p = folder.join(file);
        if !p.exists() {
            std::fs::write(&p, bytes)?;
            added += 1;
        }
    }
    Ok(added)
}

/// Nom libre dans `folder` : « Caméra.png », sinon « Caméra (2).png »…
fn free_path(folder: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = folder.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|i| folder.join(format!("{stem} ({i}).{ext}")))
        .find(|p| !p.exists())
        .expect("une suite infinie finit par trouver un nom libre")
}

/// Copie des images dans la bibliothèque, sans jamais écraser un fichier.
pub fn add_files(dir: &Path, category: &str, paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let folder = if category.is_empty() { dir.to_path_buf() } else { dir.join(category) };
    std::fs::create_dir_all(&folder).map_err(|e| format!("Dossier inaccessible : {e}"))?;
    let mut out = Vec::new();
    for p in paths {
        if !images::has_image_extension(p) {
            return Err(format!("{} : seules les images PNG, JPEG et SVG sont acceptées", p.display()));
        }
        let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Image".into());
        let ext = p.extension().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_else(|| "png".into());
        let dest = free_path(&folder, &stem, &ext);
        std::fs::copy(p, &dest).map_err(|e| format!("Copie impossible de {} : {e}", p.display()))?;
        out.push(dest);
    }
    Ok(out)
}

/// Enregistre une image (par exemple une image déjà posée sur le schéma).
pub fn add_bytes(dir: &Path, category: &str, stem: &str, mime: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let folder = if category.is_empty() { dir.to_path_buf() } else { dir.join(category) };
    std::fs::create_dir_all(&folder).map_err(|e| format!("Dossier inaccessible : {e}"))?;
    let ext = match mime {
        "image/svg+xml" => "svg",
        "image/jpeg" => "jpg",
        _ => "png",
    };
    let dest = free_path(&folder, &clean_name(stem), ext);
    std::fs::write(&dest, bytes).map_err(|e| format!("Écriture impossible : {e}"))?;
    Ok(dest)
}

/// Retire les caractères interdits dans un nom de fichier.
fn clean_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let s = s.trim().trim_matches('.').to_string();
    if s.is_empty() { "Image".into() } else { s }
}

/// Renomme une image (même dossier, même extension).
pub fn rename(item: &Item, new_name: &str) -> Result<PathBuf, String> {
    let folder = item.path.parent().ok_or("Chemin invalide")?;
    let ext = item.path.extension().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let name = clean_name(new_name);
    let dest = folder.join(format!("{name}.{ext}"));
    if dest == item.path {
        return Ok(dest);
    }
    if dest.exists() {
        return Err(format!("« {name} » existe déjà"));
    }
    std::fs::rename(&item.path, &dest).map_err(|e| format!("Renommage impossible : {e}"))?;
    Ok(dest)
}

pub fn remove(item: &Item) -> Result<(), String> {
    std::fs::remove_file(&item.path).map_err(|e| format!("Suppression impossible : {e}"))
}

// ---------------------------------------------------------------- Réglages

#[derive(Default, Serialize, Deserialize)]
struct Config {
    /// Emplacement choisi pour la bibliothèque (sinon : dossier par défaut).
    #[serde(default)]
    bibliotheque: Option<PathBuf>,
    /// Symboles de départ déjà déposés dans le dossier par défaut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proposes: Option<Vec<String>>,
}

fn save_config(app_dir: &Path, c: &Config) -> std::io::Result<()> {
    std::fs::create_dir_all(app_dir)?;
    let json = serde_json::to_string_pretty(c).map_err(std::io::Error::other)?;
    crate::files::write_atomic(&config_path(app_dir), &json)
}

fn config_path(app_dir: &Path) -> PathBuf {
    app_dir.join("reglages.json")
}

fn load_config(app_dir: &Path) -> Config {
    std::fs::read_to_string(config_path(app_dir)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn default_dir(app_dir: &Path) -> PathBuf {
    app_dir.join("Bibliothèque")
}

/// Dossier de la bibliothèque : celui choisi par l'utilisateur, sinon le défaut.
pub fn current_dir(app_dir: &Path) -> PathBuf {
    load_config(app_dir).bibliotheque.unwrap_or_else(|| default_dir(app_dir))
}

pub fn is_custom(app_dir: &Path) -> bool {
    load_config(app_dir).bibliotheque.is_some()
}

/// Change l'emplacement (`None` : revenir au dossier par défaut).
pub fn set_dir(app_dir: &Path, dir: Option<PathBuf>) -> std::io::Result<()> {
    let mut c = load_config(app_dir);
    c.bibliotheque = dir;
    save_config(app_dir, &c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_adds_only_new_symbols_once() {
        let t = tmp("seed");
        let app = t.0.join("app");
        let dir = t.0.join("lib");
        // Premier lancement : tout.
        assert_eq!(seed(&app, &dir).unwrap(), STARTER.len());
        assert_eq!(seed(&app, &dir).unwrap(), 0);
        // Utilisateur de la 0.8 : bibliothèque existante, pas de liste.
        std::fs::remove_file(config_path(&app)).unwrap();
        std::fs::remove_file(dir.join("Son/Micro.svg")).unwrap();
        for k in ADDED_AFTER_08 {
            std::fs::remove_file(dir.join(k)).unwrap();
        }
        assert_eq!(seed(&app, &dir).unwrap(), ADDED_AFTER_08.len());
        assert!(!dir.join("Son/Micro.svg").exists(), "un symbole supprimé ne revient pas");
        // Supprimé après coup : ne revient pas non plus.
        std::fs::remove_file(dir.join(ADDED_AFTER_08[0])).unwrap();
        assert_eq!(seed(&app, &dir).unwrap(), 0);
    }

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tmp(tag: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("skemz-lib-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        Tmp(p)
    }

    #[test]
    fn starter_set_is_seeded_once_and_scanned_by_category() {
        let t = tmp("seed");
        let dir = t.0.join("Bibliothèque");
        assert!(seed_if_new(&dir).unwrap());
        let items = scan(&dir);
        assert_eq!(items.len(), STARTER.len());
        assert!(items.iter().any(|i| i.category == "Vidéo" && i.name == "Mélangeur vidéo"));
        // Supprimer un symbole puis relancer : il ne revient pas tout seul.
        remove(&items[0]).unwrap();
        assert!(!seed_if_new(&dir).unwrap());
        assert_eq!(scan(&dir).len(), STARTER.len() - 1);
        // Sauf si on le demande, sans rien dupliquer.
        assert_eq!(add_starter(&dir).unwrap(), 1);
        assert_eq!(scan(&dir).len(), STARTER.len());
    }

    #[test]
    fn every_starter_symbol_is_a_valid_image() {
        for (cat, file, bytes) in STARTER {
            assert!(images::import_bytes(bytes.to_vec()).is_ok(), "{cat}/{file}");
        }
    }

    #[test]
    fn adding_never_overwrites_and_ignores_other_files() {
        let t = tmp("add");
        let dir = t.0.join("lib");
        let src = t.0.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let png = src.join("ATEM Mini.png");
        std::fs::write(&png, crate::images::tests::png_bytes(4, 4)).unwrap();
        std::fs::write(src.join("notes.txt"), b"x").unwrap();
        let a = add_files(&dir, "Vidéo", std::slice::from_ref(&png)).unwrap();
        let b = add_files(&dir, "Vidéo", std::slice::from_ref(&png)).unwrap();
        assert_ne!(a[0], b[0]);
        assert!(b[0].ends_with("ATEM Mini (2).png"));
        assert!(add_files(&dir, "", &[src.join("notes.txt")]).is_err());
        std::fs::write(dir.join(".DS_Store"), b"x").unwrap();
        let items = scan(&dir);
        assert_eq!(items.len(), 2, "{items:?}");
        assert!(items.iter().all(|i| i.category == "Vidéo"));
    }

    #[test]
    fn rename_and_add_bytes() {
        let t = tmp("ren");
        let dir = t.0.join("lib");
        let p = add_bytes(&dir, "", "Logo: théâtre/2026", "image/svg+xml", b"<svg xmlns='http://www.w3.org/2000/svg' width='4' height='4'/>").unwrap();
        assert!(p.file_name().unwrap().to_string_lossy().ends_with(".svg"));
        assert!(!p.file_name().unwrap().to_string_lossy().contains('/'), "caractères interdits retirés");
        let item = scan(&dir).remove(0);
        let renamed = rename(&item, "Comédie").unwrap();
        assert!(renamed.ends_with("Comédie.svg"));
        let other = add_bytes(&dir, "", "Autre", "image/svg+xml", b"x").unwrap();
        let other_item = Item { name: "Autre".into(), category: String::new(), path: other };
        assert!(rename(&other_item, "Comédie").is_err(), "pas d'écrasement");
    }

    #[test]
    fn location_setting_roundtrip() {
        let t = tmp("cfg");
        assert_eq!(current_dir(&t.0), default_dir(&t.0));
        assert!(!is_custom(&t.0));
        set_dir(&t.0, Some(PathBuf::from("/Volumes/Partage/SKEMZ"))).unwrap();
        assert_eq!(current_dir(&t.0), PathBuf::from("/Volumes/Partage/SKEMZ"));
        set_dir(&t.0, None).unwrap();
        assert_eq!(current_dir(&t.0), default_dir(&t.0));
    }

    #[test]
    fn fingerprint_sees_changes() {
        let t = tmp("fp");
        let dir = t.0.join("lib");
        seed_if_new(&dir).unwrap();
        let a = fingerprint(&dir);
        add_bytes(&dir, "Son", "Nouveau", "image/png", b"x").unwrap();
        assert_ne!(a, fingerprint(&dir));
    }
}
