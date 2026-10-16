//! Routage des flèches.
//!
//! Style « coudé » : tracés à angles droits. Pour chaque flèche on essaie
//! toutes les combinaisons de côtés d'attache (haut, droite, bas, gauche)
//! et plusieurs formes de tracé (L, Z, U), puis on garde le moins coûteux :
//! longueur + pénalité par coude + forte pénalité quand le tracé traverse
//! un autre élément. C'est une recherche parmi des candidats, pas un
//! vrai contournement de labyrinthe : si aucun candidat n'évite un
//! obstacle, la flèche le traverse.

use crate::board::{Board, EdgeStyle, End, Id, Kind, Node};
use std::collections::HashMap;
use egui::{Pos2, Rect, Vec2, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];

    /// Direction sortante, perpendiculaire au côté.
    pub fn normal(self) -> Vec2 {
        match self {
            Side::Top => vec2(0.0, -1.0),
            Side::Right => vec2(1.0, 0.0),
            Side::Bottom => vec2(0.0, 1.0),
            Side::Left => vec2(-1.0, 0.0),
        }
    }

    /// Milieu du côté (sur une ellipse, ce point est aussi sur la courbe).
    pub fn anchor(self, r: Rect) -> Pos2 {
        let c = r.center();
        match self {
            Side::Top => pos2(c.x, r.min.y),
            Side::Right => pos2(r.max.x, c.y),
            Side::Bottom => pos2(c.x, r.max.y),
            Side::Left => pos2(r.min.x, c.y),
        }
    }
}

/// Longueur du segment qui sort perpendiculairement d'un élément.
pub const STUB: f32 = 24.0;
const BEND_COST: f32 = 40.0;
const OBSTACLE_COST: f32 = 800.0;
const BLOCKED: f32 = 1.0e6;
/// Marge autour des obstacles.
const CLEARANCE: f32 = 8.0;
/// Superposition avec une flèche déjà tracée : fixe + par unité de longueur.
const OVERLAP_COST: f32 = 200.0;
const OVERLAP_COST_PER_UNIT: f32 = 3.0;
const CROSSING_COST: f32 = 25.0;

/// Segment déjà occupé par une flèche.
pub type Segment = (Pos2, Pos2);

#[derive(Clone, Copy)]
enum Tip<'a> {
    Node(&'a Node),
    Point(Pos2),
}

impl Tip<'_> {
    fn center(self) -> Pos2 {
        match self {
            Tip::Node(n) => n.rect.center(),
            Tip::Point(p) => p,
        }
    }

    fn ports(self) -> Vec<(Pos2, Option<Side>)> {
        match self {
            Tip::Node(n) => Side::ALL.iter().map(|s| (s.anchor(n.rect), Some(*s))).collect(),
            Tip::Point(p) => vec![(p, None)],
        }
    }
}

fn resolve(board: &Board, end: End) -> Option<Tip<'_>> {
    match end {
        End::Node(id) => board.node(id).map(Tip::Node),
        End::Point(p) => Some(Tip::Point(p)),
    }
}

/// Tracé d'une flèche isolée, du départ à la pointe.
/// `None` si une extrémité a disparu.
#[cfg(test)]
pub fn route(board: &Board, from: End, to: End, style: EdgeStyle) -> Option<Vec<Pos2>> {
    route_with(board, from, to, style, &[])
}

/// Comme [`route`], en évitant de se superposer aux segments `occupied`.
pub fn route_with(board: &Board, from: End, to: End, style: EdgeStyle, occupied: &[Segment]) -> Option<Vec<Pos2>> {
    let a = resolve(board, from)?;
    let b = resolve(board, to)?;
    Some(match style {
        EdgeStyle::Straight => straight(a, b),
        EdgeStyle::Elbow => elbow(board, a, b, occupied),
    })
}

/// Trace toutes les flèches, dans l'ordre : chacune évite les précédentes.
pub fn route_all(board: &Board) -> HashMap<Id, Vec<Pos2>> {
    let mut occupied: Vec<Segment> = Vec::new();
    let mut out = HashMap::with_capacity(board.edges.len());
    for e in &board.edges {
        if let Some(path) = route_with(board, e.from, e.to, e.style, &occupied) {
            occupied.extend(path.windows(2).map(|w| (w[0], w[1])));
            out.insert(e.id, path);
        }
    }
    out
}

/// Empreinte de tout ce qui influence les tracés : sert à ne recalculer
/// les flèches que lorsque quelque chose a bougé.
pub fn fingerprint(board: &Board) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for n in &board.nodes {
        n.id.hash(&mut h);
        (n.kind as u8).hash(&mut h);
        for v in [n.rect.min.x, n.rect.min.y, n.rect.max.x, n.rect.max.y] {
            v.to_bits().hash(&mut h);
        }
    }
    for e in &board.edges {
        e.id.hash(&mut h);
        for end in [e.from, e.to] {
            match end {
                End::Node(id) => (0u8, id).hash(&mut h),
                End::Point(p) => (1u8, p.x.to_bits(), p.y.to_bits()).hash(&mut h),
            }
        }
        (e.style as u8).hash(&mut h);
    }
    h.finish()
}

fn straight(a: Tip, b: Tip) -> Vec<Pos2> {
    let (ca, cb) = (a.center(), b.center());
    let clip = |t: Tip, inside: Pos2, outside: Pos2| match t {
        Tip::Node(n) => clip_to_border(n, inside, outside),
        Tip::Point(p) => p,
    };
    vec![clip(a, ca, cb), clip(b, cb, ca)]
}

fn elbow(board: &Board, a: Tip, b: Tip, occupied: &[Segment]) -> Vec<Pos2> {
    let mut ends = Vec::new();
    let mut ids = Vec::new();
    for t in [a, b] {
        if let Tip::Node(n) = t {
            ends.push(n.rect);
            ids.push(n.id);
        }
    }
    // Seuls les éléments proches peuvent gêner : on filtre une fois pour toutes.
    let area = Rect::from_two_pos(a.center(), b.center()).union(ends.iter().copied().reduce(Rect::union).unwrap_or(Rect::NOTHING)).expand(STUB * 4.0);
    let obstacles: Vec<Rect> = board
        .nodes
        .iter()
        .filter(|n| !ids.contains(&n.id) && n.rect.intersects(area))
        .map(|n| n.rect.expand(CLEARANCE))
        .collect();

    let mut best: Option<(f32, Vec<Pos2>)> = None;
    for (pa, sa) in a.ports() {
        for (pb, sb) in b.ports() {
            for path in candidates(pa, sa, pb, sb) {
                let path = simplify(path);
                let c = cost(&path, &ends, &obstacles, occupied);
                if best.as_ref().is_none_or(|(bc, _)| c < *bc) {
                    best = Some((c, path));
                }
            }
        }
    }
    best.map(|(_, p)| p).unwrap_or_else(|| straight(a, b))
}

/// Formes de tracé essayées entre deux ports : deux L, des Z par le milieu
/// et des U qui passent par l'extérieur.
fn candidates(pa: Pos2, sa: Option<Side>, pb: Pos2, sb: Option<Side>) -> Vec<Vec<Pos2>> {
    let q1 = sa.map_or(pa, |s| pa + s.normal() * STUB);
    let q2 = sb.map_or(pb, |s| pb + s.normal() * STUB);
    let xs = [(q1.x + q2.x) / 2.0, q1.x.min(q2.x), q1.x.max(q2.x)];
    let ys = [(q1.y + q2.y) / 2.0, q1.y.min(q2.y), q1.y.max(q2.y)];
    let mut mids = vec![vec![pos2(q2.x, q1.y)], vec![pos2(q1.x, q2.y)]];
    for x in xs {
        mids.push(vec![pos2(x, q1.y), pos2(x, q2.y)]);
    }
    for y in ys {
        mids.push(vec![pos2(q1.x, y), pos2(q2.x, y)]);
    }
    mids.into_iter()
        .map(|m| {
            let mut v = Vec::with_capacity(m.len() + 4);
            v.extend([pa, q1]);
            v.extend(m);
            v.extend([q2, pb]);
            v
        })
        .collect()
}

/// Supprime les doublons et les points intermédiaires alignés dans le même sens.
pub fn simplify(path: Vec<Pos2>) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::with_capacity(path.len());
    for p in path {
        if out.last().is_some_and(|l| (*l - p).length_sq() < 1e-4) {
            continue;
        }
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let (d1, d2) = (b - a, p - b);
            let collinear = d1.x * d2.y - d1.y * d2.x;
            if collinear.abs() < 1e-3 && d1.dot(d2) > 0.0 {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

fn crosses(seg: Rect, r: Rect) -> bool {
    seg.min.x < r.max.x && seg.max.x > r.min.x && seg.min.y < r.max.y && seg.max.y > r.min.y
}

fn cost(path: &[Pos2], ends: &[Rect], obstacles: &[Rect], occupied: &[Segment]) -> f32 {
    let mut c = 0.0;
    for w in path.windows(2) {
        c += occupied.iter().map(|(a, b)| interference(w[0], w[1], *a, *b)).sum::<f32>();
        let d = w[1] - w[0];
        c += d.x.abs() + d.y.abs();
        let seg = Rect::from_two_pos(w[0], w[1]);
        // Ne jamais traverser le départ ou l'arrivée.
        if ends.iter().any(|r| crosses(seg, r.shrink(1.0))) {
            c += BLOCKED;
        }
        c += OBSTACLE_COST * obstacles.iter().filter(|r| crosses(seg, **r)).count() as f32;
    }
    for w in path.windows(3) {
        let (d1, d2) = (w[1] - w[0], w[2] - w[1]);
        // Demi-tour sur place : tracé absurde.
        c += if d1.dot(d2) < -1e-3 { BLOCKED } else { BEND_COST };
    }
    c
}

/// Gêne entre deux segments : forte s'ils se superposent sur une même
/// ligne, faible s'ils se croisent. Les segments obliques sont ignorés.
fn interference(p: Pos2, q: Pos2, a: Pos2, b: Pos2) -> f32 {
    const TOL: f32 = 6.0;
    let h1 = (p.y - q.y).abs() < 1e-3;
    let v1 = (p.x - q.x).abs() < 1e-3;
    let h2 = (a.y - b.y).abs() < 1e-3;
    let v2 = (a.x - b.x).abs() < 1e-3;
    let overlap = |lo1: f32, hi1: f32, lo2: f32, hi2: f32| (hi1.min(hi2) - lo1.max(lo2)).max(0.0);
    if h1 && h2 && (p.y - a.y).abs() < TOL {
        let o = overlap(p.x.min(q.x), p.x.max(q.x), a.x.min(b.x), a.x.max(b.x));
        return if o > 1.0 { OVERLAP_COST + o * OVERLAP_COST_PER_UNIT } else { 0.0 };
    }
    if v1 && v2 && (p.x - a.x).abs() < TOL {
        let o = overlap(p.y.min(q.y), p.y.max(q.y), a.y.min(b.y), a.y.max(b.y));
        return if o > 1.0 { OVERLAP_COST + o * OVERLAP_COST_PER_UNIT } else { 0.0 };
    }
    // Croisement franc (hors extrémités) d'un horizontal et d'un vertical.
    let (h, v) = if h1 && v2 { ((p, q), (a, b)) } else if v1 && h2 { ((a, b), (p, q)) } else { return 0.0 };
    let (hx0, hx1, hy) = (h.0.x.min(h.1.x), h.0.x.max(h.1.x), h.0.y);
    let (vy0, vy1, vx) = (v.0.y.min(v.1.y), v.0.y.max(v.1.y), v.0.x);
    if vx > hx0 + 1.0 && vx < hx1 - 1.0 && hy > vy0 + 1.0 && hy < vy1 - 1.0 { CROSSING_COST } else { 0.0 }
}

/// Point où le segment centre→`toward` sort de l'élément.
pub fn clip_to_border(n: &Node, center: Pos2, toward: Pos2) -> Pos2 {
    let d = toward - center;
    if d.length_sq() < 1e-6 {
        return center;
    }
    let half = n.rect.size() / 2.0;
    let t = match n.kind {
        Kind::Ellipse => {
            let k = (d.x / half.x).powi(2) + (d.y / half.y).powi(2);
            1.0 / k.sqrt()
        }
        _ => {
            let tx = if d.x.abs() > 1e-6 { half.x / d.x.abs() } else { f32::INFINITY };
            let ty = if d.y.abs() > 1e-6 { half.y / d.y.abs() } else { f32::INFINITY };
            tx.min(ty)
        }
    };
    center + d * t.min(1.0)
}

/// Distance d'un point à une ligne brisée.
pub fn dist_to_polyline(p: Pos2, path: &[Pos2]) -> f32 {
    path.windows(2).map(|w| crate::board::dist_to_segment(p, w[0], w[1])).fold(f32::INFINITY, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Kind;

    const C: [u8; 4] = [0, 0, 0, 255];

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }

    fn assert_orthogonal(path: &[Pos2]) {
        for w in path.windows(2) {
            let d = w[1] - w[0];
            assert!(d.x.abs() < 1e-3 || d.y.abs() < 1e-3, "segment oblique dans {path:?}");
        }
    }

    fn assert_avoids(path: &[Pos2], rect: Rect) {
        for w in path.windows(2) {
            assert!(!crosses(Rect::from_two_pos(w[0], w[1]), rect.shrink(1.0)), "le tracé {path:?} traverse {rect:?}");
        }
    }

    fn elbow_between(b: &Board, x: crate::board::Id, y: crate::board::Id) -> Vec<Pos2> {
        route(b, End::Node(x), End::Node(y), EdgeStyle::Elbow).unwrap()
    }

    #[test]
    fn aligned_boxes_give_a_straight_line() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 100., 100.), C);
        let c = b.add_node(Kind::Rect, r(300., 0., 100., 100.), C);
        let p = elbow_between(&b, a, c);
        assert_eq!(p, vec![pos2(100., 50.), pos2(300., 50.)]);
    }

    #[test]
    fn offset_boxes_give_an_orthogonal_route_from_facing_sides() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 100., 100.), C);
        let c = b.add_node(Kind::Rect, r(400., 200., 100., 100.), C);
        let p = elbow_between(&b, a, c);
        assert_orthogonal(&p);
        assert!(p.len() <= 4, "au plus deux coudes : {p:?}");
        assert_avoids(&p, r(0., 0., 100., 100.));
        assert_avoids(&p, r(400., 200., 100., 100.));
        // Le départ et l'arrivée sont sur des bords, pas au centre.
        assert!(Side::ALL.iter().any(|s| s.anchor(r(0., 0., 100., 100.)) == p[0]));
        assert!(Side::ALL.iter().any(|s| s.anchor(r(400., 200., 100., 100.)) == *p.last().unwrap()));
    }

    #[test]
    fn stacked_boxes_connect_bottom_to_top() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Sticky, r(0., 0., 100., 100.), C);
        let c = b.add_node(Kind::Sticky, r(0., 300., 100., 100.), C);
        assert_eq!(elbow_between(&b, a, c), vec![pos2(50., 100.), pos2(50., 300.)]);
    }

    #[test]
    fn routes_around_an_obstacle_when_possible() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 100., 100.), C);
        let c = b.add_node(Kind::Rect, r(500., 0., 100., 100.), C);
        let wall = r(220., -10., 120., 120.);
        b.add_node(Kind::Rect, wall, C);
        let p = elbow_between(&b, a, c);
        assert_orthogonal(&p);
        assert_avoids(&p, wall);
    }

    #[test]
    fn route_to_a_free_point_ends_on_it() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 100., 100.), C);
        let target = pos2(400., 260.);
        let p = route(&b, End::Node(a), End::Point(target), EdgeStyle::Elbow).unwrap();
        assert_eq!(*p.last().unwrap(), target);
        assert_orthogonal(&p);
        assert_avoids(&p, r(0., 0., 100., 100.));
    }

    #[test]
    fn straight_style_is_one_segment() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 100., 100.), C);
        let c = b.add_node(Kind::Rect, r(400., 200., 100., 100.), C);
        let p = route(&b, End::Node(a), End::Node(c), EdgeStyle::Straight).unwrap();
        assert_eq!(p.len(), 2);
    }

    #[test]
    fn later_arrows_do_not_overlap_earlier_ones() {
        // Cas réel vu à l'écran : Depart→Fin et Fin→Etape3 se superposaient.
        let mut b = Board::default();
        let depart = b.add_node(Kind::Sticky, r(160., 160., 180., 180.), C);
        let e2 = b.add_node(Kind::Sticky, r(440., 160., 180., 180.), C);
        let e3 = b.add_node(Kind::Sticky, r(440., 440., 180., 180.), C);
        let fin = b.add_node(Kind::Sticky, r(160., 590., 180., 180.), C);
        for (x, y) in [(depart, e2), (e2, e3), (depart, fin), (fin, e3)] {
            b.add_edge(End::Node(x), End::Node(y), C, EdgeStyle::Elbow);
        }
        let routes = route_all(&b);
        let segs = |id: Id| routes[&id].windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>();
        let ids: Vec<Id> = b.edges.iter().map(|e| e.id).collect();
        for (i, x) in ids.iter().enumerate() {
            for y in &ids[i + 1..] {
                for (p, q) in segs(*x) {
                    for (a, c) in segs(*y) {
                        assert!(interference(p, q, a, c) < OVERLAP_COST, "superposition entre {:?} et {:?}", routes[x], routes[y]);
                    }
                }
            }
        }
    }

    #[test]
    fn fingerprint_changes_only_when_geometry_does() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 10., 10.), C);
        let f1 = fingerprint(&b);
        b.node_mut(a).unwrap().text = "texte".into();
        assert_eq!(f1, fingerprint(&b), "le texte n'influence pas les tracés");
        b.node_mut(a).unwrap().rect = r(5., 0., 10., 10.);
        assert_ne!(f1, fingerprint(&b));
    }

    #[test]
    fn simplify_merges_collinear_points() {
        let p = simplify(vec![pos2(0., 0.), pos2(5., 0.), pos2(5., 0.), pos2(10., 0.), pos2(10., 5.)]);
        assert_eq!(p, vec![pos2(0., 0.), pos2(10., 0.), pos2(10., 5.)]);
    }
}
