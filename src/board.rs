//! Modèle de données du tableau : éléments, flèches, historique, caméra.
//!
//! Ce module ne dessine rien. Il est indépendant de l'interface, ce qui
//! permet de le tester (voir les tests en bas du fichier).

use egui::{Pos2, Rect, Vec2, vec2};
use crate::route::{self, Side};
use serde::{Deserialize, Serialize};

pub type Id = u64;

/// Version du format de fichier. À incrémenter si la structure change.
pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Sticky,
    Rect,
    Ellipse,
    Text,
}

impl Kind {
    /// Taille par défaut quand on crée l'élément d'un simple clic.
    pub fn default_size(self) -> Vec2 {
        match self {
            Kind::Sticky => vec2(180.0, 180.0),
            Kind::Rect => vec2(200.0, 120.0),
            Kind::Ellipse => vec2(160.0, 120.0),
            Kind::Text => vec2(220.0, 40.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: Id,
    pub kind: Kind,
    /// Position et taille en coordonnées "monde" (indépendantes du zoom).
    pub rect: Rect,
    pub text: String,
    /// RGBA
    pub color: [u8; 4],
}

impl Node {
    pub fn contains(&self, p: Pos2) -> bool {
        match self.kind {
            Kind::Ellipse => {
                let c = self.rect.center();
                let r = self.rect.size() / 2.0;
                if r.x <= 0.0 || r.y <= 0.0 {
                    return false;
                }
                let d = (p - c) / r;
                d.x * d.x + d.y * d.y <= 1.0
            }
            _ => self.rect.contains(p),
        }
    }
}

/// Extrémité d'une flèche : attachée à un élément, ou libre.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum End {
    Node(Id),
    Point(Pos2),
}

/// Forme du tracé d'une flèche.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EdgeStyle {
    /// Angles droits, côtés choisis automatiquement.
    #[default]
    Elbow,
    /// Ligne droite de bord à bord.
    Straight,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub id: Id,
    pub from: End,
    pub to: End,
    pub color: [u8; 4],
    /// Absent des fichiers de la version 0.1 : coudé par défaut.
    #[serde(default)]
    pub style: EdgeStyle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub version: u32,
    pub next_id: Id,
    /// Ordre = ordre d'affichage (le dernier est au-dessus).
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

impl Default for Board {
    fn default() -> Self {
        Self { version: FORMAT_VERSION, next_id: 1, nodes: Vec::new(), edges: Vec::new() }
    }
}

impl Board {
    fn alloc_id(&mut self) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn add_node(&mut self, kind: Kind, rect: Rect, color: [u8; 4]) -> Id {
        let id = self.alloc_id();
        self.nodes.push(Node { id, kind, rect, text: String::new(), color });
        id
    }

    pub fn add_edge(&mut self, from: End, to: End, color: [u8; 4], style: EdgeStyle) -> Id {
        let id = self.alloc_id();
        self.edges.push(Edge { id, from, to, color, style });
        id
    }

    pub fn node(&self, id: Id) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: Id) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    /// Élément le plus haut sous le point.
    pub fn node_at(&self, p: Pos2) -> Option<Id> {
        self.nodes.iter().rev().find(|n| n.contains(p)).map(|n| n.id)
    }

    /// Flèche la plus proche du point, à moins de `tolerance` unités monde.
    pub fn edge_at(&self, p: Pos2, tolerance: f32) -> Option<Id> {
        let routes = route::route_all(self);
        self.edges
            .iter()
            .rev()
            .filter_map(|e| {
                let path = routes.get(&e.id)?;
                let d = route::dist_to_polyline(p, path);
                (d <= tolerance).then_some((e.id, d))
            })
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(id, _)| id)
    }

    pub fn nodes_in(&self, area: Rect) -> Vec<Id> {
        self.nodes.iter().filter(|n| area.intersects(n.rect)).map(|n| n.id).collect()
    }

    /// Tracé isolé d'une flèche (les tests s'en servent).
    #[cfg(test)]
    pub fn edge_route(&self, e: &Edge) -> Option<Vec<Pos2>> {
        route::route(self, e.from, e.to, e.style)
    }

    /// Emplacement libre pour un nouvel élément de même taille, du côté `side`
    /// de l'élément `id`, à `gap` de distance. Décale perpendiculairement
    /// tant que la place est prise.
    pub fn next_slot(&self, id: Id, side: Side, gap: f32) -> Option<Rect> {
        let src = self.node(id)?.rect;
        let size = src.size();
        let n = side.normal();
        let base = src.translate(vec2(n.x * (size.x + gap), n.y * (size.y + gap)));
        let perp = vec2(n.y.abs(), n.x.abs());
        let step = perp * ((perp.x * size.x + perp.y * size.y) + gap * 0.5);
        let free = |r: Rect| !self.nodes.iter().any(|o| o.rect.expand(gap * 0.25).intersects(r));
        (0..12)
            .map(|k: i32| {
                // 0, +1, -1, +2, -2, ...
                let m = if k % 2 == 1 { (k + 1) / 2 } else { -(k / 2) };
                base.translate(step * m as f32)
            })
            .find(|r| free(*r))
            .or(Some(base))
    }

    /// Crée l'élément suivant (même type et couleur) relié par une flèche.
    /// Renvoie (nouvel élément, nouvelle flèche).
    pub fn spawn_next(&mut self, id: Id, side: Side, gap: f32, edge_color: [u8; 4]) -> Option<(Id, Id)> {
        let rect = self.next_slot(id, side, gap)?;
        let (kind, color) = self.node(id).map(|n| (n.kind, n.color))?;
        let new = self.add_node(kind, rect, color);
        let edge = self.add_edge(End::Node(id), End::Node(new), edge_color, EdgeStyle::Elbow);
        Some((new, edge))
    }

    /// Supprime des éléments et toutes les flèches qui y sont attachées.
    pub fn delete_nodes(&mut self, ids: &[Id]) {
        self.nodes.retain(|n| !ids.contains(&n.id));
        self.edges.retain(|e| {
            let gone = |end: End| matches!(end, End::Node(id) if ids.contains(&id));
            !gone(e.from) && !gone(e.to)
        });
    }

    pub fn delete_edge(&mut self, id: Id) {
        self.edges.retain(|e| e.id != id);
    }

    pub fn bring_to_front(&mut self, ids: &[Id]) {
        let (mut front, back): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.nodes).into_iter().partition(|n| ids.contains(&n.id));
        self.nodes = back;
        self.nodes.append(&mut front);
    }

    /// Duplique des éléments (et les flèches entre eux), décalés de `offset`.
    /// Renvoie les nouveaux identifiants.
    pub fn duplicate(&mut self, ids: &[Id], offset: Vec2) -> Vec<Id> {
        let mut map = std::collections::HashMap::new();
        let originals: Vec<Node> = self.nodes.iter().filter(|n| ids.contains(&n.id)).cloned().collect();
        for mut n in originals {
            let new_id = self.alloc_id();
            map.insert(n.id, new_id);
            n.id = new_id;
            n.rect = n.rect.translate(offset);
            self.nodes.push(n);
        }
        let inner: Vec<Edge> = self
            .edges
            .iter()
            .filter(|e| matches!((e.from, e.to), (End::Node(a), End::Node(b)) if map.contains_key(&a) && map.contains_key(&b)))
            .cloned()
            .collect();
        for e in inner {
            let remap = |end: End| match end {
                End::Node(id) => End::Node(map[&id]),
                p => p,
            };
            self.add_edge(remap(e.from), remap(e.to), e.color, e.style);
        }
        ids.iter().filter_map(|id| map.get(id).copied()).collect()
    }

    /// Même contenu visible (ignore le compteur interne d'identifiants).
    pub fn same_content(&self, other: &Board) -> bool {
        self.nodes == other.nodes && self.edges == other.edges
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("la sérialisation d'un Board ne peut pas échouer")
    }

    pub fn from_json(s: &str) -> Result<Self, String> {
        let b: Board = serde_json::from_str(s).map_err(|e| format!("Fichier illisible : {e}"))?;
        if b.version > FORMAT_VERSION {
            return Err(format!(
                "Ce fichier vient d'une version plus récente (format {}, cette app lit le format {FORMAT_VERSION}).",
                b.version
            ));
        }
        // Protège contre un fichier modifié à la main avec des ids incohérents.
        let max = b.nodes.iter().map(|n| n.id).chain(b.edges.iter().map(|e| e.id)).max().unwrap_or(0);
        Ok(Board { next_id: b.next_id.max(max + 1), ..b })
    }
}

pub fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-9 {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// Rectangle normalisé à partir de deux coins quelconques.
pub fn rect_from_points(a: Pos2, b: Pos2) -> Rect {
    Rect::from_two_pos(a, b)
}

// ---------------------------------------------------------------- Historique

/// Annuler / rétablir par instantanés complets. Simple et fiable ;
/// suffisant tant qu'un tableau fait moins de quelques milliers d'éléments.
#[derive(Default)]
pub struct History {
    undo: Vec<Board>,
    redo: Vec<Board>,
}

const HISTORY_LIMIT: usize = 200;

impl History {
    /// À appeler avec l'état AVANT une modification.
    pub fn push(&mut self, before: Board) {
        if self.undo.last() == Some(&before) {
            return;
        }
        self.undo.push(before);
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self, current: &mut Board) -> bool {
        match self.undo.pop() {
            Some(prev) => {
                self.redo.push(std::mem::replace(current, prev));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self, current: &mut Board) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(current, next));
                true
            }
            None => false,
        }
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

// ---------------------------------------------------------------- Caméra

/// écran = origine_canvas + offset + monde * zoom
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub offset: Vec2,
    pub zoom: f32,
}

pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 8.0;

impl Default for Camera {
    fn default() -> Self {
        Self { offset: Vec2::ZERO, zoom: 1.0 }
    }
}

impl Camera {
    pub fn to_screen(self, origin: Pos2, p: Pos2) -> Pos2 {
        origin + self.offset + p.to_vec2() * self.zoom
    }

    pub fn to_world(self, origin: Pos2, s: Pos2) -> Pos2 {
        ((s - origin - self.offset) / self.zoom).to_pos2()
    }

    pub fn rect_to_screen(self, origin: Pos2, r: Rect) -> Rect {
        Rect::from_min_max(self.to_screen(origin, r.min), self.to_screen(origin, r.max))
    }

    /// Zoome en gardant fixe le point du monde situé sous `screen_pos`.
    pub fn zoom_at(&mut self, origin: Pos2, screen_pos: Pos2, factor: f32) {
        let world = self.to_world(origin, screen_pos);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.offset = screen_pos - origin - world.to_vec2() * self.zoom;
    }

    /// Centre la vue sur `world` dans un canvas de taille `size`.
    pub fn center_on(&mut self, world: Pos2, size: Vec2) {
        self.offset = size / 2.0 - world.to_vec2() * self.zoom;
    }
}

// ---------------------------------------------------------------- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn p(x: f32, y: f32) -> Pos2 {
        pos2(x, y)
    }

    const Y: [u8; 4] = [255, 230, 120, 255];

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(p(x, y), vec2(w, h))
    }

    #[test]
    fn topmost_node_wins() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 100., 100.), Y);
        let c = b.add_node(Kind::Sticky, r(50., 50., 100., 100.), Y);
        assert_eq!(b.node_at(p(75., 75.)), Some(c));
        assert_eq!(b.node_at(p(10., 10.)), Some(a));
        assert_eq!(b.node_at(p(500., 500.)), None);
        b.bring_to_front(&[a]);
        assert_eq!(b.node_at(p(75., 75.)), Some(a));
    }

    #[test]
    fn ellipse_corners_are_outside() {
        let mut b = Board::default();
        b.add_node(Kind::Ellipse, r(0., 0., 100., 100.), Y);
        assert!(b.node_at(p(50., 50.)).is_some());
        assert!(b.node_at(p(3., 3.)).is_none(), "le coin du rectangle englobant n'est pas dans l'ellipse");
    }

    #[test]
    fn deleting_node_removes_attached_edges() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 10., 10.), Y);
        let c = b.add_node(Kind::Rect, r(100., 0., 10., 10.), Y);
        b.add_edge(End::Node(a), End::Node(c), Y, EdgeStyle::Elbow);
        b.add_edge(End::Point(p(0., 200.)), End::Point(p(50., 200.)), Y, EdgeStyle::Elbow);
        b.delete_nodes(&[a]);
        assert_eq!(b.nodes.len(), 1);
        assert_eq!(b.edges.len(), 1, "seule la flèche libre doit rester");
    }

    #[test]
    fn edge_is_clipped_to_borders() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 100., 100.), Y);
        let c = b.add_node(Kind::Rect, r(300., 0., 100., 100.), Y);
        let e = b.add_edge(End::Node(a), End::Node(c), Y, EdgeStyle::Straight);
        let path = b.edge_route(b.edges.iter().find(|x| x.id == e).unwrap()).unwrap();
        let (s, t) = (path[0], path[1]);
        assert!((s.x - 100.).abs() < 0.01 && (s.y - 50.).abs() < 0.01, "{s:?}");
        assert!((t.x - 300.).abs() < 0.01 && (t.y - 50.).abs() < 0.01, "{t:?}");
        assert_eq!(b.edge_at(p(200., 52.), 5.), Some(e));
        assert_eq!(b.edge_at(p(200., 80.), 5.), None);
    }

    #[test]
    fn ellipse_clip_lands_on_ellipse() {
        let n = Node { id: 1, kind: Kind::Ellipse, rect: r(0., 0., 200., 100.), text: String::new(), color: Y };
        let q = route::clip_to_border(&n, n.rect.center(), p(1000., 400.));
        let d = (q - n.rect.center()) / vec2(100., 50.);
        assert!((d.x * d.x + d.y * d.y - 1.0).abs() < 1e-3);
    }

    #[test]
    fn json_roundtrip_and_id_repair() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Sticky, r(1., 2., 3., 4.), Y);
        b.node_mut(a).unwrap().text = "Accents éàü & \"guillemets\"\nligne 2".into();
        b.add_edge(End::Node(a), End::Point(p(9., 9.)), Y, EdgeStyle::Elbow);
        let back = Board::from_json(&b.to_json()).unwrap();
        assert_eq!(back, b);

        let mut broken = b.clone();
        broken.next_id = 1;
        let fixed = Board::from_json(&broken.to_json()).unwrap();
        assert!(fixed.next_id > 2, "les nouveaux ids ne doivent pas entrer en collision");
    }

    #[test]
    fn rejects_garbage_and_future_versions() {
        assert!(Board::from_json("pas du json").is_err());
        let future = Board { version: FORMAT_VERSION + 1, ..Board::default() };
        assert!(Board::from_json(&future.to_json()).is_err());
    }

    #[test]
    fn duplicate_copies_inner_edges_only() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 10., 10.), Y);
        let c = b.add_node(Kind::Rect, r(50., 0., 10., 10.), Y);
        let outside = b.add_node(Kind::Rect, r(200., 0., 10., 10.), Y);
        b.add_edge(End::Node(a), End::Node(c), Y, EdgeStyle::Elbow);
        b.add_edge(End::Node(c), End::Node(outside), Y, EdgeStyle::Elbow);
        let new = b.duplicate(&[a, c], vec2(20., 20.));
        assert_eq!(new.len(), 2);
        assert_eq!(b.nodes.len(), 5);
        assert_eq!(b.edges.len(), 3, "seule la flèche interne est dupliquée");
        assert_eq!(b.node(new[0]).unwrap().rect.min, p(20., 20.));
    }

    #[test]
    fn create_then_delete_is_same_content() {
        let mut b = Board::default();
        let before = b.clone();
        let id = b.add_node(Kind::Text, r(0., 0., 1., 1.), Y);
        b.delete_nodes(&[id]);
        assert_ne!(before, b, "le compteur d'ids a avancé");
        assert!(before.same_content(&b));
    }

    #[test]
    fn old_files_without_style_load_as_elbow() {
        let json = r#"{"version":1,"next_id":3,"nodes":[],"edges":[{"id":2,"from":{"Point":{"x":0.0,"y":0.0}},"to":{"Point":{"x":5.0,"y":5.0}},"color":[0,0,0,255]}]}"#;
        let b = Board::from_json(json).unwrap();
        assert_eq!(b.edges[0].style, EdgeStyle::Elbow);
    }

    #[test]
    fn spawn_next_places_a_linked_copy_without_overlap() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Sticky, r(0., 0., 100., 100.), Y);
        // La place naturelle à droite est déjà prise.
        b.add_node(Kind::Rect, r(200., 0., 100., 100.), Y);
        let (n, e) = b.spawn_next(a, Side::Right, 100., Y).unwrap();
        let new = b.node(n).unwrap().clone();
        assert_eq!(new.kind, Kind::Sticky);
        assert_eq!(new.rect.size(), vec2(100., 100.));
        assert!(new.rect.min.x >= 200., "doit rester à droite");
        for o in b.nodes.iter().filter(|o| o.id != n) {
            assert!(!o.rect.intersects(new.rect), "chevauche {:?}", o.rect);
        }
        let edge = b.edges.iter().find(|x| x.id == e).unwrap();
        assert_eq!((edge.from, edge.to), (End::Node(a), End::Node(n)));

        let (up, _) = b.spawn_next(a, Side::Top, 100., Y).unwrap();
        assert!(b.node(up).unwrap().rect.max.y <= -100. + 0.01);
    }

    #[test]
    fn undo_redo() {
        let mut b = Board::default();
        let mut h = History::default();
        assert!(!h.undo(&mut b));
        h.push(b.clone());
        b.add_node(Kind::Rect, r(0., 0., 1., 1.), Y);
        h.push(b.clone());
        b.add_node(Kind::Rect, r(0., 0., 1., 1.), Y);
        assert!(h.undo(&mut b));
        assert_eq!(b.nodes.len(), 1);
        assert!(h.undo(&mut b));
        assert_eq!(b.nodes.len(), 0);
        assert!(h.redo(&mut b));
        assert_eq!(b.nodes.len(), 1);
        // Une nouvelle action efface le "rétablir".
        h.push(b.clone());
        b.nodes.clear();
        assert!(!h.can_redo());
    }

    #[test]
    fn camera_roundtrip_and_zoom_keeps_point_fixed() {
        let origin = p(10., 40.);
        let mut cam = Camera { offset: vec2(33., -12.), zoom: 1.7 };
        let w = p(123., -45.);
        let back = cam.to_world(origin, cam.to_screen(origin, w));
        assert!((back - w).length() < 1e-3);

        let screen = p(400., 300.);
        let before = cam.to_world(origin, screen);
        cam.zoom_at(origin, screen, 2.5);
        let after = cam.to_world(origin, screen);
        assert!((before - after).length() < 1e-3);

        cam.zoom_at(origin, screen, 1000.0);
        assert_eq!(cam.zoom, MAX_ZOOM);
    }
}
