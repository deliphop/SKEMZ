//! Couleurs et mise en page du texte des formes.
//!
//! Une seule fonction construit la mise en page : l'affichage, l'éditeur et
//! l'export PDF l'utilisent tous, pour qu'ils coupent les lignes aux mêmes
//! endroits.

use crate::board::{Kind, Node, TextAlign};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Color32, FontId, Pos2, Rect, Stroke, Vec2, pos2};

pub const TEXT_DARK: Color32 = Color32::from_rgb(30, 30, 30);

pub fn c32(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

pub fn darker(c: [u8; 4]) -> Color32 {
    let f = |v: u8| (v as f32 * 0.55) as u8;
    Color32::from_rgb(f(c[0]), f(c[1]), f(c[2]))
}

pub fn is_dark(c: [u8; 4]) -> bool {
    (0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32) < 110.0
}

pub fn text_color(n: &Node) -> Color32 {
    let c = match n.kind {
        Kind::Text => c32(n.color),
        Kind::Sticky if is_dark(n.color) => Color32::WHITE,
        _ => TEXT_DARK,
    };
    fade(c, n.opacity.text)
}

/// Couleur rendue plus transparente (`a` de 0 à 1).
pub fn fade(c: Color32, a: f32) -> Color32 {
    if a >= 1.0 { c } else { c.gamma_multiply(a.max(0.0)) }
}

/// Taille d'écran arrondie au demi-point : limite le nombre de tailles
/// de police qu'egui doit préparer pendant un zoom.
pub fn screen_size(n: &Node, zoom: f32) -> f32 {
    ((n.font_size() * zoom * 2.0).round() / 2.0).clamp(1.0, 400.0)
}

/// Mise en page du texte `text` avec le style de `n`, au zoom `zoom`,
/// coupé à `wrap` (même unité que l'affichage).
pub fn job(n: &Node, text: &str, zoom: f32, wrap: f32) -> LayoutJob {
    let size = screen_size(n, zoom);
    let s = &n.style;
    let color = text_color(n);
    let line = Stroke::new((size / 14.0).max(1.0), color);
    let format = TextFormat {
        font_id: FontId::new(size, s.font.family(s.bold, s.italic)),
        color,
        underline: if s.underline { line } else { Stroke::NONE },
        strikethrough: if s.strike { line } else { Stroke::NONE },
        ..Default::default()
    };
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    job.wrap.max_width = wrap.max(1.0);
    job.halign = halign(n);
    // Garder les espaces en fin de ligne : sinon le curseur saute en tapant.
    job.keep_trailing_whitespace = true;
    job
}

pub fn halign(n: &Node) -> Align {
    match n.align() {
        TextAlign::Left => Align::LEFT,
        TextAlign::Center => Align::Center,
        TextAlign::Right => Align::RIGHT,
    }
}

/// Zone du texte (forme moins la marge), dans le repère de `rect`.
pub fn inner(n: &Node, rect: Rect, zoom: f32) -> Rect {
    rect.shrink(n.padding() * zoom)
}

/// Où dessiner un texte de taille `size` dans `inner` : point d'ancrage du
/// galley egui (bord gauche, centre ou bord droit selon l'alignement).
pub fn galley_pos(n: &Node, inner: Rect, size: Vec2) -> Pos2 {
    let x = match n.align() {
        TextAlign::Left => inner.min.x,
        TextAlign::Center => inner.center().x,
        TextAlign::Right => inner.max.x,
    };
    let y = if n.valign_center() { inner.center().y - size.y / 2.0 } else { inner.min.y };
    pos2(x, y)
}

// ---------------------------------------------------------------- Tableaux

pub const ERROR_RED: Color32 = Color32::from_rgb(200, 40, 40);

/// Alignement d'une case : celui choisi pour le tableau, sinon les nombres
/// à droite et le texte à gauche (comme dans un tableur).
pub fn cell_align(n: &Node, numeric: bool) -> TextAlign {
    n.style.align.unwrap_or(if numeric { TextAlign::Right } else { TextAlign::Left })
}

/// Mise en page du texte d'une case, à la taille d'écran `size`.
pub fn cell_job(n: &Node, text: &str, numeric: bool, error: bool, header: bool, size: f32, wrap: f32) -> LayoutJob {
    let s = &n.style;
    let color = fade(
        if error {
            ERROR_RED
        } else if header && is_dark(n.color) {
            Color32::WHITE
        } else {
            TEXT_DARK
        },
        n.opacity.text,
    );
    let line = Stroke::new((size / 14.0).max(1.0), color);
    let format = TextFormat {
        font_id: FontId::new(size, s.font.family(s.bold || header, s.italic)),
        color,
        underline: if s.underline { line } else { Stroke::NONE },
        strikethrough: if s.strike { line } else { Stroke::NONE },
        ..Default::default()
    };
    // Une case vide garde la hauteur d'une ligne.
    let text = if text.is_empty() { " " } else { text };
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    job.wrap.max_width = wrap.max(1.0);
    job.halign = match cell_align(n, numeric) {
        TextAlign::Left => Align::LEFT,
        TextAlign::Center => Align::Center,
        TextAlign::Right => Align::RIGHT,
    };
    job.keep_trailing_whitespace = true;
    job
}

/// Point d'ancrage du galley d'une case dans sa zone intérieure.
pub fn cell_pos(n: &Node, numeric: bool, inner: Rect) -> Pos2 {
    let x = match cell_align(n, numeric) {
        TextAlign::Left => inner.min.x,
        TextAlign::Center => inner.center().x,
        TextAlign::Right => inner.max.x,
    };
    pos2(x, inner.min.y)
}

// ---------------------------------------------------------------- Fiches

/// Taille des lignes de fiche affichées sous un objet (unités du tableau).
pub const FICHE_SIZE: f32 = 12.0;
/// Écart entre le bas de l'objet et la première ligne.
pub const FICHE_GAP: f32 = 4.0;
pub const FICHE_COLOR: Color32 = Color32::from_rgb(55, 55, 60);

/// Une ligne de fiche (le nom en gras), à la taille `size`.
pub fn fiche_job(line: &str, bold: bool, size: f32, color: Color32) -> LayoutJob {
    let font = FontId::new(size, crate::fonts::FontChoice::Inter.family(bold, false));
    LayoutJob::simple_singleline(line.to_owned(), font, color)
}

/// Lignes à afficher sous `n`, avec leur rectangle (unités du tableau),
/// centrées sous l'objet. `layout` mesure une ligne à la taille FICHE_SIZE.
pub fn fiche_placed(n: &Node, measure: &dyn Fn(&str, bool) -> Vec2) -> Vec<(String, bool, Rect)> {
    let mut y = n.rect.max.y + FICHE_GAP;
    crate::fiche::node_lines(n)
        .into_iter()
        .map(|(line, bold)| {
            let size = measure(&line, bold);
            let r = Rect::from_min_size(pos2(n.rect.center().x - size.x / 2.0, y), size);
            y += size.y;
            (line, bold, r)
        })
        .collect()
}
