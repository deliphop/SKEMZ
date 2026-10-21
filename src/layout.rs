//! Alignement, distribution et magnétisme des blocs.
//!
//! Fonctions pures sur des rectangles (coordonnées du tableau), testées
//! sans interface.

use crate::board::Id;
use egui::{Pos2, Rect, Vec2, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignOp {
    Left,
    CenterX,
    Right,
    Top,
    CenterY,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

impl Axis {
    fn lo(self, r: Rect) -> f32 {
        match self {
            Axis::X => r.min.x,
            Axis::Y => r.min.y,
        }
    }

    fn hi(self, r: Rect) -> f32 {
        match self {
            Axis::X => r.max.x,
            Axis::Y => r.max.y,
        }
    }

    fn size(self, r: Rect) -> f32 {
        self.hi(r) - self.lo(r)
    }

    fn mid(self, r: Rect) -> f32 {
        (self.lo(r) + self.hi(r)) / 2.0
    }

    fn other(self) -> Axis {
        match self {
            Axis::X => Axis::Y,
            Axis::Y => Axis::X,
        }
    }

    /// Vecteur de longueur `d` le long de cet axe.
    fn vec(self, d: f32) -> Vec2 {
        match self {
            Axis::X => vec2(d, 0.0),
            Axis::Y => vec2(0.0, d),
        }
    }
}

fn bounds(rects: &[(Id, Rect)]) -> Rect {
    rects.iter().map(|(_, r)| *r).reduce(Rect::union).unwrap_or(Rect::NOTHING)
}

/// Aligne les blocs sur le bord ou le centre de leur encadrement commun.
pub fn align(rects: &[(Id, Rect)], op: AlignOp) -> Vec<(Id, Rect)> {
    let b = bounds(rects);
    rects
        .iter()
        .map(|(id, r)| {
            let d = match op {
                AlignOp::Left => vec2(b.min.x - r.min.x, 0.0),
                AlignOp::CenterX => vec2(b.center().x - r.center().x, 0.0),
                AlignOp::Right => vec2(b.max.x - r.max.x, 0.0),
                AlignOp::Top => vec2(0.0, b.min.y - r.min.y),
                AlignOp::CenterY => vec2(0.0, b.center().y - r.center().y),
                AlignOp::Bottom => vec2(0.0, b.max.y - r.max.y),
            };
            (*id, r.translate(d))
        })
        .collect()
}

/// Répartit les blocs avec des écarts égaux entre le premier et le dernier
/// (dans l'ordre de leur position). Les deux extrêmes ne bougent pas.
pub fn distribute(rects: &[(Id, Rect)], axis: Axis) -> Vec<(Id, Rect)> {
    if rects.len() < 3 {
        return rects.to_vec();
    }
    let mut sorted = rects.to_vec();
    sorted.sort_by(|a, b| axis.lo(a.1).total_cmp(&axis.lo(b.1)).then(a.0.cmp(&b.0)));
    let first = axis.lo(sorted[0].1);
    let last = sorted.iter().map(|(_, r)| axis.hi(*r)).fold(f32::MIN, f32::max);
    let total: f32 = sorted.iter().map(|(_, r)| axis.size(*r)).sum();
    let gap = (last - first - total) / (sorted.len() - 1) as f32;
    let mut cursor = first;
    sorted
        .into_iter()
        .map(|(id, r)| {
            let moved = r.translate(axis.vec(cursor - axis.lo(r)));
            cursor += axis.size(r) + gap;
            (id, moved)
        })
        .collect()
}

// ---------------------------------------------------------------- Magnétisme

/// Repère à dessiner pendant un déplacement.
#[derive(Clone, Debug, PartialEq)]
pub enum Guide {
    /// Ligne d'alignement : verticale (axe X, à l'abscisse `at`) ou
    /// horizontale (axe Y), de `from` à `to` le long de l'autre axe.
    Line { axis: Axis, at: f32, from: f32, to: f32 },
    /// Écart égal : segment de `a` à `b` le long de `axis`, à la hauteur
    /// (ou abscisse) `across`.
    Gap { axis: Axis, a: f32, b: f32, across: f32 },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap {
    /// Correction à ajouter au déplacement.
    pub offset: Vec2,
    pub guides: Vec<Guide>,
}

/// Une proposition de calage sur un axe : correction et repères d'écart.
struct Candidate {
    delta: f32,
    gaps: Vec<Guide>,
}

/// Bords et centre d'un rectangle sur un axe.
fn lines(axis: Axis, r: Rect) -> [f32; 3] {
    [axis.lo(r), axis.mid(r), axis.hi(r)]
}

fn overlaps_across(axis: Axis, a: Rect, b: Rect) -> bool {
    let o = axis.other();
    o.lo(a) < o.hi(b) && o.lo(b) < o.hi(a)
}

fn gap_guide(axis: Axis, from: Rect, to: Rect) -> Guide {
    let o = axis.other();
    // Le marqueur passe dans la zone commune aux deux blocs.
    let lo = o.lo(from).max(o.lo(to));
    let hi = o.hi(from).min(o.hi(to));
    Guide::Gap { axis, a: axis.hi(from), b: axis.lo(to), across: (lo + hi) / 2.0 }
}

/// Meilleur calage sur un axe pour le bloc `m` parmi `others`.
fn best_on_axis(axis: Axis, m: Rect, others: &[Rect], tol: f32) -> Option<Candidate> {
    let mut best: Option<Candidate> = None;
    let mut consider = |delta: f32, gaps: Vec<Guide>| {
        if delta.abs() <= tol && best.as_ref().is_none_or(|b| delta.abs() < b.delta.abs() - 1e-3) {
            best = Some(Candidate { delta, gaps });
        }
    };

    // 1. Bords et centres alignés.
    for o in others {
        for mine in lines(axis, m) {
            for theirs in lines(axis, *o) {
                consider(theirs - mine, Vec::new());
            }
        }
    }

    // 2. Écarts égaux avec les blocs de la même rangée.
    let mut row: Vec<Rect> = others.iter().copied().filter(|o| overlaps_across(axis, m, *o)).collect();
    row.sort_by(|a, b| axis.lo(*a).total_cmp(&axis.lo(*b)));
    let size = axis.size(m);
    for w in row.windows(2) {
        let (a, b) = (w[0], w[1]);
        let space = axis.lo(b) - axis.hi(a);
        if space <= 0.0 {
            continue;
        }
        // Au milieu de deux blocs.
        if size < space {
            let lo = (axis.hi(a) + axis.lo(b) - size) / 2.0;
            let target = m.translate(axis.vec(lo - axis.lo(m)));
            consider(lo - axis.lo(m), vec![gap_guide(axis, a, target), gap_guide(axis, target, b)]);
        }
        // À la suite d'une série régulière, après `b` ou avant `a`.
        let after = axis.hi(b) + space;
        let t = m.translate(axis.vec(after - axis.lo(m)));
        consider(after - axis.lo(m), vec![gap_guide(axis, a, b), gap_guide(axis, b, t)]);
        let before = axis.lo(a) - space - size;
        let t = m.translate(axis.vec(before - axis.lo(m)));
        consider(before - axis.lo(m), vec![gap_guide(axis, t, a), gap_guide(axis, a, b)]);
    }
    best
}

/// Lignes d'alignement effectives une fois `m` à sa place : pour chacun de
/// ses bords et de son centre, les blocs alignés au demi-point près.
fn alignment_lines(axis: Axis, m: Rect, others: &[Rect]) -> Vec<Guide> {
    let o = axis.other();
    let mut out = Vec::new();
    for at in lines(axis, m) {
        let hits: Vec<&Rect> = others.iter().filter(|r| lines(axis, **r).iter().any(|v| (v - at).abs() < 0.5)).collect();
        if hits.is_empty() {
            continue;
        }
        let from = hits.iter().map(|r| o.lo(**r)).fold(o.lo(m), f32::min);
        let to = hits.iter().map(|r| o.hi(**r)).fold(o.hi(m), f32::max);
        out.push(Guide::Line { axis, at, from, to });
    }
    out
}

/// Calage d'un bloc en mouvement (`m` = sa position voulue) sur les autres.
/// `tol` : distance maximale de capture, en unités du tableau.
pub fn snap_move(m: Rect, others: &[Rect], tol: f32) -> Snap {
    let mut offset = Vec2::ZERO;
    let mut gaps = Vec::new();
    for axis in [Axis::X, Axis::Y] {
        if let Some(c) = best_on_axis(axis, m, others, tol) {
            offset += axis.vec(c.delta);
            gaps.extend(c.gaps);
        }
    }
    let placed = m.translate(offset);
    let mut guides = alignment_lines(Axis::X, placed, others);
    guides.extend(alignment_lines(Axis::Y, placed, others));
    guides.extend(gaps);
    Snap { offset, guides }
}

/// Calage du coin bas-droit pendant un redimensionnement : le bord droit et
/// le bord bas viennent sur les bords ou centres des autres blocs.
pub fn snap_resize(r: Rect, others: &[Rect], tol: f32) -> Snap {
    let mut offset = Vec2::ZERO;
    for axis in [Axis::X, Axis::Y] {
        let edge = axis.hi(r);
        let best = others
            .iter()
            .flat_map(|o| lines(axis, *o))
            .map(|v| v - edge)
            .filter(|d| d.abs() <= tol)
            .min_by(|a, b| a.abs().total_cmp(&b.abs()));
        if let Some(d) = best {
            offset += axis.vec(d);
        }
    }
    let placed = Rect::from_min_max(r.min, r.max + offset);
    let mut guides = Vec::new();
    for axis in [Axis::X, Axis::Y] {
        let at = axis.hi(placed);
        guides.extend(alignment_lines(axis, placed, others).into_iter().filter(|g| matches!(g, Guide::Line { at: a, .. } if (a - at).abs() < 0.5)));
    }
    Snap { offset, guides }
}

/// Point de départ et d'arrivée d'un repère, pour le dessin.
pub fn guide_points(g: &Guide) -> (Pos2, Pos2) {
    match *g {
        Guide::Line { axis: Axis::X, at, from, to } => (pos2(at, from), pos2(at, to)),
        Guide::Line { axis: Axis::Y, at, from, to } => (pos2(from, at), pos2(to, at)),
        Guide::Gap { axis: Axis::X, a, b, across } => (pos2(a, across), pos2(b, across)),
        Guide::Gap { axis: Axis::Y, a, b, across } => (pos2(across, a), pos2(across, b)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }

    fn rects(v: &[Rect]) -> Vec<(Id, Rect)> {
        v.iter().enumerate().map(|(i, r)| (i as Id + 1, *r)).collect()
    }

    #[test]
    fn align_left_and_center() {
        let input = rects(&[r(10., 0., 50., 20.), r(40., 50., 100., 20.)]);
        let out = align(&input, AlignOp::Left);
        assert!(out.iter().all(|(_, r)| r.min.x == 10.));
        let out = align(&input, AlignOp::CenterX);
        // Encadrement de 10 à 140 : centre 75.
        assert!(out.iter().all(|(_, r)| (r.center().x - 75.).abs() < 1e-3));
        let out = align(&input, AlignOp::Bottom);
        assert!(out.iter().all(|(_, r)| r.max.y == 70.));
    }

    #[test]
    fn distribute_gives_equal_gaps_and_keeps_extremes() {
        let input = rects(&[r(0., 0., 50., 10.), r(70., 0., 20., 10.), r(300., 0., 100., 10.), r(120., 0., 40., 10.)]);
        let mut out = distribute(&input, Axis::X);
        out.sort_by(|a, b| a.1.min.x.total_cmp(&b.1.min.x));
        assert_eq!(out[0].1.min.x, 0.);
        assert_eq!(out[3].1.max.x, 400.);
        let gaps: Vec<f32> = out.windows(2).map(|w| w[1].1.min.x - w[0].1.max.x).collect();
        assert!(gaps.iter().all(|g| (g - gaps[0]).abs() < 1e-3), "{gaps:?}");
        // (400 - 210) / 3
        assert!((gaps[0] - 190. / 3.).abs() < 1e-3);
    }

    #[test]
    fn distribute_needs_three() {
        let input = rects(&[r(0., 0., 10., 10.), r(50., 0., 10., 10.)]);
        assert_eq!(distribute(&input, Axis::Y), input);
    }

    #[test]
    fn snaps_left_edge_and_draws_a_line() {
        let other = r(100., 0., 80., 40.);
        let s = snap_move(r(103., 200., 50., 30.), &[other], 6.);
        assert_eq!(s.offset, vec2(-3., 0.));
        assert!(s.guides.contains(&Guide::Line { axis: Axis::X, at: 100., from: 0., to: 230. }), "{:?}", s.guides);
    }

    #[test]
    fn snaps_centers() {
        let other = r(0., 0., 100., 100.);
        // Centre vertical à 52 au lieu de 50.
        let s = snap_move(r(300., 32., 40., 40.), &[other], 6.);
        assert_eq!(s.offset, vec2(0., -2.));
    }

    #[test]
    fn nothing_beyond_tolerance() {
        let s = snap_move(r(300., 300., 40., 40.), &[r(0., 0., 100., 100.)], 6.);
        assert_eq!(s, Snap::default());
    }

    #[test]
    fn snaps_to_equal_gaps_between_two_blocks() {
        let a = r(0., 0., 100., 50.);
        let b = r(300., 0., 100., 50.);
        // Bloc de 60 : place libre 200, écarts égaux de 70 -> gauche à 170.
        let s = snap_move(r(173., 400., 60., 50.).translate(vec2(0., -400.)), &[a, b], 6.);
        assert_eq!(s.offset.x, -3.);
        let gaps: Vec<&Guide> = s.guides.iter().filter(|g| matches!(g, Guide::Gap { .. })).collect();
        assert_eq!(gaps.len(), 2);
        assert!(gaps.contains(&&Guide::Gap { axis: Axis::X, a: 100., b: 170., across: 25. }));
    }

    #[test]
    fn continues_a_regular_series() {
        let a = r(0., 0., 50., 50.);
        let b = r(80., 0., 50., 50.); // écart 30
        // Après b avec le même écart : gauche à 160.
        let s = snap_move(r(164., 0., 50., 50.), &[a, b], 6.);
        assert_eq!(s.offset.x, -4.);
    }

    #[test]
    fn gaps_ignore_blocks_of_another_row() {
        let a = r(0., 0., 50., 50.);
        let b = r(80., 0., 50., 50.);
        let s = snap_move(r(164., 500., 50., 50.), &[a, b], 6.);
        assert!(s.guides.iter().all(|g| !matches!(g, Guide::Gap { .. })), "{:?}", s.guides);
    }

    #[test]
    fn resize_snaps_the_moving_edges_only() {
        let other = r(200., 0., 100., 100.);
        let s = snap_resize(Rect::from_min_max(pos2(0., 0.), pos2(197., 52.)), &[other], 6.);
        assert_eq!(s.offset, vec2(3., -2.), "bord droit sur 200, bas sur le centre 50");
        assert!(!s.guides.is_empty());
    }
}
