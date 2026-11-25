//! Fiches des objets et des flèches : nom, modèle, réseau, câblage…
//! et ce qu'on en tire : nom affiché, contrôles, liste du matériel (BOM),
//! tableau des connexions, plan d'adressage IP, fichiers CSV.
//!
//! Aucune dépendance à l'interface : tout est testé en bas du fichier.

use crate::board::{Board, Edge, End, Id, Kind, Node};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Ce que contient un champ : sert aux contrôles de saisie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Text,
    Ip,
    Mask,
    IpList,
    Mac,
    Price,
    Notes,
}

pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    /// Préfixe sur le schéma (vide : la valeur seule).
    pub short: &'static str,
    pub hint: &'static str,
    pub sort: Sort,
}

const fn field(key: &'static str, label: &'static str, short: &'static str, hint: &'static str, sort: Sort) -> Field {
    Field { key, label, short, hint, sort }
}

/// Champs d'un objet, dans l'ordre de la fenêtre et de l'affichage.
pub const NODE_FIELDS: &[Field] = &[
    field("nom", "Nom", "", "vide : modèle + numéro", Sort::Text),
    field("fabricant", "Fabricant", "", "ex. Panasonic", Sort::Text),
    field("modele", "Modèle", "", "ex. AW-UE150", Sort::Text),
    field("emplacement", "Emplacement", "", "ex. régie, plateau cour", Sort::Text),
    field("ip", "Adresse IP", "IP ", "ex. 192.168.10.21", Sort::Ip),
    field("masque", "Masque", "Masque ", "255.255.255.0 ou /24", Sort::Mask),
    field("passerelle", "Passerelle", "GW ", "ex. 192.168.10.1", Sort::Ip),
    field("dns", "DNS", "DNS ", "une ou plusieurs adresses", Sort::IpList),
    field("vlan", "VLAN", "VLAN ", "ex. 10", Sort::Text),
    field("mac", "Adresse MAC", "MAC ", "ex. 00:1A:2B:3C:4D:5E", Sort::Mac),
    field("serie", "N° de série", "S/N ", "", Sort::Text),
    field("prix", "Prix (CHF)", "", "prix unitaire HT", Sort::Price),
    field("notes", "Notes", "", "", Sort::Notes),
];

/// Champs d'une flèche (l'étiquette, elle, reste le texte de la flèche).
pub const EDGE_FIELDS: &[Field] = &[
    field("port_depart", "Port de départ", "", "ex. SDI OUT 1", Sort::Text),
    field("port_arrivee", "Port d'arrivée", "", "ex. IN 3", Sort::Text),
    field("cable", "Câble", "", "ex. SDI 12G, Cat6A", Sort::Text),
    field("longueur", "Longueur", "", "ex. 45 m", Sort::Text),
    field("repere", "Repère", "", "ex. V-012", Sort::Text),
    field("notes", "Notes", "", "", Sort::Notes),
];

fn zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fiche {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub champs: BTreeMap<String, String>,
    /// Champs affichés sur le schéma.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub afficher: BTreeSet<String>,
    /// Numéro donné à la pose (nom par défaut « Modèle N »), figé ensuite.
    #[serde(default, skip_serializing_if = "zero")]
    pub numero: u32,
}

impl Fiche {
    pub fn get(&self, key: &str) -> &str {
        self.champs.get(key).map(|s| s.trim()).unwrap_or("")
    }

    pub fn set(&mut self, key: &str, value: &str) {
        if value.trim().is_empty() {
            self.champs.remove(key);
        } else {
            self.champs.insert(key.to_string(), value.trim().to_string());
        }
    }

    pub fn shows(&self, key: &str) -> bool {
        self.afficher.contains(key)
    }

    pub fn show(&mut self, key: &str, on: bool) {
        if on {
            self.afficher.insert(key.to_string());
        } else {
            self.afficher.remove(key);
        }
    }

    /// Base de la numérotation : le modèle, sinon « Objet ».
    pub fn base(&self) -> String {
        let m = self.get("modele");
        if m.is_empty() { "Objet".to_string() } else { m.to_string() }
    }

    /// Nom de l'objet : le nom saisi, sinon « Modèle N ».
    pub fn name(&self) -> String {
        let n = self.get("nom");
        if !n.is_empty() {
            n.to_string()
        } else if self.numero > 0 {
            format!("{} {}", self.base(), self.numero)
        } else {
            self.base()
        }
    }
}

/// Prochain numéro libre pour la base `base` (« Caméra PTZ » → 3 s'il y a
/// déjà 1 et 2), en ignorant le bloc `except`.
pub fn next_number(b: &Board, base: &str, except: Option<Id>) -> u32 {
    let key = base.to_lowercase();
    b.nodes
        .iter()
        .filter(|n| Some(n.id) != except)
        .filter_map(|n| n.fiche.as_ref())
        .filter(|f| f.base().to_lowercase() == key)
        .map(|f| f.numero)
        .max()
        .unwrap_or(0)
        + 1
}

/// Fiche neuve d'un objet posé depuis la bibliothèque : modèle pré-rempli
/// avec le nom du symbole, numéro suivant, nom affiché.
pub fn for_library_object(b: &Board, object_name: &str) -> Fiche {
    let mut f = Fiche::default();
    f.set("modele", object_name);
    f.numero = next_number(b, &f.base(), None);
    f.show("nom", true);
    f
}

/// Copies (coller, dupliquer) : une fiche dont le numéro est déjà pris
/// reçoit le suivant. (Couper-coller garde donc son numéro.)
pub fn renumber(b: &mut Board, ids: &[Id]) {
    for id in ids {
        let Some((base, num)) = b.node(*id).and_then(|n| n.fiche.as_ref()).map(|f| (f.base(), f.numero)) else { continue };
        let key = base.to_lowercase();
        let taken = num > 0
            && b.nodes.iter().any(|n| n.id != *id && n.fiche.as_ref().is_some_and(|f| f.numero == num && f.base().to_lowercase() == key));
        if !taken {
            continue;
        }
        let num = next_number(b, &base, Some(*id));
        if let Some(f) = b.node_mut(*id).and_then(|n| n.fiche.as_mut()) {
            f.numero = num;
        }
    }
}

/// Nom d'un bloc dans les tableaux : sa fiche, sinon la 1re ligne de son texte.
pub fn node_name(n: &Node) -> String {
    // Fiche sans nom ni modèle (un rectangle « Switch ») : son texte d'abord.
    if let Some(f) = &n.fiche
        && (!f.get("nom").is_empty() || !f.get("modele").is_empty() || n.text.trim().is_empty())
    {
        return f.name();
    }
    let first = n.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let first = first.trim_start_matches(['•', '◦', '▪', '-']).trim();
    if !first.is_empty() {
        return first.to_string();
    }
    let kind = match n.kind {
        Kind::Image => "Image",
        Kind::Table => "Tableau",
        Kind::Text => "Texte",
        _ => "Bloc",
    };
    format!("{kind} n° {}", n.id)
}

/// Lignes affichées sous un objet sur le schéma (texte, en gras ?).
pub fn node_lines(n: &Node) -> Vec<(String, bool)> {
    let Some(f) = &n.fiche else { return Vec::new() };
    NODE_FIELDS
        .iter()
        .filter(|d| f.shows(d.key))
        .filter_map(|d| {
            let v = if d.key == "nom" { f.name() } else { f.get(d.key).replace('\n', " ") };
            (!v.is_empty()).then(|| (format!("{}{}", d.short, v), d.key == "nom"))
        })
        .collect()
}

/// Hauteur approximative des lignes sous un objet (rangement automatique).
pub fn lines_height(n: &Node) -> f32 {
    let k = node_lines(n).len();
    if k == 0 { 0.0 } else { crate::text::FICHE_GAP + k as f32 * crate::text::FICHE_SIZE * 1.25 }
}

/// Texte d'une flèche : l'étiquette, puis les champs cochés de sa fiche.
pub fn edge_text(e: &Edge) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !e.label.trim().is_empty() {
        parts.push(e.label.trim().to_string());
    }
    if let Some(f) = &e.fiche {
        let ports = (f.shows("port_depart") || f.shows("port_arrivee")) && (!f.get("port_depart").is_empty() || !f.get("port_arrivee").is_empty());
        if ports {
            let a = if f.shows("port_depart") { f.get("port_depart") } else { "" };
            let b = if f.shows("port_arrivee") { f.get("port_arrivee") } else { "" };
            parts.push(match (a.is_empty(), b.is_empty()) {
                (false, false) => format!("{a} → {b}"),
                (false, true) => a.to_string(),
                _ => format!("→ {b}"),
            });
        }
        for key in ["cable", "longueur", "repere"] {
            if f.shows(key) && !f.get(key).is_empty() {
                parts.push(f.get(key).to_string());
            }
        }
    }
    parts.join(" · ")
}

// ---------------------------------------------------------------- Contrôles

pub fn parse_ip(s: &str) -> Option<[u8; 4]> {
    let parts: Vec<&str> = s.trim().split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let mut out = [0u8; 4];
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() || p.len() > 3 || !p.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        out[i] = p.parse().ok()?;
    }
    Some(out)
}

/// Longueur de préfixe d'un masque : « 255.255.255.0 », « /24 » ou « 24 ».
pub fn parse_mask(s: &str) -> Option<u8> {
    let t = s.trim().trim_start_matches('/');
    if let Ok(n) = t.parse::<u8>() {
        return (n <= 32).then_some(n);
    }
    let ip = parse_ip(t)?;
    let bits = u32::from_be_bytes(ip);
    let n = bits.leading_ones();
    // Les 1 doivent être contigus.
    (bits.checked_shl(n).unwrap_or(0) == 0).then_some(n as u8)
}

fn parse_mac(s: &str) -> bool {
    let parts: Vec<&str> = s.trim().split([':', '-']).collect();
    parts.len() == 6 && parts.iter().all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Message d'erreur d'une valeur, ou rien si elle convient (vide compris).
pub fn check(sort: Sort, value: &str) -> Option<&'static str> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    match sort {
        Sort::Ip if parse_ip(v).is_none() => Some("adresse IPv4 attendue (4 nombres de 0 à 255)"),
        Sort::Mask if parse_mask(v).is_none() => Some("masque attendu : 255.255.255.0 ou /24"),
        Sort::IpList if v.split([',', ';', ' ']).filter(|p| !p.is_empty()).any(|p| parse_ip(p).is_none()) => {
            Some("adresses IPv4 séparées par des virgules")
        }
        Sort::Mac if !parse_mac(v) => Some("6 paires hexadécimales, ex. 00:1A:2B:3C:4D:5E"),
        Sort::Price if crate::table::parse_number(v).is_none() => Some("nombre attendu, ex. 2400 ou 1'200.50"),
        _ => None,
    }
}

/// Masque écrit des deux façons : « 255.255.255.0 /24 ».
pub fn mask_text(s: &str) -> String {
    match parse_mask(s) {
        Some(p) => {
            let m = if p == 0 { 0 } else { u32::MAX << (32 - p as u32) };
            let [a, b, c, d] = m.to_be_bytes();
            format!("{a}.{b}.{c}.{d} /{p}")
        }
        None => s.trim().to_string(),
    }
}

/// Même réseau ? (IP, IP, longueur de préfixe)
fn same_net(a: [u8; 4], b: [u8; 4], prefix: u8) -> bool {
    let m = if prefix == 0 { 0 } else { u32::MAX << (32 - prefix as u32) };
    u32::from_be_bytes(a) & m == u32::from_be_bytes(b) & m
}

/// Remarques réseau sur la fiche `f` du bloc `id` (qui peut être un
/// brouillon pas encore enregistré) : IP en double, passerelle hors réseau.
pub fn remarks_for(b: &Board, id: Id, f: &Fiche) -> Vec<String> {
    let mut out = Vec::new();
    let Some(ip) = parse_ip(f.get("ip")) else { return out };
    let twins: Vec<String> = b
        .nodes
        .iter()
        .filter(|m| m.id != id && m.fiche.as_ref().and_then(|g| parse_ip(g.get("ip"))) == Some(ip))
        .map(node_name)
        .collect();
    if !twins.is_empty() {
        out.push(format!("IP en double avec {}", twins.join(", ")));
    }
    if let (Some(gw), Some(p)) = (parse_ip(f.get("passerelle")), parse_mask(f.get("masque")))
        && !same_net(ip, gw, p)
    {
        out.push("passerelle hors du réseau".into());
    }
    out
}

/// Remarques réseau de tous les objets.
pub fn network_remarks(b: &Board) -> HashMap<Id, Vec<String>> {
    b.nodes
        .iter()
        .filter_map(|n| Some((n.id, remarks_for(b, n.id, n.fiche.as_ref()?))))
        .filter(|(_, r)| !r.is_empty())
        .collect()
}

// ---------------------------------------------------------------- Tableaux

/// Un tableau prêt à mettre en page (PDF) ou à écrire (CSV).
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub title: &'static str,
    pub file_suffix: &'static str,
    pub headers: Vec<&'static str>,
    pub rows: Vec<Vec<String>>,
    /// Ligne de total, en gras, si elle a un sens.
    pub total: Option<Vec<String>>,
    /// Lignes à signaler (en rouge).
    pub flagged: Vec<usize>,
    /// Colonnes de nombres (alignées à droite).
    pub numeric: Vec<usize>,
    /// Remarque sous le titre (ce qui manque, ce qui n'est pas compté).
    pub note: Option<String>,
    /// Message quand il n'y a aucune ligne.
    pub empty: &'static str,
}

fn equipment(b: &Board) -> impl Iterator<Item = &Node> {
    b.nodes.iter().filter(|n| n.fiche.is_some())
}

/// Liste du matériel, regroupée par fabricant et modèle.
pub fn bom(b: &Board) -> Report {
    struct Group {
        fabricant: String,
        modele: String,
        names: Vec<String>,
        places: BTreeSet<String>,
        prices: Vec<f64>,
        count: usize,
    }
    let mut groups: Vec<Group> = Vec::new();
    for n in equipment(b) {
        let f = n.fiche.as_ref().expect("filtré");
        let (fab, model) = (f.get("fabricant").to_string(), if f.get("modele").is_empty() { "—".to_string() } else { f.get("modele").to_string() });
        let g = match groups.iter_mut().position(|g| g.fabricant.to_lowercase() == fab.to_lowercase() && g.modele.to_lowercase() == model.to_lowercase()) {
            Some(i) => &mut groups[i],
            None => {
                groups.push(Group { fabricant: fab, modele: model, names: Vec::new(), places: BTreeSet::new(), prices: Vec::new(), count: 0 });
                groups.last_mut().expect("vient d'être ajouté")
            }
        };
        g.count += 1;
        g.names.push(node_name(n));
        if !f.get("emplacement").is_empty() {
            g.places.insert(f.get("emplacement").to_string());
        }
        if let Some(p) = crate::table::parse_number(f.get("prix")) {
            g.prices.push(p);
        }
    }
    groups.sort_by_key(|g| (g.fabricant.to_lowercase(), g.modele.to_lowercase()));
    let any_price = groups.iter().any(|g| !g.prices.is_empty());
    let mut grand = 0.0;
    let rows: Vec<Vec<String>> = groups
        .iter()
        .map(|g| {
            let mut r = vec![g.count.to_string(), g.fabricant.clone(), g.modele.clone(), g.names.join(", "), g.places.iter().cloned().collect::<Vec<_>>().join(", ")];
            if any_price {
                let total: f64 = g.prices.iter().sum();
                grand += total;
                let same = g.prices.windows(2).all(|w| (w[0] - w[1]).abs() < 1e-9);
                let unit = match g.prices.first() {
                    Some(p) if same && g.prices.len() == g.count => crate::table::format_num(*p),
                    Some(_) => "variable".into(),
                    None => String::new(),
                };
                r.push(unit);
                r.push(if g.prices.is_empty() { String::new() } else { crate::table::format_num(total) });
            }
            r
        })
        .collect();
    let mut headers = vec!["Qté", "Fabricant", "Modèle", "Noms", "Emplacement"];
    let mut numeric = vec![0];
    let total = if any_price {
        headers.extend(["Prix unitaire", "Total"]);
        numeric.extend([5, 6]);
        let count: usize = groups.iter().map(|g| g.count).sum();
        Some(vec![count.to_string(), "Total".into(), String::new(), String::new(), String::new(), String::new(), crate::table::format_num(grand)])
    } else {
        None
    };
    let bare = b.nodes.iter().filter(|n| n.kind == Kind::Image && n.fiche.is_none()).count();
    let note = (bare > 0).then(|| format!("{bare} image(s) sans fiche ne sont pas comptée(s) : double-clic dessus pour en remplir une."));
    Report {
        title: "Liste du matériel",
        file_suffix: "materiel",
        headers,
        rows,
        total,
        flagged: Vec::new(),
        numeric,
        note,
        empty: "Aucun objet n'a de fiche.",
    }
}

/// Bloc au bout d'une extrémité de flèche (une branche remonte à sa source).
fn end_node(b: &Board, end: &End, depth: u8) -> Option<Id> {
    match end {
        End::Node(id) | End::Pin { id, .. } => Some(*id),
        End::Edge { id, .. } if depth < 8 => {
            let e = b.edges.iter().find(|e| e.id == *id)?;
            end_node(b, &e.from, depth + 1)
        }
        _ => None,
    }
}

/// Liste de câblage : une ligne par flèche.
pub fn connections(b: &Board) -> Report {
    let name = |end: &End| end_node(b, end, 0).and_then(|id| b.node(id)).map(node_name).unwrap_or_else(|| "—".into());
    let mut rows: Vec<Vec<String>> = b
        .edges
        .iter()
        .map(|e| {
            let f = e.fiche.clone().unwrap_or_default();
            vec![
                f.get("repere").to_string(),
                name(&e.from),
                f.get("port_depart").to_string(),
                name(&e.to),
                f.get("port_arrivee").to_string(),
                e.label.trim().to_string(),
                f.get("cable").to_string(),
                f.get("longueur").to_string(),
            ]
        })
        .collect();
    rows.sort_by(|a, c| (a[1].to_lowercase(), a[3].to_lowercase(), a[0].clone()).cmp(&(c[1].to_lowercase(), c[3].to_lowercase(), c[0].clone())));
    Report {
        title: "Tableau des connexions",
        file_suffix: "connexions",
        headers: vec!["Repère", "De", "Port", "Vers", "Port", "Signal", "Câble", "Longueur"],
        rows,
        total: None,
        flagged: Vec::new(),
        numeric: Vec::new(),
        note: None,
        empty: "Aucune flèche.",
    }
}

/// Plan d'adressage : les objets qui ont au moins une donnée réseau.
pub fn ip_plan(b: &Board) -> Report {
    let remarks = network_remarks(b);
    let mut items: Vec<(&Node, Option<[u8; 4]>)> = equipment(b)
        .filter(|n| {
            let f = n.fiche.as_ref().expect("filtré");
            ["ip", "masque", "passerelle", "dns", "vlan", "mac"].iter().any(|k| !f.get(k).is_empty())
        })
        .map(|n| (n, parse_ip(n.fiche.as_ref().expect("filtré").get("ip"))))
        .collect();
    // Par adresse croissante ; sans adresse à la fin.
    items.sort_by_key(|(n, ip)| (ip.is_none(), ip.map(u32::from_be_bytes), node_name(n).to_lowercase()));
    let mut flagged = Vec::new();
    let rows = items
        .iter()
        .enumerate()
        .map(|(i, (n, _))| {
            let f = n.fiche.as_ref().expect("filtré");
            let rem = remarks.get(&n.id).map(|v| v.join(" ; ")).unwrap_or_default();
            if !rem.is_empty() {
                flagged.push(i);
            }
            vec![
                node_name(n),
                f.get("ip").to_string(),
                mask_text(f.get("masque")),
                f.get("passerelle").to_string(),
                f.get("dns").to_string(),
                f.get("vlan").to_string(),
                f.get("mac").to_string(),
                f.get("emplacement").to_string(),
                rem,
            ]
        })
        .collect();
    Report {
        title: "Plan d'adressage IP",
        file_suffix: "adresses-ip",
        headers: vec!["Nom", "IP", "Masque", "Passerelle", "DNS", "VLAN", "MAC", "Emplacement", "Remarque"],
        rows,
        total: None,
        flagged,
        numeric: vec![5],
        note: None,
        empty: "Aucune adresse renseignée dans les fiches.",
    }
}

/// CSV pour Excel en français : séparateur « ; », UTF-8 avec BOM, fins de
/// ligne Windows.
pub fn to_csv(r: &Report) -> String {
    let cell = |s: &str| {
        if s.contains([';', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
    };
    let mut out = String::from("\u{feff}");
    // Nombres sans séparateur de milliers (1'200 → 1200) : Excel les reconnaît.
    let line = |cells: Vec<String>| {
        cells
            .iter()
            .enumerate()
            .map(|(i, c)| if r.numeric.contains(&i) && crate::table::parse_number(c).is_some() { cell(&c.replace(['\'', '’'], "")) } else { cell(c) })
            .collect::<Vec<_>>()
            .join(";")
            + "\r\n"
    };
    out += &line(r.headers.iter().map(|h| h.to_string()).collect());
    for row in &r.rows {
        out += &line(row.clone());
    }
    if let Some(t) = &r.total {
        out += &line(t.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::EdgeStyle;
    use egui::{Rect, pos2, vec2};

    fn obj(b: &mut Board, model: &str) -> Id {
        let id = b.add_node(Kind::Rect, Rect::from_min_size(pos2(0., 0.), vec2(100., 60.)), [0, 0, 0, 255]);
        let f = for_library_object(b, model);
        b.node_mut(id).unwrap().fiche = Some(f);
        id
    }

    fn set(b: &mut Board, id: Id, k: &str, v: &str) {
        b.node_mut(id).unwrap().fiche.as_mut().unwrap().set(k, v);
    }

    #[test]
    fn default_names_are_numbered_per_model_and_frozen() {
        let mut b = Board::default();
        let c1 = obj(&mut b, "Caméra PTZ");
        let c2 = obj(&mut b, "Caméra PTZ");
        let m = obj(&mut b, "Mélangeur vidéo");
        let c3 = obj(&mut b, "caméra ptz");
        let name = |b: &Board, id| b.node(id).unwrap().fiche.as_ref().unwrap().name();
        assert_eq!(name(&b, c1), "Caméra PTZ 1");
        assert_eq!(name(&b, c2), "Caméra PTZ 2");
        assert_eq!(name(&b, m), "Mélangeur vidéo 1");
        assert_eq!(name(&b, c3), "caméra ptz 3", "même modèle, casse différente");
        // Supprimer la 2 ne renumérote pas la 3.
        b.delete_nodes(&[c2]);
        assert_eq!(name(&b, c3), "caméra ptz 3");
        set(&mut b, c1, "nom", "Cam cour");
        assert_eq!(name(&b, c1), "Cam cour");
        // Une copie reçoit un nouveau numéro.
        let copy = b.duplicate(&[c3], vec2(20., 20.));
        assert_eq!(name(&b, copy[0]), "caméra ptz 4");
    }

    #[test]
    fn checks() {
        assert_eq!(check(Sort::Ip, "192.168.1.10"), None);
        assert!(check(Sort::Ip, "192.168.1.256").is_some());
        assert!(check(Sort::Ip, "192.168.1").is_some());
        assert_eq!(parse_mask("255.255.255.0"), Some(24));
        assert_eq!(parse_mask("/16"), Some(16));
        assert_eq!(parse_mask("255.0.255.0"), None);
        assert_eq!(mask_text("/24"), "255.255.255.0 /24");
        assert_eq!(check(Sort::IpList, "8.8.8.8, 1.1.1.1"), None);
        assert!(check(Sort::IpList, "8.8.8.8, dns").is_some());
        assert_eq!(check(Sort::Mac, "00:1a:2B:3c:4d:5e"), None);
        assert!(check(Sort::Mac, "001a2b3c4d5e").is_some());
        assert_eq!(check(Sort::Price, "1'200.50"), None);
        assert_eq!(check(Sort::Ip, ""), None, "vide accepté");
    }

    #[test]
    fn network_problems_are_reported() {
        let mut b = Board::default();
        let a = obj(&mut b, "Caméra PTZ");
        let c = obj(&mut b, "Caméra PTZ");
        let d = obj(&mut b, "Switch");
        for (id, ip) in [(a, "10.0.0.5"), (c, "10.0.0.5"), (d, "10.0.1.2")] {
            set(&mut b, id, "ip", ip);
            set(&mut b, id, "masque", "/24");
            set(&mut b, id, "passerelle", "10.0.0.1");
        }
        let r = network_remarks(&b);
        assert!(r[&a][0].contains("Caméra PTZ 2"));
        assert!(r[&d].iter().any(|m| m.contains("passerelle")));
        let plan = ip_plan(&b);
        assert_eq!(plan.rows[0][1], "10.0.0.5");
        assert_eq!(plan.rows[2][0], "Switch 1");
        assert_eq!(plan.flagged, vec![0, 1, 2]);
    }

    #[test]
    fn bill_of_materials() {
        let mut b = Board::default();
        let a = obj(&mut b, "Caméra PTZ");
        let c = obj(&mut b, "Caméra PTZ");
        let m = obj(&mut b, "ATEM 2 M/E");
        for id in [a, c] {
            set(&mut b, id, "fabricant", "Panasonic");
            set(&mut b, id, "prix", "2400");
            set(&mut b, id, "emplacement", "Plateau");
        }
        set(&mut b, m, "fabricant", "Blackmagic");
        set(&mut b, m, "prix", "1'200.50");
        // Un rectangle sans fiche (une zone) n'est pas du matériel.
        b.add_node(Kind::Rect, Rect::from_min_size(pos2(0., 0.), vec2(10., 10.)), [0; 4]);
        let r = bom(&b);
        assert_eq!(r.rows.len(), 2);
        assert_eq!(r.rows[0][1], "Blackmagic");
        assert_eq!(r.rows[1], vec!["2", "Panasonic", "Caméra PTZ", "Caméra PTZ 1, Caméra PTZ 2", "Plateau", "2'400", "4'800"]);
        assert_eq!(r.total.as_ref().unwrap()[6], "6'000.50");
        let csv = to_csv(&r);
        assert!(csv.starts_with("\u{feff}Qté;Fabricant;Modèle"));
        assert!(!csv.contains("\"Caméra PTZ 1, Caméra PTZ 2\""), "virgule sans guillemets : le séparateur est ;");
        assert!(csv.ends_with("6000.50\r\n"), "{csv}");
    }

    #[test]
    fn connections_and_edge_text() {
        let mut b = Board::default();
        let cam = obj(&mut b, "Caméra PTZ");
        let atem = obj(&mut b, "ATEM");
        let e = b.add_edge(End::Node(cam), End::Node(atem), [0; 4], EdgeStyle::Elbow);
        let edge = b.edge_mut(e).unwrap();
        edge.label = "SDI".into();
        let mut f = Fiche::default();
        f.set("port_depart", "SDI OUT");
        f.set("port_arrivee", "IN 3");
        f.set("longueur", "45 m");
        f.set("repere", "V-012");
        f.show("port_arrivee", true);
        f.show("longueur", true);
        edge.fiche = Some(f);
        assert_eq!(edge_text(b.edges.last().unwrap()), "SDI · → IN 3 · 45 m");
        let r = connections(&b);
        assert_eq!(r.rows[0], vec!["V-012", "Caméra PTZ 1", "SDI OUT", "ATEM 1", "IN 3", "SDI", "", "45 m"]);
        // Branche : le départ est celui de la flèche mère.
        let br = b.add_edge(End::Edge { id: e, t: 0.5 }, End::Node(atem), [0; 4], EdgeStyle::Elbow);
        let r = connections(&b);
        assert!(r.rows.iter().any(|row| row[1] == "Caméra PTZ 1" && row[3] == "ATEM 1" && row[5].is_empty()), "{br}");
    }

    #[test]
    fn lines_under_an_object() {
        let mut b = Board::default();
        let c = obj(&mut b, "Caméra PTZ");
        set(&mut b, c, "ip", "10.0.0.5");
        b.node_mut(c).unwrap().fiche.as_mut().unwrap().show("ip", true);
        b.node_mut(c).unwrap().fiche.as_mut().unwrap().show("dns", true); // vide : rien
        assert_eq!(node_lines(b.node(c).unwrap()), vec![("Caméra PTZ 1".to_string(), true), ("IP 10.0.0.5".to_string(), false)]);
    }
}
