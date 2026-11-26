//! Routage des flèches.
//!
//! Style « coudé » : tracés à angles droits. Sans coudes manuels, on essaie
//! toutes les combinaisons de côtés d'attache et plusieurs formes de tracé
//! (L, Z, U), puis on garde le moins coûteux. Le coût additionne la longueur,
//! une pénalité par coude, une préférence pour le côté qui fait face à la
//! cible, et des pénalités quand le tracé traverse une forme ou se superpose
//! à une flèche sans rapport. C'est une recherche parmi des candidats, pas
//! un contournement complet : si aucun candidat n'est libre, la flèche traverse.
//!
//! Avec des coudes manuels (`Edge::points`), le tracé passe par ces points
//! et seuls les raccords aux extrémités sont calculés.

use crate::board::{Board, Edge, EdgeStyle, End, Id, Kind, Node};
use egui::{Pos2, Rect, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

    pub fn is_horizontal_normal(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }

    /// Milieu du côté (sur une ellipse, ce point est aussi sur la courbe).
    pub fn anchor(self, r: Rect) -> Pos2 {
        self.point(r, 0.5)
    }

    /// Point du côté à la fraction `t` (0 = gauche ou haut, 1 = droite ou bas).
    pub fn point(self, r: Rect, t: f32) -> Pos2 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Side::Top => pos2(r.min.x + t * r.width(), r.min.y),
            Side::Bottom => pos2(r.min.x + t * r.width(), r.max.y),
            Side::Left => pos2(r.min.x, r.min.y + t * r.height()),
            Side::Right => pos2(r.max.x, r.min.y + t * r.height()),
        }
    }
}

/// Côté le plus proche de `p` et position le long de ce côté.
pub fn nearest_side(r: Rect, p: Pos2) -> (Side, f32, f32) {
    let d = [
        (Side::Top, (p.y - r.min.y).abs()),
        (Side::Bottom, (p.y - r.max.y).abs()),
        (Side::Left, (p.x - r.min.x).abs()),
        (Side::Right, (p.x - r.max.x).abs()),
    ];
    let (side, dist) = d.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    let t = if side.is_horizontal_normal() {
        (p.y - r.min.y) / r.height().max(1e-3)
    } else {
        (p.x - r.min.x) / r.width().max(1e-3)
    };
    (side, t.clamp(0.0, 1.0), dist)
}

/// Longueur du segment qui sort perpendiculairement d'une forme.
pub const STUB: f32 = 24.0;
const BEND_COST: f32 = 40.0;
const OBSTACLE_COST: f32 = 800.0;
const BLOCKED: f32 = 1.0e6;
/// Marge autour des obstacles.
const CLEARANCE: f32 = 8.0;
/// Superposition avec une flèche sans rapport : fixe + par unité de longueur.
const OVERLAP_COST: f32 = 200.0;
/// Partir du même point qu'un lien d'une autre allure : on ne saurait plus
/// à qui est la pointe.
const PORT_CLASH_COST: f32 = 900.0;
const OVERLAP_COST_PER_UNIT: f32 = 3.0;
const CROSSING_COST: f32 = 25.0;
/// Partir (ou arriver) par un côté qui ne fait pas face à l'autre bout.
const SIDE_COST: f32 = 80.0;
/// Écart entre deux couloirs parallèles.
const LANE: f32 = 16.0;

/// Pénalité si `side` ne regarde pas vers `toward` selon l'axe dominant.
fn side_cost(side: Option<Side>, from: Pos2, toward: Pos2) -> f32 {
    let Some(s) = side else { return 0.0 };
    let d = toward - from;
    let n = s.normal();
    let facing = if d.x.abs() >= d.y.abs() { n.x * d.x > 0.0 } else { n.y * d.y > 0.0 };
    if facing { 0.0 } else { SIDE_COST }
}

pub type Segment = (Pos2, Pos2);

/// Identité d'une flèche du point de vue des superpositions.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Who {
    pub edge: Option<Id>,
    pub src: Option<Id>,
    pub dst: Option<Id>,
    /// Flèche dont celle-ci est un embranchement.
    pub parent: Option<Id>,
    /// Allure du trait (pointes, pointillés) : deux liens d'allure
    /// différente ne partagent pas de tronc, on ne saurait plus lequel est lequel.
    pub look: (crate::board::Heads, bool),
}

impl Who {
    pub fn of(edge: Option<Id>, from: End, to: End) -> Self {
        Who { edge, src: from.node_id(), dst: to.node_id(), parent: from.edge_id().or(to.edge_id()), look: Default::default() }
    }

    /// Pour un lien du schéma : avec son allure.
    pub fn of_edge(e: &crate::board::Edge) -> Self {
        Who { look: (e.heads, e.dashed), ..Who::of(Some(e.id), e.from, e.to) }
    }

    /// Peut-on partager un tronc avec `o` ? Oui pour deux flèches qui partent
    /// du même point (éventail), arrivent au même point (convergence), ou
    /// dont l'une est une branche de l'autre. Deux flèches accrochées à la
    /// même forme mais à des points différents portent des signaux
    /// différents : elles gardent chacune leur couloir.
    fn may_share(&self, o: &Occ, start: Pos2, end: Pos2) -> bool {
        let near = |a: Pos2, b: Pos2| (a - b).length() < 1.0;
        if self.look != o.who.look {
            return false;
        }
        (self.src.is_some() && self.src == o.who.src && near(start, o.start))
            || (self.dst.is_some() && self.dst == o.who.dst && near(end, o.end))
            || (self.parent.is_some() && self.parent == o.who.edge)
            || (o.who.parent.is_some() && o.who.parent == self.edge)
    }

    /// Mêmes formes ou embranchement, sans regarder les points d'attache.
    #[cfg(test)]
    fn related(&self, o: &Who) -> bool {
        (self.src.is_some() && self.src == o.src)
            || (self.dst.is_some() && self.dst == o.dst)
            || (self.parent.is_some() && self.parent == o.edge)
            || (o.parent.is_some() && o.parent == self.edge)
    }
}

/// Segment déjà occupé, par qui, et les deux bouts de la flèche entière.
#[derive(Clone, Copy, Debug)]
pub struct Occ {
    pub seg: Segment,
    pub who: Who,
    pub start: Pos2,
    pub end: Pos2,
}

impl Occ {
    fn of_path(path: &[Pos2], who: Who) -> Vec<Occ> {
        let (start, end) = (path[0], *path.last().unwrap());
        path.windows(2).map(|w| Occ { seg: (w[0], w[1]), who, start, end }).collect()
    }
}

pub fn occupancy(routes: &HashMap<Id, Vec<Pos2>>, board: &Board) -> Vec<Occ> {
    board
        .edges
        .iter()
        .filter_map(|e| routes.get(&e.id).map(|p| (e, p)))
        .flat_map(|(e, p)| Occ::of_path(p, Who::of_edge(e)))
        .collect()
}

#[derive(Clone, Copy)]
enum Tip<'a> {
    /// Forme, côté choisi automatiquement.
    Node(&'a Node),
    /// Point fixe sur le bord d'une forme.
    Pinned(Pos2, Side, Rect),
    /// Point libre (dans le vide ou sur une autre flèche).
    Point(Pos2),
}

impl Tip<'_> {
    fn center(self) -> Pos2 {
        match self {
            Tip::Node(n) => n.rect.center(),
            Tip::Pinned(p, ..) | Tip::Point(p) => p,
        }
    }

    fn rect(self) -> Option<Rect> {
        match self {
            Tip::Node(n) => Some(n.rect),
            Tip::Pinned(_, _, r) => Some(r),
            Tip::Point(_) => None,
        }
    }

    fn ports(self) -> Vec<(Pos2, Option<Side>)> {
        match self {
            Tip::Node(n) => Side::ALL.iter().map(|s| (s.anchor(n.rect), Some(*s))).collect(),
            Tip::Pinned(p, s, _) => vec![(p, Some(s))],
            Tip::Point(p) => vec![(p, None)],
        }
    }
}

fn resolve<'a>(board: &'a Board, end: End, routes: &HashMap<Id, Vec<Pos2>>) -> Option<Tip<'a>> {
    match end {
        End::Node(id) => board.node(id).map(Tip::Node),
        End::Pin { id, side, t } => board.node(id).map(|n| {
            // Sur une ellipse, seul le milieu d'un côté touche la courbe.
            let t = if n.kind == Kind::Ellipse { 0.5 } else { t };
            Tip::Pinned(side.point(n.rect, t), side, n.rect)
        }),
        End::Point(p) => Some(Tip::Point(p)),
        End::Edge { id, t } => routes.get(&id).map(|path| Tip::Point(point_at(path, t))),
    }
}

/// Tracé d'une flèche. `routes` : tracés déjà connus (pour les embranchements),
/// `occupied` : segments des autres flèches, à éviter.
#[allow(clippy::too_many_arguments)]
pub fn route_edge(
    board: &Board,
    from: End,
    to: End,
    style: EdgeStyle,
    points: &[Pos2],
    who: Who,
    routes: &HashMap<Id, Vec<Pos2>>,
    occupied: &[Occ],
) -> Option<Vec<Pos2>> {
    let a = resolve(board, from, routes)?;
    let b = resolve(board, to, routes)?;
    Some(match style {
        EdgeStyle::Straight => straight(a, b),
        EdgeStyle::Elbow if !points.is_empty() => manual(a, points, b),
        EdgeStyle::Elbow => elbow(board, a, b, who, occupied),
    })
}

/// Tracé d'une flèche isolée (sans tenir compte des autres).
#[cfg(test)]
pub fn route(board: &Board, from: End, to: End, style: EdgeStyle) -> Option<Vec<Pos2>> {
    route_edge(board, from, to, style, &[], Who::of(None, from, to), &HashMap::new(), &[])
}

/// Trace toutes les flèches. Les branches attendent leur flèche parente ;
/// chaque flèche évite celles déjà tracées, sauf celles qui lui sont apparentées.
pub fn route_all(board: &Board) -> HashMap<Id, Vec<Pos2>> {
    let mut out: HashMap<Id, Vec<Pos2>> = HashMap::with_capacity(board.edges.len());
    let mut occupied: Vec<Occ> = Vec::new();
    let mut pending: Vec<&Edge> = board.edges.iter().collect();
    loop {
        let before = pending.len();
        pending.retain(|e| {
            let ready = [e.from, e.to].iter().all(|end| end.edge_id().is_none_or(|p| out.contains_key(&p)));
            if !ready {
                return true;
            }
            let who = Who::of_edge(e);
            if let Some(path) = route_edge(board, e.from, e.to, e.style, &e.points, who, &out, &occupied) {
                occupied.extend(Occ::of_path(&path, who));
                out.insert(e.id, path);
            }
            false
        });
        // Plus rien ne progresse : il reste des branches orphelines ou en boucle.
        if pending.is_empty() || pending.len() == before {
            break;
        }
    }
    out
}

/// Empreinte de tout ce qui influence les tracés.
pub fn fingerprint(board: &Board) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let f = |v: f32, h: &mut std::collections::hash_map::DefaultHasher| v.to_bits().hash(h);
    for n in &board.nodes {
        n.id.hash(&mut h);
        (n.kind as u8).hash(&mut h);
        for v in [n.rect.min.x, n.rect.min.y, n.rect.max.x, n.rect.max.y] {
            f(v, &mut h);
        }
    }
    for e in &board.edges {
        e.id.hash(&mut h);
        for end in [e.from, e.to] {
            match end {
                End::Node(id) => (0u8, id).hash(&mut h),
                End::Point(p) => {
                    1u8.hash(&mut h);
                    f(p.x, &mut h);
                    f(p.y, &mut h);
                }
                End::Pin { id, side, t } => {
                    (2u8, id, side as u8).hash(&mut h);
                    f(t, &mut h);
                }
                End::Edge { id, t } => {
                    (3u8, id).hash(&mut h);
                    f(t, &mut h);
                }
            }
        }
        (e.style as u8, e.heads as u8, e.dashed).hash(&mut h);
        for p in &e.points {
            f(p.x, &mut h);
            f(p.y, &mut h);
        }
    }
    h.finish()
}

fn straight(a: Tip, b: Tip) -> Vec<Pos2> {
    let (ca, cb) = (a.center(), b.center());
    let clip = |t: Tip, inside: Pos2, outside: Pos2| match t {
        Tip::Node(n) => clip_to_border(n, inside, outside),
        Tip::Pinned(p, ..) | Tip::Point(p) => p,
    };
    vec![clip(a, ca, cb), clip(b, cb, ca)]
}

fn elbow(board: &Board, a: Tip, b: Tip, who: Who, occupied: &[Occ]) -> Vec<Pos2> {
    let ends: Vec<Rect> = [a, b].iter().filter_map(|t| t.rect()).collect();
    let ids = [who.src, who.dst];
    // Seules les formes proches peuvent gêner : on filtre une fois pour toutes.
    let area = Rect::from_two_pos(a.center(), b.center())
        .union(ends.iter().copied().reduce(Rect::union).unwrap_or(Rect::NOTHING))
        .expand(STUB * 4.0);
    let mut obstacles: Vec<Rect> = board
        .nodes
        .iter()
        .filter(|n| !ids.contains(&Some(n.id)) && n.rect.intersects(area))
        .map(|n| n.rect.expand(CLEARANCE))
        .collect();
    // Lignes de fiche sous les objets (nom, IP…) : à contourner aussi,
    // y compris sous le départ et l'arrivée.
    obstacles.extend(board.nodes.iter().filter_map(|n| label_strip(n).filter(|r| r.intersects(area))));

    let (ca, cb) = (a.center(), b.center());
    let search = |pas: &[(Pos2, Option<Side>)], pbs: &[(Pos2, Option<Side>)]| {
        let mut best: Option<(f32, Vec<Pos2>, bool)> = None;
        for &(pa, sa) in pas {
            for &(pb, sb) in pbs {
                let sides = side_cost(sa, ca, cb) + side_cost(sb, cb, ca);
                for path in candidates(pa, sa, pb, sb) {
                    let path = simplify(path);
                    let (p0, p1) = (path[0], *path.last().unwrap());
                    let others: Vec<&Occ> = occupied.iter().filter(|o| !who.may_share(o, p0, p1)).collect();
                    let near = |a: Pos2, b: Pos2| (a - b).length() < 1.0;
                    let clash = others.iter().any(|o| [o.start, o.end].iter().any(|q| near(*q, p0) || near(*q, p1)));
                    let c = sides + cost(&path, &ends, &obstacles, &others) + if clash { PORT_CLASH_COST } else { 0.0 };
                    if best.as_ref().is_none_or(|(bc, ..)| c < *bc) {
                        best = Some((c, path, clash));
                    }
                }
            }
        }
        best
    };
    // Sous un objet qui a des lignes de fiche, on peut aussi partir à côté
    // du texte (quart gauche ou droit du bas).
    let ports = |t: Tip| {
        let mut v = t.ports();
        if let Tip::Node(n) = t
            && label_strip(n).is_some()
        {
            v.extend([0.2, 0.8].map(|k| (Side::Bottom.point(n.rect, k), Some(Side::Bottom))));
        }
        v
    };
    let mut best = search(&ports(a), &ports(b));
    // Point de départ ou d'arrivée déjà pris par un lien d'une autre allure :
    // on essaie aussi des points décalés sur les côtés.
    if best.as_ref().is_some_and(|(_, _, clash)| *clash) {
        let wide = |t: Tip| {
            let mut v = ports(t);
            if let Tip::Node(n) = t {
                v.extend(Side::ALL.iter().flat_map(|s| [0.3, 0.7].map(|k| (s.point(n.rect, k), Some(*s)))));
            }
            v
        };
        if let Some(alt) = search(&wide(a), &wide(b))
            && best.as_ref().is_none_or(|(bc, ..)| alt.0 < *bc)
        {
            best = Some(alt);
        }
    }
    best.map(|(_, p, _)| p).unwrap_or_else(|| straight(a, b))
}

/// Zone des lignes de fiche sous un objet (largeur estimée d'après le texte).
fn label_strip(n: &Node) -> Option<Rect> {
    let lines = crate::fiche::node_lines(n);
    if lines.is_empty() {
        return None;
    }
    let chars = lines.iter().map(|(l, _)| l.chars().count()).max().unwrap_or(0) as f32;
    let w = (chars * crate::text::FICHE_SIZE * 0.62).max(20.0) + 8.0;
    let h = crate::fiche::lines_height(n);
    let c = n.rect.center().x;
    Some(Rect::from_min_max(pos2(c - w / 2.0, n.rect.max.y + 1.0), pos2(c + w / 2.0, n.rect.max.y + h)))
}

/// Formes de tracé essayées entre deux ports : deux L, des Z par le milieu
/// et des U qui passent par l'extérieur.
fn candidates(pa: Pos2, sa: Option<Side>, pb: Pos2, sb: Option<Side>) -> Vec<Vec<Pos2>> {
    let q1 = sa.map_or(pa, |s| pa + s.normal() * STUB);
    let q2 = sb.map_or(pb, |s| pb + s.normal() * STUB);
    // Couloirs : milieu, extrêmes, et couloirs parallèles autour du milieu
    // pour que plusieurs flèches voisines puissent cheminer côte à côte.
    let lanes = |a: f32, b: f32| {
        let mid = (a + b) / 2.0;
        let mut v = vec![mid, a.min(b), a.max(b)];
        for k in 1..=4 {
            v.push(mid + LANE * k as f32);
            v.push(mid - LANE * k as f32);
        }
        v
    };
    let (xs, ys) = (lanes(q1.x, q2.x), lanes(q1.y, q2.y));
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

// ---------------------------------------------------------------- Coudes manuels

fn aligned(a: Pos2, b: Pos2) -> bool {
    (a.x - b.x).abs() < 0.5 || (a.y - b.y).abs() < 0.5
}

/// `p` est-il sur le rayon qui sort de `anchor` selon la normale de `side` ?
fn ahead(anchor: Pos2, side: Side, p: Pos2) -> bool {
    let d = p - anchor;
    let n = side.normal();
    let lateral = if side.is_horizontal_normal() { d.y.abs() } else { d.x.abs() };
    lateral < 0.5 && d.dot(n) > 0.0
}

/// Ajoute `p` en passant par un coin si besoin, en prolongeant
/// d'abord la direction en cours.
fn join(v: &mut Vec<Pos2>, p: Pos2) {
    let last = *v.last().unwrap();
    if !aligned(last, p) {
        let horizontal = v.len() >= 2 && {
            let prev = v[v.len() - 2];
            (prev.y - last.y).abs() < 0.5 && (prev.x - last.x).abs() > 0.5
        };
        let vertical_before = v.len() >= 2 && !horizontal;
        let corner = if vertical_before { pos2(last.x, p.y) } else { pos2(p.x, last.y) };
        v.push(corner);
    }
    v.push(p);
}

fn build_manual(pa: Pos2, sa: Option<Side>, pts: &[Pos2], pb: Pos2, sb: Option<Side>) -> Vec<Pos2> {
    let mut v = vec![pa];
    let first = pts.first().copied().unwrap_or(pb);
    if let Some(s) = sa
        && !ahead(pa, s, first)
    {
        v.push(pa + s.normal() * STUB);
    }
    for p in pts {
        join(&mut v, *p);
    }
    let last = *v.last().unwrap();
    match sb {
        Some(s) if !ahead(pb, s, last) => {
            // Arriver sur la sortie de la cible par le travers, puis entrer.
            let q = pb + s.normal() * STUB;
            if !aligned(last, q) {
                let corner = if s.is_horizontal_normal() { pos2(q.x, last.y) } else { pos2(last.x, q.y) };
                v.push(corner);
            }
            v.push(q);
            v.push(pb);
        }
        _ => join(&mut v, pb),
    }
    v
}

fn manual(a: Tip, pts: &[Pos2], b: Tip) -> Vec<Pos2> {
    let ends: Vec<Rect> = [a, b].iter().filter_map(|t| t.rect()).collect();
    let mut best: Option<(f32, Vec<Pos2>)> = None;
    for (pa, sa) in a.ports() {
        for (pb, sb) in b.ports() {
            let path = simplify(build_manual(pa, sa, pts, pb, sb));
            let c = cost(&path, &ends, &[], &[]);
            if best.as_ref().is_none_or(|(bc, _)| c < *bc) {
                best = Some((c, path));
            }
        }
    }
    best.map(|(_, p)| p).unwrap_or_else(|| straight(a, b))
}

/// Décale le segment `k` d'un tracé complet (extrémités comprises) de `delta`
/// perpendiculairement à lui. Les extrémités ne bougent pas : si le segment
/// les touche, on insère un décrochement. Renvoie le nouveau tracé complet.
pub fn move_segment(full: &[Pos2], k: usize, delta: f32) -> Vec<Pos2> {
    if k + 1 >= full.len() {
        return full.to_vec();
    }
    let (a, b) = (full[k], full[k + 1]);
    let horizontal = (a.y - b.y).abs() < 0.5;
    let d = if horizontal { vec2(0.0, delta) } else { vec2(delta, 0.0) };
    let mut f = full.to_vec();
    let mut i = k;
    if i == 0 {
        let u = (b - a).normalized();
        let s = a + u * STUB.min((b - a).length() / 2.0);
        f.insert(1, s);
        f.insert(1, s);
        i = 2;
    }
    if i + 2 == f.len() {
        let (a2, b2) = (f[i], f[i + 1]);
        let u = (b2 - a2).normalized();
        let e = b2 - u * STUB.min((b2 - a2).length() / 2.0);
        let last = f.len() - 1;
        f.insert(last, e);
        f.insert(last, e);
    }
    f[i] += d;
    f[i + 1] += d;
    simplify(f)
}

// ---------------------------------------------------------------- Outils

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

fn cost(path: &[Pos2], ends: &[Rect], obstacles: &[Rect], others: &[&Occ]) -> f32 {
    let mut c = 0.0;
    for w in path.windows(2) {
        let d = w[1] - w[0];
        c += d.x.abs() + d.y.abs();
        let seg = Rect::from_two_pos(w[0], w[1]);
        // Ne jamais traverser le départ ou l'arrivée.
        if ends.iter().any(|r| crosses(seg, r.shrink(1.0))) {
            c += BLOCKED;
        }
        c += OBSTACLE_COST * obstacles.iter().filter(|r| crosses(seg, **r)).count() as f32;
        c += others.iter().map(|o| interference(w[0], w[1], o.seg.0, o.seg.1)).sum::<f32>();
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
    let (h, v) = if h1 && v2 {
        ((p, q), (a, b))
    } else if v1 && h2 {
        ((a, b), (p, q))
    } else {
        return 0.0;
    };
    let (hx0, hx1, hy) = (h.0.x.min(h.1.x), h.0.x.max(h.1.x), h.0.y);
    let (vy0, vy1, vx) = (v.0.y.min(v.1.y), v.0.y.max(v.1.y), v.0.x);
    if vx > hx0 + 1.0 && vx < hx1 - 1.0 && hy > vy0 + 1.0 && hy < vy1 - 1.0 { CROSSING_COST } else { 0.0 }
}

/// Point où le segment centre→`toward` sort de la forme.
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

fn length(path: &[Pos2]) -> f32 {
    path.windows(2).map(|w| (w[1] - w[0]).length()).sum()
}

/// Point situé à la fraction `t` de la longueur d'une ligne brisée.
pub fn point_at(path: &[Pos2], t: f32) -> Pos2 {
    let total = length(path);
    if path.len() < 2 || total < 1e-6 {
        return path.first().copied().unwrap_or(Pos2::ZERO);
    }
    let mut remaining = t.clamp(0.0, 1.0) * total;
    for w in path.windows(2) {
        let l = (w[1] - w[0]).length();
        if remaining <= l {
            return w[0] + (w[1] - w[0]) * (remaining / l.max(1e-6));
        }
        remaining -= l;
    }
    *path.last().unwrap()
}

/// Projette `p` sur une ligne brisée : (fraction de longueur, point, distance).
pub fn project(path: &[Pos2], p: Pos2) -> (f32, Pos2, f32) {
    let total = length(path).max(1e-6);
    let mut best = (0.0, path.first().copied().unwrap_or(p), f32::INFINITY);
    let mut walked = 0.0;
    for w in path.windows(2) {
        let ab = w[1] - w[0];
        let l = ab.length();
        let u = if l > 1e-6 { ((p - w[0]).dot(ab) / (l * l)).clamp(0.0, 1.0) } else { 0.0 };
        let q = w[0] + ab * u;
        let d = (p - q).length();
        if d < best.2 {
            best = ((walked + u * l) / total, q, d);
        }
        walked += l;
    }
    best
}

/// Distance d'un point à une ligne brisée.
#[cfg(test)]
pub fn dist_to_polyline(p: Pos2, path: &[Pos2]) -> f32 {
    project(path, p).2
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

    fn elbow_between(b: &Board, x: Id, y: Id) -> Vec<Pos2> {
        route(b, End::Node(x), End::Node(y), EdgeStyle::Elbow).unwrap()
    }

    fn add(b: &mut Board, from: End, to: End) -> Id {
        b.add_edge(from, to, C, EdgeStyle::Elbow)
    }

    #[test]
    fn aligned_boxes_give_a_straight_line() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 100., 100.), C);
        let c = b.add_node(Kind::Rect, r(300., 0., 100., 100.), C);
        assert_eq!(elbow_between(&b, a, c), vec![pos2(100., 50.), pos2(300., 50.)]);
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
        assert_eq!(route(&b, End::Node(a), End::Node(c), EdgeStyle::Straight).unwrap().len(), 2);
    }

    #[test]
    fn unrelated_arrows_do_not_overlap() {
        // Cas vu à l'écran : Depart→Fin et Fin→Etape3 se superposaient.
        let mut b = Board::default();
        let depart = b.add_node(Kind::Sticky, r(160., 160., 180., 180.), C);
        let e2 = b.add_node(Kind::Sticky, r(440., 160., 180., 180.), C);
        let e3 = b.add_node(Kind::Sticky, r(440., 440., 180., 180.), C);
        let fin = b.add_node(Kind::Sticky, r(160., 590., 180., 180.), C);
        for (x, y) in [(depart, e2), (e2, e3), (depart, fin), (fin, e3)] {
            add(&mut b, End::Node(x), End::Node(y));
        }
        let routes = route_all(&b);
        let edges = b.edges.clone();
        for (i, x) in edges.iter().enumerate() {
            for y in &edges[i + 1..] {
                if Who::of(Some(x.id), x.from, x.to).related(&Who::of(Some(y.id), y.from, y.to)) {
                    continue;
                }
                for w in routes[&x.id].windows(2) {
                    for v in routes[&y.id].windows(2) {
                        assert!(interference(w[0], w[1], v[0], v[1]) < OVERLAP_COST, "superposition : {:?} / {:?}", routes[&x.id], routes[&y.id]);
                    }
                }
            }
        }
    }

    #[test]
    fn fan_out_from_one_source_may_share_a_trunk() {
        // Comme le SWITCH du schéma Foyer : trois sorties vers la droite.
        let mut b = Board::default();
        let sw = b.add_node(Kind::Rect, r(0., 200., 100., 100.), C);
        let mut targets = Vec::new();
        for y in [0., 200., 400.] {
            let t = b.add_node(Kind::Rect, r(400., y, 100., 100.), C);
            targets.push(add(&mut b, End::Node(sw), End::Node(t)));
        }
        let routes = route_all(&b);
        let starts: Vec<Pos2> = targets.iter().map(|e| routes[e][0]).collect();
        assert!(starts.iter().all(|p| *p == pos2(100., 250.)), "toutes partent du même point : {starts:?}");
    }

    #[test]
    fn distinct_pins_on_one_shape_get_distinct_lanes() {
        // Comme les sorties de la Matrice du schéma Signal.
        let mut b = Board::default();
        let m = b.add_node(Kind::Rect, r(0., 0., 300., 170.), C);
        let t1 = b.add_node(Kind::Rect, r(480., 430., 300., 170.), C);
        let t2 = b.add_node(Kind::Rect, r(480., 680., 300., 170.), C);
        let e1 = add(&mut b, End::Pin { id: m, side: Side::Right, t: 0.65 }, End::Node(t1));
        let e2 = add(&mut b, End::Pin { id: m, side: Side::Right, t: 0.75 }, End::Pin { id: t2, side: Side::Left, t: 0.5 });
        let e3 = add(&mut b, End::Pin { id: m, side: Side::Right, t: 0.9 }, End::Pin { id: t2, side: Side::Left, t: 0.7 });
        let routes = route_all(&b);
        let ids = [e1, e2, e3];
        for (i, x) in ids.iter().enumerate() {
            for y in &ids[i + 1..] {
                for w in routes[x].windows(2) {
                    for v in routes[y].windows(2) {
                        assert!(interference(w[0], w[1], v[0], v[1]) < OVERLAP_COST, "couloir partagé : {:?} / {:?}", routes[x], routes[y]);
                    }
                }
            }
        }
    }

    #[test]
    fn pinned_end_lands_where_asked() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 100., 100.), C);
        let m = b.add_node(Kind::Rect, r(400., 0., 100., 200.), C);
        let e = add(&mut b, End::Node(a), End::Pin { id: m, side: Side::Left, t: 0.25 });
        let p = &route_all(&b)[&e];
        assert_eq!(*p.last().unwrap(), pos2(400., 50.));
        // La pointe arrive perpendiculairement au côté.
        let n = p.len();
        assert!((p[n - 2].y - 50.).abs() < 1e-3 && p[n - 2].x < 400.);
        assert_orthogonal(p);
    }

    #[test]
    fn branch_starts_on_its_parent() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 100., 100.), C);
        let c = b.add_node(Kind::Rect, r(500., 0., 100., 100.), C);
        let d = b.add_node(Kind::Rect, r(500., 300., 100., 100.), C);
        let trunk = add(&mut b, End::Node(a), End::Node(c));
        // La branche est déclarée avant son parent : l'ordre ne doit pas compter.
        b.edges.rotate_left(0);
        let branch = add(&mut b, End::Edge { id: trunk, t: 0.5 }, End::Node(d));
        b.edges.swap(0, 1);
        let routes = route_all(&b);
        let start = routes[&branch][0];
        assert!(dist_to_polyline(start, &routes[&trunk]) < 1e-3);
        assert_eq!(start, pos2(300., 50.));
    }

    #[test]
    fn manual_points_are_followed() {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 100., 100.), C);
        let c = b.add_node(Kind::Rect, r(400., 300., 100., 100.), C);
        let e = add(&mut b, End::Pin { id: a, side: Side::Right, t: 0.5 }, End::Pin { id: c, side: Side::Left, t: 0.5 });
        b.edges[0].points = vec![pos2(250., 50.), pos2(250., 350.)];
        let p = &route_all(&b)[&e];
        assert_eq!(p, &vec![pos2(100., 50.), pos2(250., 50.), pos2(250., 350.), pos2(400., 350.)]);
    }

    #[test]
    fn moving_a_middle_segment_shifts_the_lane() {
        let full = vec![pos2(100., 50.), pos2(250., 50.), pos2(250., 350.), pos2(400., 350.)];
        let moved = move_segment(&full, 1, 30.0);
        assert_eq!(moved, vec![pos2(100., 50.), pos2(280., 50.), pos2(280., 350.), pos2(400., 350.)]);
    }

    #[test]
    fn moving_a_straight_line_adds_a_jog_and_keeps_the_ends() {
        let full = vec![pos2(100., 50.), pos2(300., 50.)];
        let moved = move_segment(&full, 0, 40.0);
        assert_eq!(moved[0], full[0]);
        assert_eq!(*moved.last().unwrap(), full[1]);
        assert_orthogonal(&moved);
        assert!(moved.iter().any(|p| (p.y - 90.).abs() < 1e-3));
    }

    #[test]
    fn project_and_point_at_agree() {
        let path = vec![pos2(0., 0.), pos2(100., 0.), pos2(100., 100.)];
        let (t, q, d) = project(&path, pos2(100., 30.));
        assert!(d < 1e-3);
        assert!((point_at(&path, t) - q).length() < 1e-3);
        assert!((t - 0.65).abs() < 1e-3);
    }

    #[test]
    fn nearest_side_finds_the_border() {
        let (s, t, d) = nearest_side(r(0., 0., 100., 200.), pos2(3., 50.));
        assert_eq!(s, Side::Left);
        assert!((t - 0.25).abs() < 1e-3 && (d - 3.).abs() < 1e-3);
    }

    #[test]
    fn simplify_merges_collinear_points() {
        let p = simplify(vec![pos2(0., 0.), pos2(5., 0.), pos2(5., 0.), pos2(10., 0.), pos2(10., 5.)]);
        assert_eq!(p, vec![pos2(0., 0.), pos2(10., 0.), pos2(10., 5.)]);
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
}
