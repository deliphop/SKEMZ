//! Serveur MCP (Model Context Protocol) : un agent (Claude Desktop, par
//! exemple) dessine des schémas SKEMZ en langage courant.
//!
//! Lancement : `skemz mcp`. Le dialogue passe par l'entrée et la sortie
//! standard (JSON-RPC 2.0, un message par ligne) : aucun port, aucune
//! connexion réseau. Le serveur lit et écrit des fichiers .board ; si le
//! schéma est ouvert dans SKEMZ, l'app le recharge d'elle-même.
//!
//! Attention : ce que l'agent lit ici part chez le fournisseur de son
//! modèle. C'est l'utilisateur qui choisit de brancher un agent.

use crate::board::{Board, EdgeStyle, End, Heads, Id, Kind, Order, Part};
use crate::export;
use crate::fiche::{self, Fiche};
use crate::files;
use crate::images;
use crate::library;
use crate::route::Side;
use crate::table::{self, Table};
use egui::{Pos2, Rect, Vec2, pos2, vec2};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::path::PathBuf;

const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// Écart entre deux blocs posés automatiquement.
const GAP: f32 = 80.0;
/// Taille maximale d'un objet de la bibliothèque posé sur le schéma.
const LIB_MAX: f32 = 240.0;
const ROW_H: f32 = 30.0;

const INSTRUCTIONS: &str = "SKEMZ dessine des schémas techniques (signal vidéo, son, réseau, régie). \
Chaque outil travaille sur un fichier .board désigné par son chemin absolu. \
Pour un schéma : poser les appareils (objet_ajouter pour un symbole de la bibliothèque, bloc_ajouter pour une forme), \
les relier (relier, avec une étiquette comme « SDI » ou « HDMI »), puis appeler disposer pour une mise en page propre. \
Ne pas calculer de coordonnées : laisser disposer ranger. Les identifiants renvoyés servent aux outils suivants. \
Si le fichier est ouvert dans SKEMZ, l'app se met à jour seule et l'utilisateur peut annuler avec Cmd+Z.";

/// Boucle principale : lit des requêtes sur l'entrée standard jusqu'à sa fermeture.
/// Dossiers où l'agent a le droit de travailler. Absent (aucun argument
/// après `mcp`) : partout. Présent mais vide (dossiers introuvables) : nulle part.
static ROOTS: std::sync::OnceLock<Option<Vec<PathBuf>>> = std::sync::OnceLock::new();

/// Dossier réel (liens et « .. » résolus) d'un chemin qui n'existe pas
/// forcément encore : on remonte jusqu'au premier parent existant.
fn real(p: &std::path::Path) -> Option<PathBuf> {
    let mut cur = p.to_path_buf();
    let mut tail = Vec::new();
    loop {
        if let Ok(c) = cur.canonicalize() {
            return Some(tail.into_iter().rev().fold(c, |acc, part| acc.join(part)));
        }
        tail.push(cur.file_name()?.to_owned());
        cur = cur.parent()?.to_path_buf();
    }
}

fn set_roots(roots: Vec<PathBuf>) {
    if roots.is_empty() {
        let _ = ROOTS.set(None);
        return;
    }
    let roots = roots
        .into_iter()
        .filter(|r| !r.as_os_str().is_empty())
        .filter_map(|r| {
            let r = match r.to_str().and_then(|s| s.strip_prefix("~/")) {
                Some(rest) => files::home().join(rest),
                None => r,
            };
            r.canonicalize().ok()
        })
        .collect();
    let _ = ROOTS.set(Some(roots));
}

fn allowed(p: &std::path::Path) -> Result<(), String> {
    match ROOTS.get() {
        Some(Some(roots)) => inside(roots, p),
        _ => Ok(()),
    }
}

fn inside(roots: &[PathBuf], p: &std::path::Path) -> Result<(), String> {
    if roots.is_empty() {
        return Err("Aucun des dossiers autorisés n'existe. Pour en choisir, Claude > Paramètres > Extensions > SKEMZ.".into());
    }
    if p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err("Les chemins avec « .. » sont refusés.".into());
    }
    let r = real(p).ok_or_else(|| format!("Chemin invalide : {}", p.display()))?;
    if roots.iter().any(|root| r.starts_with(root)) {
        Ok(())
    } else {
        let list: Vec<String> = roots.iter().map(|r| r.display().to_string()).collect();
        Err(format!(
            "SKEMZ n'autorise l'agent que dans : {}. Pour changer, Claude > Paramètres > Extensions > SKEMZ.",
            list.join(", ")
        ))
    }
}

pub fn run(roots: Vec<PathBuf>) {
    set_roots(roots);
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = handle_line(&line) {
            let _ = writeln!(out, "{reply}");
            let _ = out.flush();
        }
    }
}

/// Une ligne reçue → la réponse à écrire (aucune pour une notification).
pub fn handle_line(line: &str) -> Option<String> {
    let msg: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return Some(error(Value::Null, -32700, &format!("JSON illisible : {e}")).to_string()),
    };
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let id = id?; // notification : pas de réponse
    let reply = match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
            let version = PROTOCOLS.iter().find(|v| **v == asked).copied().unwrap_or(PROTOCOLS[0]);
            ok(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "skemz", "title": "SKEMZ", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": INSTRUCTIONS,
                }),
            )
        }
        "ping" => ok(id, json!({})),
        "tools/list" => ok(id, json!({"tools": tools()})),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let result = match call(name, &args) {
                Ok(text) => json!({"content": [{"type": "text", "text": text}], "isError": false}),
                Err(text) => json!({"content": [{"type": "text", "text": text}], "isError": true}),
            };
            ok(id, result)
        }
        _ => error(id, -32601, &format!("Méthode inconnue : {method}")),
    };
    Some(reply.to_string())
}

fn ok(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

// ---------------------------------------------------------------- Outils

fn tools() -> Value {
    let fichier = json!({"type": "string", "description": "Chemin absolu du fichier .board (~ accepté pour le dossier personnel)."});
    let id = json!({"type": "integer", "description": "Identifiant d'un bloc, renvoyé par un autre outil ou par schema_lire."});
    let placement = json!({
        "a_cote_de": {"type": "integer", "description": "Poser à côté de ce bloc (place libre trouvée automatiquement)."},
        "cote": {"type": "string", "enum": ["droite", "gauche", "haut", "bas"], "description": "Côté, avec a_cote_de (défaut : droite)."},
        "x": {"type": "number", "description": "Position absolue (coin haut gauche), seulement si nécessaire."},
        "y": {"type": "number"}
    });
    let couleur = json!({"type": "string", "enum": ["jaune", "orange", "rose", "violet", "bleu", "vert", "gris", "noir"]});
    let pointes = json!({"type": "string", "enum": ["fin", "deux", "aucune"]});
    let with = |base: Value, extra: &Value| {
        let mut b = base;
        if let (Some(o), Some(e)) = (b.as_object_mut(), extra.as_object()) {
            for (k, v) in e {
                o.insert(k.clone(), v.clone());
            }
        }
        b
    };
    json!([
        {
            "name": "schema_creer",
            "title": "Créer un schéma",
            "description": "Crée un fichier .board vide. Refuse d'écraser un fichier existant sauf avec ecraser=true.",
            "inputSchema": {"type": "object", "properties": {"fichier": fichier, "ecraser": {"type": "boolean"}}, "required": ["fichier"]}
        },
        {
            "name": "schema_lire",
            "title": "Lire un schéma",
            "description": "Décrit un schéma : blocs (identifiant, sorte, texte, position, taille, couleur, fiche), flèches (de, vers, étiquette, fiche), contenu des tableaux et alertes réseau.",
            "inputSchema": {"type": "object", "properties": {"fichier": fichier}, "required": ["fichier"]},
            "annotations": {"readOnlyHint": true}
        },
        {
            "name": "bibliotheque_lister",
            "title": "Objets de la bibliothèque",
            "description": "Liste les objets de la bibliothèque SKEMZ (symboles d'appareils : caméras, mélangeur, matrice, projecteurs…), par catégorie.",
            "inputSchema": {"type": "object", "properties": {}},
            "annotations": {"readOnlyHint": true}
        },
        {
            "name": "objet_ajouter",
            "title": "Poser un objet de la bibliothèque",
            "description": "Pose le symbole d'un appareil de la bibliothèque (nom exact ou partiel, voir bibliotheque_lister). Le symbole reçoit une fiche : modèle = nom de l'objet, nom par défaut « Modèle N » affiché dessous. legende remplace ce nom (ex. « Cam cour »). Renvoie l'identifiant du symbole.",
            "inputSchema": {"type": "object", "properties": with(json!({"fichier": fichier, "objet": {"type": "string"}, "legende": {"type": "string"}}), &placement), "required": ["fichier", "objet"]}
        },
        {
            "name": "bloc_ajouter",
            "title": "Ajouter un bloc",
            "description": "Ajoute un post-it, un rectangle, une ellipse ou un texte. Renvoie son identifiant.",
            "inputSchema": {"type": "object", "properties": with(json!({
                "fichier": fichier,
                "sorte": {"type": "string", "enum": ["postit", "rectangle", "ellipse", "texte"]},
                "texte": {"type": "string"},
                "couleur": couleur,
                "largeur": {"type": "number"},
                "hauteur": {"type": "number"}
            }), &placement), "required": ["fichier", "sorte"]}
        },
        {
            "name": "tableau_ajouter",
            "title": "Ajouter un tableau",
            "description": "Ajoute un tableau. lignes = liste de lignes, chacune liste de cases (texte). Une case qui commence par = est une formule : =B2*C2, =SOMME(C2:C8), MOYENNE, MIN, MAX, NB ; colonnes en lettres, lignes à partir de 1, en-tête compris.",
            "inputSchema": {"type": "object", "properties": with(json!({
                "fichier": fichier,
                "lignes": {"type": "array", "items": {"type": "array", "items": {"type": "string"}}},
                "en_tete": {"type": "boolean", "description": "Première ligne en titres (défaut : oui)."},
                "couleur": couleur
            }), &placement), "required": ["fichier", "lignes"]}
        },
        {
            "name": "relier",
            "title": "Relier deux blocs",
            "description": "Trace un lien d'un bloc vers un autre ; le tracé évite les autres blocs. etiquette = texte sur le lien (type de signal, câble…). pointes : fin (flèche, par défaut : le signal va de 'de' vers 'vers'), deux (dans les deux sens), aucune (lien sans sens : réseau Ethernet, alimentation, intercom…). pointilles = trait en pointillés (sans fil, secours). Renvoie l'identifiant du lien.",
            "inputSchema": {"type": "object", "properties": {"fichier": fichier, "de": id, "vers": id, "etiquette": {"type": "string"}, "pointes": pointes, "pointilles": {"type": "boolean"}}, "required": ["fichier", "de", "vers"]}
        },
        {
            "name": "modifier",
            "title": "Modifier un bloc ou une flèche",
            "description": "Change le texte, la couleur, la position, la taille, l'opacité (0 à 100) ou l'ordre des calques d'un bloc ; pour un lien : etiquette, pointes, pointilles, inverser (échange départ et arrivée).",
            "inputSchema": {"type": "object", "properties": {
                "fichier": fichier,
                "id": id,
                "texte": {"type": "string"},
                "etiquette": {"type": "string"},
                "pointes": pointes,
                "pointilles": {"type": "boolean"},
                "inverser": {"type": "boolean"},
                "couleur": couleur,
                "x": {"type": "number"}, "y": {"type": "number"},
                "largeur": {"type": "number"}, "hauteur": {"type": "number"},
                "opacite_fond": {"type": "number", "minimum": 0, "maximum": 100},
                "opacite_contour": {"type": "number", "minimum": 0, "maximum": 100},
                "opacite_texte": {"type": "number", "minimum": 0, "maximum": 100},
                "ordre": {"type": "string", "enum": ["premier_plan", "avancer", "reculer", "arriere_plan"]}
            }, "required": ["fichier", "id"]}
        },
        {
            "name": "fiche_modifier",
            "title": "Remplir la fiche d'un objet ou d'une flèche",
            "description": "Fiche d'un objet : nom, fabricant, modele, emplacement, ip, masque (255.255.255.0 ou /24), passerelle, dns (adresses séparées par des virgules), vlan, mac, serie, prix (CHF HT), notes. Fiche d'une flèche : port_depart, port_arrivee, cable, longueur, repere, notes. champs = {cle: valeur} (valeur vide = effacer). afficher / masquer = clés à montrer ou non sur le schéma. Les valeurs mal formées (IP, masque, MAC, prix) sont refusées. Renvoie la fiche et les alertes réseau (IP en double, passerelle hors réseau).",
            "inputSchema": {"type": "object", "properties": {
                "fichier": fichier,
                "id": id,
                "champs": {"type": "object", "additionalProperties": {"type": "string"}},
                "afficher": {"type": "array", "items": {"type": "string"}},
                "masquer": {"type": "array", "items": {"type": "string"}}
            }, "required": ["fichier", "id"]}
        },
        {
            "name": "supprimer",
            "title": "Supprimer",
            "description": "Supprime des blocs (et leurs flèches) ou des flèches.",
            "inputSchema": {"type": "object", "properties": {"fichier": fichier, "ids": {"type": "array", "items": {"type": "integer"}}}, "required": ["fichier", "ids"]},
            "annotations": {"destructiveHint": true}
        },
        {
            "name": "disposer",
            "title": "Ranger le schéma",
            "description": "Range les blocs reliés en colonnes (sens du signal de gauche à droite) ou en lignes (de haut en bas), sans chevauchement. Les légendes suivent leur symbole. À appeler après avoir posé et relié les blocs.",
            "inputSchema": {"type": "object", "properties": {"fichier": fichier, "sens": {"type": "string", "enum": ["horizontal", "vertical"]}}, "required": ["fichier"]}
        },
        {
            "name": "exporter_pdf",
            "title": "Exporter en PDF",
            "description": "Exporte le schéma en PDF vectoriel. Pages en plus, d'après les fiches : materiel (liste du matériel avec quantités et prix), connexions (liste de câblage), adresses_ip (plan d'adressage). csv=true écrit aussi ces tableaux en CSV (Excel) à côté du PDF.",
            "inputSchema": {"type": "object", "properties": {
                "fichier": fichier,
                "sortie": {"type": "string", "description": "Chemin absolu du PDF à écrire (.pdf)."},
                "papier": {"type": "string", "enum": ["ajuste", "A4", "A3"]},
                "orientation": {"type": "string", "enum": ["auto", "portrait", "paysage"]},
                "materiel": {"type": "boolean"},
                "connexions": {"type": "boolean"},
                "adresses_ip": {"type": "boolean"},
                "csv": {"type": "boolean"}
            }, "required": ["fichier", "sortie"]}
        }
    ])
}

fn call(name: &str, a: &Value) -> Result<String, String> {
    match name {
        "schema_creer" => schema_creer(a),
        "schema_lire" => schema_lire(a),
        "bibliotheque_lister" => bibliotheque_lister(),
        "objet_ajouter" => edit(a, |b| objet_ajouter(b, a)),
        "bloc_ajouter" => edit(a, |b| bloc_ajouter(b, a)),
        "tableau_ajouter" => edit(a, |b| tableau_ajouter(b, a)),
        "relier" => edit(a, |b| relier(b, a)),
        "modifier" => edit(a, |b| modifier(b, a)),
        "supprimer" => edit(a, |b| supprimer(b, a)),
        "fiche_modifier" => edit(a, |b| fiche_modifier(b, a)),
        "disposer" => edit(a, |b| disposer(b, a)),
        "exporter_pdf" => exporter_pdf(a),
        _ => Err(format!("Outil inconnu : {name}")),
    }
}

// ---------------------------------------------------------------- Arguments

fn s<'a>(a: &'a Value, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Value::as_str)
}

fn f(a: &Value, k: &str) -> Option<f32> {
    a.get(k).and_then(Value::as_f64).map(|v| v as f32).filter(|v| v.is_finite())
}

fn id_arg(a: &Value, k: &str) -> Result<Id, String> {
    a.get(k).and_then(Value::as_u64).ok_or_else(|| format!("« {k} » : identifiant (nombre entier) attendu"))
}

/// Chemin donné par l'agent : absolu (ou ~), avec l'extension attendue.
fn path_arg(a: &Value, k: &str, ext: &str) -> Result<PathBuf, String> {
    let raw = s(a, k).ok_or_else(|| format!("« {k} » manquant"))?;
    let p = match raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        Some(rest) => files::home().join(rest),
        None => PathBuf::from(raw),
    };
    if !p.is_absolute() {
        return Err(format!("« {k} » doit être un chemin absolu ({raw})"));
    }
    if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
        return Err(format!("« {k} » doit finir par .{ext} ({raw})"));
    }
    allowed(&p)?;
    Ok(p)
}

fn color_arg(a: &Value) -> Result<Option<[u8; 4]>, String> {
    let Some(name) = s(a, "couleur") else { return Ok(None) };
    crate::app::PALETTE
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, c)| Some(*c))
        .ok_or_else(|| format!("Couleur inconnue : {name}"))
}

fn color_name(c: [u8; 4]) -> String {
    crate::app::PALETTE.iter().find(|(_, p)| *p == c).map(|(n, _)| n.to_lowercase()).unwrap_or_else(|| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Sticky => "postit",
        Kind::Rect => "rectangle",
        Kind::Ellipse => "ellipse",
        Kind::Text => "texte",
        Kind::Image => "image",
        Kind::Table => "tableau",
    }
}

// ---------------------------------------------------------------- Fichier

/// Charge le schéma, applique `f`, enregistre si tout s'est bien passé.
fn edit(a: &Value, f: impl FnOnce(&mut Board) -> Result<String, String>) -> Result<String, String> {
    let path = path_arg(a, "fichier", "board")?;
    let mut b = files::load(&path)?;
    let msg = f(&mut b)?;
    files::write_atomic(&path, &b.to_json()).map_err(|e| format!("Enregistrement impossible : {e}"))?;
    Ok(msg)
}

fn schema_creer(a: &Value) -> Result<String, String> {
    let path = path_arg(a, "fichier", "board")?;
    if path.exists() && a.get("ecraser").and_then(Value::as_bool) != Some(true) {
        return Err(format!("{} existe déjà (ecraser=true pour le remplacer)", path.display()));
    }
    files::write_atomic(&path, &Board::default().to_json()).map_err(|e| format!("Création impossible : {e}"))?;
    Ok(format!("Schéma créé : {}", path.display()))
}

fn schema_lire(a: &Value) -> Result<String, String> {
    let path = path_arg(a, "fichier", "board")?;
    let b = files::load(&path)?;
    let blocs: Vec<Value> = b
        .nodes
        .iter()
        .map(|n| {
            let mut v = json!({
                "id": n.id,
                "sorte": kind_name(n.kind),
                "x": n.rect.min.x.round(), "y": n.rect.min.y.round(),
                "largeur": n.rect.width().round(), "hauteur": n.rect.height().round(),
            });
            if !n.text.is_empty() {
                v["texte"] = json!(n.text);
            }
            if n.kind != Kind::Image {
                v["couleur"] = json!(color_name(n.color));
            }
            if let Some(t) = &n.table {
                v["lignes"] = json!(t.cells);
                v["valeurs"] = json!(t.evaluate().iter().map(|r| r.iter().map(|c| c.text.clone()).collect::<Vec<_>>()).collect::<Vec<_>>());
            }
            if let Some(fi) = &n.fiche {
                v["fiche"] = fiche_json(fi);
                v["nom"] = json!(fi.name());
            }
            if !n.opacity.is_opaque() {
                v["opacite"] = json!({"fond": (n.opacity.fill * 100.0).round(), "contour": (n.opacity.stroke * 100.0).round(), "texte": (n.opacity.text * 100.0).round()});
            }
            v
        })
        .collect();
    let fleches: Vec<Value> = b
        .edges
        .iter()
        .map(|e| {
            let mut v = json!({"id": e.id, "de": e.from.node_id(), "vers": e.to.node_id()});
            if !e.label.is_empty() {
                v["etiquette"] = json!(e.label);
            }
            if let Some(fi) = &e.fiche {
                v["fiche"] = fiche_json(fi);
            }
            match e.heads {
                Heads::End => {}
                Heads::Both => v["pointes"] = json!("deux"),
                Heads::None => v["pointes"] = json!("aucune"),
            }
            if e.dashed {
                v["pointilles"] = json!(true);
            }
            v
        })
        .collect();
    let mut out = json!({"fichier": path.display().to_string(), "blocs": blocs, "fleches": fleches, "ordre_des_calques": "les derniers blocs de la liste sont devant"});
    let alerts: Vec<String> = fiche::network_remarks(&b).into_iter().filter_map(|(id, r)| Some(format!("{} (id {id}) : {}", fiche::node_name(b.node(id)?), r.join(" ; ")))).collect();
    if !alerts.is_empty() {
        out["alertes_reseau"] = json!(alerts);
    }
    Ok(serde_json::to_string_pretty(&out).unwrap_or_default())
}

fn library_items() -> (PathBuf, Vec<library::Item>) {
    let app_dir = files::app_dir();
    let dir = library::current_dir(&app_dir);
    // Comme l'app : les symboles de départ arrivent dans le dossier par défaut.
    if !library::is_custom(&app_dir) {
        let _ = library::seed(&app_dir, &dir);
    }
    let items = library::scan(&dir);
    (dir, items)
}

fn bibliotheque_lister() -> Result<String, String> {
    let (dir, items) = library_items();
    if items.is_empty() {
        return Ok(format!("Bibliothèque vide ({})", dir.display()));
    }
    let mut by_cat: Vec<(String, Vec<String>)> = Vec::new();
    for it in items {
        let cat = if it.category.is_empty() { "Sans catégorie".to_string() } else { it.category.clone() };
        match by_cat.iter_mut().find(|(c, _)| *c == cat) {
            Some((_, v)) => v.push(it.name),
            None => by_cat.push((cat, vec![it.name])),
        }
    }
    let lines: Vec<String> = by_cat.iter().map(|(c, v)| format!("{c} : {}", v.join(", "))).collect();
    Ok(lines.join("\n"))
}

// ---------------------------------------------------------------- Placement

fn side_arg(a: &Value) -> Result<Side, String> {
    Ok(match s(a, "cote").unwrap_or("droite") {
        "droite" => Side::Right,
        "gauche" => Side::Left,
        "haut" => Side::Top,
        "bas" => Side::Bottom,
        o => return Err(format!("Côté inconnu : {o}")),
    })
}

/// Rectangle d'un nouveau bloc de taille `size` selon les arguments de placement.
fn place(b: &Board, a: &Value, size: Vec2) -> Result<Rect, String> {
    if a.get("a_cote_de").is_some() {
        let id = id_arg(a, "a_cote_de")?;
        return b.next_slot(id, side_arg(a)?, GAP, size).ok_or_else(|| format!("Bloc {id} introuvable"));
    }
    if let (Some(x), Some(y)) = (f(a, "x"), f(a, "y")) {
        return Ok(Rect::from_min_size(pos2(x, y), size));
    }
    // Sans indication : à droite de tout ce qui existe.
    let bbox = b.nodes.iter().fold(Rect::NOTHING, |r, n| r.union(n.rect));
    Ok(if bbox.is_finite() { Rect::from_min_size(pos2(bbox.max.x + GAP, bbox.min.y), size) } else { Rect::from_min_size(Pos2::ZERO, size) })
}

fn objet_ajouter(b: &mut Board, a: &Value) -> Result<String, String> {
    let want = s(a, "objet").ok_or("« objet » manquant")?.trim().to_lowercase();
    let (_, items) = library_items();
    let exact: Vec<&library::Item> = items.iter().filter(|i| i.name.to_lowercase() == want).collect();
    let partial: Vec<&library::Item> = items.iter().filter(|i| i.name.to_lowercase().contains(&want)).collect();
    let item = match (exact.as_slice(), partial.as_slice()) {
        ([one, ..], _) => *one,
        ([], [one]) => *one,
        ([], []) => return Err(format!("Aucun objet « {want} » dans la bibliothèque (voir bibliotheque_lister)")),
        ([], many) => {
            return Err(format!("Plusieurs objets correspondent à « {want} » : {}", many.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join(", ")));
        }
    };
    let im = images::import_file(&item.path)?;
    let size = images::initial_size(im.size, LIB_MAX);
    let rect = place(b, a, size)?;
    let key = b.add_asset(&im.bytes, im.mime);
    let id = b.add_image(key, rect);
    let mut fi = fiche::for_library_object(b, &item.name);
    if let Some(text) = s(a, "legende") {
        fi.set("nom", text);
    }
    let name = fi.name();
    b.node_mut(id).expect("vient d'être créée").fiche = Some(fi);
    Ok(format!("Objet « {} » posé : id {id}, nom « {name} »", item.name))
}

fn bloc_ajouter(b: &mut Board, a: &Value) -> Result<String, String> {
    let kind = match s(a, "sorte").unwrap_or("rectangle") {
        "postit" => Kind::Sticky,
        "rectangle" => Kind::Rect,
        "ellipse" => Kind::Ellipse,
        "texte" => Kind::Text,
        o => return Err(format!("Sorte inconnue : {o}")),
    };
    let d = kind.default_size();
    let size = vec2(f(a, "largeur").unwrap_or(d.x).max(20.0), f(a, "hauteur").unwrap_or(d.y).max(20.0));
    let rect = place(b, a, size)?;
    let color = color_arg(a)?.unwrap_or(if kind == Kind::Text { crate::app::DEFAULT_TEXT_COLOR } else { crate::app::PALETTE[0].1 });
    let id = b.add_node(kind, rect, color);
    b.node_mut(id).expect("vient d'être créée").text = s(a, "texte").unwrap_or("").to_string();
    Ok(format!("Bloc {} ajouté : id {id}", kind_name(kind)))
}

fn tableau_ajouter(b: &mut Board, a: &Value) -> Result<String, String> {
    let rows = a.get("lignes").and_then(Value::as_array).ok_or("« lignes » : liste de lignes attendue")?;
    let grid: Vec<Vec<String>> = rows
        .iter()
        .map(|r| r.as_array().map(|c| c.iter().map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).collect()).unwrap_or_default())
        .collect();
    if grid.is_empty() || grid.iter().all(|r| r.is_empty()) {
        return Err("Tableau vide".into());
    }
    let mut t = Table::from_grid(grid.clone(), 120.0, ROW_H);
    // Largeur d'après ce qui s'affiche (le résultat d'une formule, pas la formule).
    let shown = t.evaluate();
    for c in 0..t.n_cols() {
        let chars = shown.iter().filter_map(|r| r.get(c)).map(|v| v.text.lines().map(|l| l.chars().count()).max().unwrap_or(0)).max().unwrap_or(0);
        t.cols[c] = (chars as f32 * 8.2 + 2.0 * table::PAD_X + 8.0).clamp(64.0, 280.0);
    }
    t.header = a.get("en_tete").and_then(Value::as_bool).unwrap_or(true);
    let rect = place(b, a, t.size())?;
    let id = b.add_table(rect.min, t, color_arg(a)?.unwrap_or(crate::app::PALETTE[0].1));
    Ok(format!("Tableau ajouté : id {id} ({} ligne(s))", grid.len()))
}

fn relier(b: &mut Board, a: &Value) -> Result<String, String> {
    let (from, to) = (id_arg(a, "de")?, id_arg(a, "vers")?);
    for id in [from, to] {
        if b.node(id).is_none() {
            return Err(format!("Bloc {id} introuvable"));
        }
    }
    if from == to {
        return Err("Une flèche relie deux blocs différents".into());
    }
    let heads = heads_arg(a)?.unwrap_or_default();
    let id = b.add_edge(End::Node(from), End::Node(to), crate::app::DEFAULT_TEXT_COLOR, EdgeStyle::Elbow);
    let e = b.edge_mut(id).expect("vient d'être créé");
    if let Some(l) = s(a, "etiquette") {
        e.label = l.to_string();
    }
    e.heads = heads;
    e.dashed = a.get("pointilles").and_then(Value::as_bool).unwrap_or(false);
    let sign = match heads {
        Heads::End => "→",
        Heads::Both => "↔",
        Heads::None => "—",
    };
    Ok(format!("Lien {from} {sign} {to} : id {id}"))
}

fn heads_arg(a: &Value) -> Result<Option<Heads>, String> {
    Ok(match s(a, "pointes") {
        None => None,
        Some("fin") => Some(Heads::End),
        Some("deux") => Some(Heads::Both),
        Some("aucune") => Some(Heads::None),
        Some(o) => return Err(format!("pointes : fin, deux ou aucune (pas « {o} »)")),
    })
}

fn modifier(b: &mut Board, a: &Value) -> Result<String, String> {
    let id = id_arg(a, "id")?;
    if b.node(id).is_none() {
        let heads = heads_arg(a)?;
        let e = b.edge_mut(id).ok_or_else(|| format!("Aucun bloc ni flèche {id}"))?;
        if let Some(l) = s(a, "etiquette").or(s(a, "texte")) {
            e.label = l.to_string();
        }
        if let Some(h) = heads {
            e.heads = h;
        }
        if let Some(d) = a.get("pointilles").and_then(Value::as_bool) {
            e.dashed = d;
        }
        if a.get("inverser").and_then(Value::as_bool) == Some(true) && !b.reverse_edge(id) {
            return Err("Un embranchement ne peut pas être inversé".into());
        }
        return Ok(format!("Lien {id} modifié"));
    }
    let color = color_arg(a)?;
    let n = b.node_mut(id).expect("vérifié");
    if let Some(t) = s(a, "texte") {
        if n.kind.has_text() {
            n.text = t.to_string();
        } else {
            return Err(format!("Le bloc {id} ({}) n'a pas de texte", kind_name(n.kind)));
        }
    }
    if let Some(c) = color {
        n.color = c;
    }
    let (x, y) = (f(a, "x").unwrap_or(n.rect.min.x), f(a, "y").unwrap_or(n.rect.min.y));
    let (w, h) = (f(a, "largeur").unwrap_or(n.rect.width()).max(20.0), f(a, "hauteur").unwrap_or(n.rect.height()).max(20.0));
    n.rect = Rect::from_min_size(pos2(x, y), vec2(w, h));
    if let Some(t) = &mut n.table {
        // Un tableau prend la largeur demandée en élargissant ses colonnes.
        let k = w / t.size().x.max(1.0);
        for c in &mut t.cols {
            *c = (*c * k).max(table::MIN_COL);
        }
        n.rect = Rect::from_min_size(n.rect.min, t.size());
    }
    for (key, part) in [("opacite_fond", Part::Fill), ("opacite_contour", Part::Stroke), ("opacite_texte", Part::Text)] {
        if let Some(v) = f(a, key) {
            n.opacity.set(part, v / 100.0);
        }
    }
    if let Some(o) = s(a, "ordre") {
        let order = match o {
            "premier_plan" => Order::Front,
            "avancer" => Order::Forward,
            "reculer" => Order::Backward,
            "arriere_plan" => Order::Back,
            _ => return Err(format!("Ordre inconnu : {o}")),
        };
        b.reorder(&[id], order);
    }
    Ok(format!("Bloc {id} modifié"))
}

fn fiche_json(f: &Fiche) -> Value {
    json!({"champs": f.champs, "afficher": f.afficher})
}

fn fiche_modifier(b: &mut Board, a: &Value) -> Result<String, String> {
    let id = id_arg(a, "id")?;
    let is_node = b.node(id).is_some();
    if !is_node && b.edge(id).is_none() {
        return Err(format!("Aucun bloc ni flèche {id}"));
    }
    let defs = if is_node { fiche::NODE_FIELDS } else { fiche::EDGE_FIELDS };
    let mut f = if is_node { b.node(id).and_then(|n| n.fiche.clone()) } else { b.edge(id).and_then(|e| e.fiche.clone()) }.unwrap_or_default();
    let before_base = f.base();
    let known = |k: &str| defs.iter().find(|d| d.key == k).ok_or_else(|| format!("Champ inconnu : {k} (possibles : {})", defs.iter().map(|d| d.key).collect::<Vec<_>>().join(", ")));
    if let Some(champs) = a.get("champs").and_then(Value::as_object) {
        for (k, v) in champs {
            let d = known(k)?;
            let v = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
            if let Some(err) = fiche::check(d.sort, &v) {
                return Err(format!("{} : {err}", d.label));
            }
            f.set(k, &v);
        }
    }
    for (key, on) in [("afficher", true), ("masquer", false)] {
        for k in a.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            known(k)?;
            f.show(k, on);
        }
    }
    let mut msg = format!("Fiche {id} enregistrée");
    if is_node {
        if f.numero == 0 || f.base().to_lowercase() != before_base.to_lowercase() {
            f.numero = fiche::next_number(b, &f.base(), Some(id));
        }
        let warn = fiche::remarks_for(b, id, &f);
        msg = format!("Fiche de « {} » (id {id}) enregistrée", f.name());
        if !warn.is_empty() {
            msg.push_str(&format!(" ; attention : {}", warn.join(" ; ")));
        }
        b.node_mut(id).expect("vérifié").fiche = Some(f);
    } else if let Some(e) = b.edge_mut(id) {
        e.fiche = (f != Fiche::default()).then_some(f);
    }
    Ok(msg)
}

fn supprimer(b: &mut Board, a: &Value) -> Result<String, String> {
    let ids: Vec<Id> = a.get("ids").and_then(Value::as_array).map(|v| v.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
    if ids.is_empty() {
        return Err("« ids » : liste d'identifiants attendue".into());
    }
    let nodes: Vec<Id> = ids.iter().copied().filter(|id| b.node(*id).is_some()).collect();
    let edges: Vec<Id> = ids.iter().copied().filter(|id| b.edges.iter().any(|e| e.id == *id)).collect();
    let missing: Vec<String> = ids.iter().filter(|id| !nodes.contains(id) && !edges.contains(id)).map(|id| id.to_string()).collect();
    b.delete_nodes(&nodes);
    for e in &edges {
        b.delete_edge(*e);
    }
    b.gc_assets();
    let mut msg = format!("{} bloc(s) et {} flèche(s) supprimé(s)", nodes.len(), edges.len());
    if !missing.is_empty() {
        msg.push_str(&format!(" ; introuvables : {}", missing.join(", ")));
    }
    Ok(msg)
}

fn exporter_pdf(a: &Value) -> Result<String, String> {
    let path = path_arg(a, "fichier", "board")?;
    let out = path_arg(a, "sortie", "pdf")?;
    let b = files::load(&path)?;
    let paper = match s(a, "papier").unwrap_or("ajuste") {
        "A4" | "a4" => export::Paper::A4,
        "A3" | "a3" => export::Paper::A3,
        _ => export::Paper::Fit,
    };
    let orientation = match s(a, "orientation").unwrap_or("auto") {
        "portrait" => export::Orientation::Portrait,
        "paysage" => export::Orientation::Landscape,
        _ => export::Orientation::Auto,
    };
    let flag = |k: &str| a.get(k).and_then(Value::as_bool).unwrap_or(false);
    let opts = export::Options {
        paper,
        orientation,
        bom: flag("materiel"),
        connections: flag("connexions"),
        ip_plan: flag("adresses_ip"),
        csv: flag("csv"),
        ..Default::default()
    };
    let doc = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let pdf = export::with_layout(|l| export::to_pdf(&b, &[], opts, &doc, l))?;
    files::write_bytes_atomic(&out, &pdf).map_err(|e| format!("Écriture du PDF impossible : {e}"))?;
    let mut msg = format!("PDF écrit : {} ({} Ko)", out.display(), pdf.len() / 1024);
    if opts.csv && opts.any_report() {
        for (p, text) in export::csv_files(&out, &export::reports(&b, &[], opts)) {
            files::write_bytes_atomic(&p, text.as_bytes()).map_err(|e| format!("Écriture de {} impossible : {e}", p.display()))?;
            msg.push_str(&format!("\nCSV écrit : {}", p.display()));
        }
    }
    Ok(msg)
}

// ---------------------------------------------------------------- Disposition

/// Range les blocs : colonnes (ou lignes) selon le sens des flèches.
fn disposer(b: &mut Board, a: &Value) -> Result<String, String> {
    let vertical = s(a, "sens") == Some("vertical");
    if b.nodes.is_empty() {
        return Ok("Schéma vide".into());
    }
    // Légendes : un texte posé juste sous une image la suit.
    let mut legend_of: HashMap<Id, Id> = HashMap::new();
    for t in b.nodes.iter().filter(|n| n.kind == Kind::Text) {
        let owner = b.nodes.iter().filter(|n| n.kind == Kind::Image).find(|img| {
            let dy = t.rect.min.y - img.rect.max.y;
            (-4.0..=40.0).contains(&dy) && (t.rect.center().x - img.rect.center().x).abs() < img.rect.width().max(t.rect.width()) / 2.0
        });
        if let Some(img) = owner {
            legend_of.insert(t.id, img.id);
        }
    }
    let ids: Vec<Id> = b.nodes.iter().map(|n| n.id).filter(|id| !legend_of.contains_key(id)).collect();
    let set: HashSet<Id> = ids.iter().copied().collect();
    let links: Vec<(Id, Id)> = b
        .edges
        .iter()
        .filter_map(|e| Some((e.from.node_id()?, e.to.node_id()?)))
        .map(|(x, y)| (*legend_of.get(&x).unwrap_or(&x), *legend_of.get(&y).unwrap_or(&y)))
        .filter(|(x, y)| x != y && set.contains(x) && set.contains(y))
        .collect();
    let connected: HashSet<Id> = links.iter().flat_map(|(x, y)| [*x, *y]).collect();

    // Rang = plus long chemin depuis une source ; les flèches qui reviennent
    // en arrière (boucles) sont ignorées.
    let mut rank: HashMap<Id, usize> = ids.iter().filter(|i| connected.contains(i)).map(|i| (*i, 0)).collect();
    for _ in 0..ids.len() {
        let mut moved = false;
        for (x, y) in &links {
            let r = rank[x] + 1;
            if r > rank[y] && r < ids.len() {
                rank.insert(*y, r);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let layers_n = rank.values().max().map_or(0, |m| m + 1);
    let mut layers: Vec<Vec<Id>> = vec![Vec::new(); layers_n];
    for id in &ids {
        if let Some(r) = rank.get(id) {
            layers[*r].push(*id);
        }
    }
    // Ordre dans chaque couche : moyenne de la place des prédécesseurs
    // (limite les croisements).
    for l in 1..layers.len() {
        let prev: HashMap<Id, usize> = layers[l - 1].iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let key = |id: &Id| {
            let p: Vec<f32> = links.iter().filter(|(_, y)| y == id).filter_map(|(x, _)| prev.get(x)).map(|i| *i as f32).collect();
            if p.is_empty() { f32::MAX } else { p.iter().sum::<f32>() / p.len() as f32 }
        };
        layers[l].sort_by(|x, y| key(x).total_cmp(&key(y)));
    }

    // Taille d'un bloc avec sa légende.
    let footprint = |b: &Board, id: Id| -> Vec2 {
        let mut r = b.node(id).map(|n| n.rect).unwrap_or(Rect::NOTHING);
        // Lignes de la fiche affichées dessous.
        if let Some(n) = b.node(id) {
            r.max.y += fiche::lines_height(n);
        }
        for (t, owner) in &legend_of {
            if *owner == id
                && let Some(n) = b.node(*t)
            {
                r = r.union(n.rect);
            }
        }
        r.size()
    };
    let origin = b.nodes.iter().fold(Rect::NOTHING, |r, n| r.union(n.rect)).min;
    // Assez de place entre colonnes pour lire le texte des flèches.
    let longest = b.edges.iter().map(|e| fiche::edge_text(e).chars().count()).max().unwrap_or(0) as f32;
    let gap_main = if vertical { 120.0 } else { (longest * 8.0 + 60.0).clamp(120.0, 360.0) };
    let gap_cross = 60.0;
    let mut targets: HashMap<Id, Pos2> = HashMap::new();
    // Taille de chaque couche sur l'axe transverse, pour les centrer.
    let cross = |v: Vec2| if vertical { v.x } else { v.y };
    let main = |v: Vec2| if vertical { v.y } else { v.x };
    let spans: Vec<f32> = layers.iter().map(|l| l.iter().map(|id| cross(footprint(b, *id))).sum::<f32>() + gap_cross * l.len().saturating_sub(1) as f32).collect();
    let tallest = spans.iter().copied().fold(0.0, f32::max);
    let mut along = 0.0;
    for (l, layer) in layers.iter().enumerate() {
        let depth = layer.iter().map(|id| main(footprint(b, *id))).fold(0.0, f32::max);
        let mut across = (tallest - spans[l]) / 2.0;
        for id in layer {
            let fp = footprint(b, *id);
            // Centré dans la couche sur l'axe principal.
            let offset_main = along + (depth - main(fp)) / 2.0;
            let p = if vertical { pos2(origin.x + across, origin.y + offset_main) } else { pos2(origin.x + offset_main, origin.y + across) };
            targets.insert(*id, p);
            across += cross(fp) + gap_cross;
        }
        along += depth + gap_main;
    }
    // Blocs isolés : une rangée après le reste.
    let lonely: Vec<Id> = ids.iter().copied().filter(|i| !connected.contains(i)).collect();
    let mut across = 0.0;
    let base = if layers.is_empty() { 0.0 } else { along + gap_main / 2.0 };
    for id in &lonely {
        let fp = footprint(b, *id);
        let p = if vertical { pos2(origin.x + base, origin.y + across) } else { pos2(origin.x + across, origin.y + base) };
        targets.insert(*id, p);
        across += cross(fp) + gap_cross;
    }
    // On déplace : la légende suit son symbole, centrée dessous.
    for (id, p) in &targets {
        let Some(n) = b.node(*id) else { continue };
        let fp = footprint(b, *id);
        let (rect, w) = (n.rect, fp.x);
        let new_min = pos2(p.x + (w - rect.width()) / 2.0, p.y);
        let delta = new_min - rect.min;
        if let Some(n) = b.node_mut(*id) {
            n.rect = n.rect.translate(delta);
        }
        let legends: Vec<Id> = legend_of.iter().filter(|(_, o)| *o == id).map(|(t, _)| *t).collect();
        for t in legends {
            if let Some(n) = b.node_mut(t) {
                n.rect = n.rect.translate(delta);
            }
        }
    }
    // Les coudes faits à la main n'ont plus de sens après le rangement.
    for e in &mut b.edges {
        e.points.clear();
    }
    Ok(format!("{} bloc(s) rangé(s) en {} {}", targets.len(), layers_n.max(1), if vertical { "ligne(s)" } else { "colonne(s)" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skemz-mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn rpc(id: u64, method: &str, params: Value) -> Value {
        let line = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string();
        serde_json::from_str(&handle_line(&line).expect("réponse")).unwrap()
    }

    fn tool(name: &str, args: Value) -> (bool, String) {
        let r = rpc(9, "tools/call", json!({"name": name, "arguments": args}));
        let res = &r["result"];
        (res["isError"].as_bool().unwrap(), res["content"][0]["text"].as_str().unwrap().to_string())
    }

    fn id_in(text: &str) -> Id {
        text.split("id ").nth(1).and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next()).and_then(|s| s.parse().ok()).expect(text)
    }

    #[test]
    fn handshake_and_list() {
        let r = rpc(1, "initialize", json!({"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}));
        assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(r["result"]["serverInfo"]["name"], "skemz");
        assert!(handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        let r = rpc(2, "tools/list", json!({}));
        let names: Vec<&str> = r["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"relier") && names.contains(&"disposer") && names.contains(&"exporter_pdf"));
        for t in r["result"]["tools"].as_array().unwrap() {
            assert_eq!(t["inputSchema"]["type"], "object", "{}", t["name"]);
        }
        let r = rpc(3, "inconnu", json!({}));
        assert_eq!(r["error"]["code"], -32601);
        let r: Value = serde_json::from_str(&handle_line("pas du json").unwrap()).unwrap();
        assert_eq!(r["error"]["code"], -32700);
    }

    #[test]
    fn build_a_schematic() {
        let d = tmp("schema");
        let f = d.join("plan.board");
        let fs = f.to_str().unwrap();
        assert!(!tool("schema_creer", json!({"fichier": fs})).0);
        assert!(tool("schema_creer", json!({"fichier": fs})).0, "pas d'écrasement par défaut");
        let (_, t) = tool("bloc_ajouter", json!({"fichier": fs, "sorte": "rectangle", "texte": "Caméra 1"}));
        let cam = id_in(&t);
        let (_, t) = tool("bloc_ajouter", json!({"fichier": fs, "sorte": "rectangle", "texte": "Mélangeur", "couleur": "bleu"}));
        let mix = id_in(&t);
        let (_, t) = tool("bloc_ajouter", json!({"fichier": fs, "sorte": "rectangle", "texte": "Projecteur", "a_cote_de": cam, "cote": "bas"}));
        let proj = id_in(&t);
        let (err, t) = tool("relier", json!({"fichier": fs, "de": cam, "vers": mix, "etiquette": "SDI"}));
        assert!(!err, "{t}");
        assert!(!tool("relier", json!({"fichier": fs, "de": mix, "vers": proj, "etiquette": "HDMI"})).0);
        assert!(tool("relier", json!({"fichier": fs, "de": mix, "vers": 999})).0);
        let (err, t) = tool("tableau_ajouter", json!({"fichier": fs, "lignes": [["Appareil", "Prix"], ["Caméra", "1200"], ["Total", "=SOMME(B2:B2)"]]}));
        assert!(!err, "{t}");
        let (err, t) = tool("disposer", json!({"fichier": fs}));
        assert!(!err, "{t}");
        let b = files::load(&f).unwrap();
        let x = |id: Id| b.node(id).unwrap().rect.min.x;
        // Le signal va de gauche à droite.
        assert!(x(cam) < x(mix) && x(mix) < x(proj), "{} {} {}", x(cam), x(mix), x(proj));
        // Rien ne se chevauche.
        for (i, a) in b.nodes.iter().enumerate() {
            for c in &b.nodes[i + 1..] {
                assert!(!a.rect.shrink(1.0).intersects(c.rect), "{} chevauche {}", a.id, c.id);
            }
        }
        let (_, t) = tool("schema_lire", json!({"fichier": fs}));
        assert!(t.contains("Mélangeur") && t.contains("HDMI") && t.contains("\"bleu\"") && t.contains("1200"));
        let (err, _) = tool("modifier", json!({"fichier": fs, "id": cam, "opacite_fond": 40, "ordre": "arriere_plan"}));
        assert!(!err);
        let b = files::load(&f).unwrap();
        assert_eq!(b.nodes[0].id, cam);
        assert!((b.node(cam).unwrap().opacity.fill - 0.4).abs() < 1e-6);
        let (err, t) = tool("supprimer", json!({"fichier": fs, "ids": [proj, 12345]}));
        assert!(!err && t.contains("12345"), "{t}");
        let (err, t) = tool("exporter_pdf", json!({"fichier": fs, "sortie": d.join("plan.pdf").to_str().unwrap()}));
        assert!(!err, "{t}");
        assert!(std::fs::read(d.join("plan.pdf")).unwrap().starts_with(b"%PDF"));
    }

    #[test]
    fn refuses_bad_paths() {
        assert!(tool("schema_lire", json!({"fichier": "relatif.board"})).0);
        assert!(tool("schema_creer", json!({"fichier": "/tmp/x.txt"})).0);
        let d = tmp("ext");
        let f = d.join("a.board");
        tool("schema_creer", json!({"fichier": f.to_str().unwrap()}));
        let (err, t) = tool("exporter_pdf", json!({"fichier": f.to_str().unwrap(), "sortie": d.join("a.board").to_str().unwrap()}));
        assert!(err && t.contains(".pdf"), "on n'écrit un PDF que dans un .pdf");
    }

    #[test]
    fn legend_follows_its_symbol() {
        let mut b = Board::default();
        let key = b.add_asset(&images::tests::png_bytes(10, 10), "image/png");
        let img = b.add_image(key, Rect::from_min_size(pos2(500., 500.), vec2(100., 100.)));
        let lbl = b.add_node(Kind::Text, Rect::from_min_size(pos2(470., 608.), vec2(160., 30.)), [0, 0, 0, 255]);
        let other = b.add_node(Kind::Rect, Rect::from_min_size(pos2(0., 0.), vec2(100., 60.)), [0, 0, 0, 255]);
        b.add_edge(End::Node(other), End::Node(img), [0, 0, 0, 255], EdgeStyle::Elbow);
        disposer(&mut b, &json!({})).unwrap();
        let (i, l) = (b.node(img).unwrap().rect, b.node(lbl).unwrap().rect);
        assert!((l.center().x - i.center().x).abs() < 1.0 && (l.min.y - i.max.y - 8.0).abs() < 1.0, "{i:?} {l:?}");
    }

    #[test]
    fn fiches_and_report_pages() {
        let d = tmp("fiches");
        let f = d.join("reseau.board");
        let fs = f.to_str().unwrap();
        tool("schema_creer", json!({"fichier": fs}));
        let cam = id_in(&tool("bloc_ajouter", json!({"fichier": fs, "sorte": "rectangle", "texte": "Cam"})).1);
        let sw = id_in(&tool("bloc_ajouter", json!({"fichier": fs, "sorte": "rectangle", "texte": "Switch"})).1);
        let e = id_in(&tool("relier", json!({"fichier": fs, "de": cam, "vers": sw, "etiquette": "NDI"})).1);
        let (err, t) = tool("fiche_modifier", json!({"fichier": fs, "id": cam, "champs": {"modele": "AW-UE150", "ip": "10.0.0.300"}}));
        assert!(err && t.contains("IPv4"), "{t}");
        let (err, t) = tool("fiche_modifier", json!({"fichier": fs, "id": cam, "champs": {"modele": "AW-UE150", "fabricant": "Panasonic", "ip": "10.0.0.5", "masque": "/24", "prix": "8900"}, "afficher": ["nom", "ip"]}));
        assert!(!err && t.contains("AW-UE150 1"), "{t}");
        let (_, t) = tool("fiche_modifier", json!({"fichier": fs, "id": sw, "champs": {"ip": "10.0.0.5"}}));
        assert!(t.contains("IP en double"), "{t}");
        assert!(tool("fiche_modifier", json!({"fichier": fs, "id": e, "champs": {"ip": "1.1.1.1"}})).0, "pas d'IP sur une flèche");
        let (err, _) = tool("fiche_modifier", json!({"fichier": fs, "id": e, "champs": {"cable": "Cat6A", "longueur": "30 m", "repere": "R-01"}, "afficher": ["cable"]}));
        assert!(!err);
        let (_, t) = tool("schema_lire", json!({"fichier": fs}));
        assert!(t.contains("alertes_reseau") && t.contains("Cat6A"), "{t}");
        let out = d.join("reseau.pdf");
        let (err, t) = tool("exporter_pdf", json!({"fichier": fs, "sortie": out.to_str().unwrap(), "materiel": true, "connexions": true, "adresses_ip": true, "csv": true}));
        assert!(!err, "{t}");
        let pdf = std::fs::read(&out).unwrap();
        let raw = String::from_utf8_lossy(&pdf);
        assert!(raw.contains("/Count 4"), "schéma + 3 pages");
        let csv = std::fs::read_to_string(d.join("reseau-connexions.csv")).unwrap();
        assert!(csv.contains("R-01;AW-UE150 1;;Switch;;NDI;Cat6A;30 m"), "{csv}");
        assert!(std::fs::read_to_string(d.join("reseau-adresses-ip.csv")).unwrap().contains("IP en double"));
        // Le nom affiché sous l'objet part dans le PDF ; l'étiquette de la flèche aussi.
        let b = files::load(&f).unwrap();
        let svg = export::with_layout(|l| export::to_svg(&b, &[], export::Options::default(), l)).unwrap();
        assert!(svg.contains(">AW-UE150 1</text>") && svg.contains(">IP 10.0.0.5</text>"), "{svg}");
        assert!(svg.contains("NDI · Cat6A"), "{svg}");
    }

    #[test]
    fn agent_stays_in_allowed_folders() {
        let d = tmp("racines");
        let ok = d.join("autorise");
        std::fs::create_dir_all(&ok).unwrap();
        let roots = vec![ok.canonicalize().unwrap()];
        assert!(inside(&roots, &ok.join("plan.board")).is_ok());
        assert!(inside(&roots, &ok.join("sous/dossier/neuf.board")).is_ok(), "dossier pas encore créé");
        assert!(inside(&roots, &d.join("ailleurs.board")).unwrap_err().contains("Extensions"));
        assert!(inside(&roots, &ok.join("../ailleurs.board")).is_err(), "pas de sortie par ..");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&d, ok.join("lien")).unwrap();
            assert!(inside(&roots, &ok.join("lien/ailleurs.board")).is_err(), "pas de sortie par un lien");
        }
        assert!(inside(&[], &d.join("x.board")).is_err(), "dossiers réglés mais introuvables : rien");
    }

    #[test]
    fn links_without_direction() {
        let d = tmp("liens");
        let f = d.join("reseau.board");
        let fs = f.to_str().unwrap();
        tool("schema_creer", json!({"fichier": fs}));
        let a = id_in(&tool("bloc_ajouter", json!({"fichier": fs, "sorte": "rectangle", "texte": "Switch"})).1);
        let c = id_in(&tool("bloc_ajouter", json!({"fichier": fs, "sorte": "rectangle", "texte": "Console"})).1);
        let (err, t) = tool("relier", json!({"fichier": fs, "de": a, "vers": c, "etiquette": "Dante", "pointes": "aucune"}));
        assert!(!err && t.contains("—"), "{t}");
        let e = id_in(&t);
        assert!(tool("relier", json!({"fichier": fs, "de": a, "vers": c, "pointes": "gauche"})).0);
        let (err, _) = tool("modifier", json!({"fichier": fs, "id": e, "pointilles": true}));
        assert!(!err);
        let (_, t) = tool("schema_lire", json!({"fichier": fs}));
        assert!(t.contains("\"pointes\": \"aucune\"") || t.contains("\"pointes\":\"aucune\""), "{t}");
        let b = files::load(&f).unwrap();
        let svg = export::with_layout(|l| export::to_svg(&b, &[], export::Options::default(), l)).unwrap();
        assert!(svg.contains("stroke-dasharray"), "pointillés dans le PDF");
        assert_eq!(svg.matches("<path d=\"M").count(), 1, "un trait, aucune pointe : {svg}");
    }
}
