//! Export PDF vectoriel.
//!
//! Le tableau est d'abord décrit en SVG (formes, flèches, textes, images),
//! puis converti en PDF par svg2pdf. Les textes restent du vrai texte
//! (sélectionnable, net à tout zoom) avec les polices embarquées, et les
//! logos SVG restent vectoriels.
//!
//! Pour que le PDF coupe les lignes exactement comme l'écran, la mise en page
//! du texte vient d'egui (`text::job`) : on ne fait que recopier la position
//! de chaque ligne.

use crate::board::{Board, End, Id, Kind, Node};
use crate::fiche::{self, Report};
use crate::route;
use crate::text::{self, c32, darker, fade, is_dark};
use egui::text::LayoutJob;
use egui::{Color32, FontId, Galley, Pos2, Rect, Vec2, vec2};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::Arc;

/// Rayon des coudes de flèches, identique à l'écran.
pub const CORNER: f32 = 14.0;
const HEAD: f32 = 12.0;
const STROKE: f32 = 2.0;
pub const LABEL_SIZE: f32 = 15.0;

const MM: f32 = 72.0 / 25.4;
/// Taille maximale d'une page PDF (200 pouces).
const MAX_PAGE: f32 = 14_400.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paper {
    /// Page à la taille du contenu.
    Fit,
    A4,
    A3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Auto,
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub paper: Paper,
    pub orientation: Orientation,
    pub only_selection: bool,
    /// Pages en plus : liste du matériel, connexions, plan d'adressage.
    pub bom: bool,
    pub connections: bool,
    pub ip_plan: bool,
    /// Les mêmes tableaux en CSV à côté du PDF (écrits par l'appelant).
    pub csv: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { paper: Paper::Fit, orientation: Orientation::Auto, only_selection: false, bom: false, connections: false, ip_plan: false, csv: false }
    }
}

impl Options {
    pub fn any_report(&self) -> bool {
        self.bom || self.connections || self.ip_plan
    }
}

/// Mise en page du texte, fournie par l'appelant (contexte egui).
pub type Layout<'a> = &'a dyn Fn(LayoutJob) -> Arc<Galley>;

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn paint(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}\" fill-opacity=\"{:.3}", a as f32 / 255.0)
    }
}

/// Couleur de trait, avec son opacité si elle n'est pas pleine.
fn spaint(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}\" stroke-opacity=\"{:.3}", a as f32 / 255.0)
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Ce qui part dans le PDF.
struct Scope {
    nodes: Vec<Id>,
    edges: Vec<Id>,
}

fn scope(board: &Board, selection: &[Id], only_selection: bool) -> Scope {
    if !only_selection || selection.is_empty() {
        return Scope { nodes: board.nodes.iter().map(|n| n.id).collect(), edges: board.edges.iter().map(|e| e.id).collect() };
    }
    let picked: HashSet<Id> = selection.iter().copied().collect();
    let mut edges: Vec<Id> = Vec::new();
    // Une flèche est gardée si toutes ses formes sont sélectionnées. Les
    // branches suivent leur flèche mère : on itère jusqu'à stabilité.
    loop {
        let before = edges.len();
        for e in &board.edges {
            if edges.contains(&e.id) {
                continue;
            }
            let ok = |end: End| match end {
                End::Node(id) | End::Pin { id, .. } => picked.contains(&id),
                End::Edge { id, .. } => edges.contains(&id),
                End::Point(_) => true,
            };
            let touches_shape = e.from.node_id().is_some() || e.to.node_id().is_some();
            if touches_shape && ok(e.from) && ok(e.to) {
                edges.push(e.id);
            }
        }
        if edges.len() == before {
            break;
        }
    }
    let nodes = board.nodes.iter().map(|n| n.id).filter(|id| picked.contains(id)).collect();
    Scope { nodes, edges }
}

fn label_job(label: &str, color: Color32) -> LayoutJob {
    LayoutJob::simple_singleline(label.to_owned(), FontId::proportional(LABEL_SIZE), color)
}

fn label_color(c: [u8; 4]) -> Color32 {
    if is_dark(c) { c32(c) } else { darker(c) }
}

/// Description SVG du tableau (ou de la sélection) pour la page demandée.
pub fn to_svg(board: &Board, selection: &[Id], opts: Options, layout: Layout) -> Result<String, String> {
    let sc = scope(board, selection, opts.only_selection);
    if sc.nodes.is_empty() && sc.edges.is_empty() {
        return Err("Rien à exporter : le tableau est vide.".into());
    }
    let routes = route::route_all(board);

    // Encadrement du contenu.
    let mut bounds = Rect::NOTHING;
    let measure = |line: &str, bold: bool| layout(text::fiche_job(line, bold, text::FICHE_SIZE, Color32::BLACK)).size();
    for id in &sc.nodes {
        if let Some(n) = board.node(*id) {
            bounds = bounds.union(n.rect);
            for (_, _, r) in text::fiche_placed(n, &measure) {
                bounds = bounds.union(r);
            }
        }
    }
    for id in &sc.edges {
        if let Some(p) = routes.get(id) {
            for q in p {
                bounds.extend_with(*q);
            }
            if let Some(e) = board.edge(*id)
                && let label = fiche::edge_text(e)
                && !label.is_empty()
            {
                let g = layout(label_job(&label, Color32::BLACK));
                bounds = bounds.union(Rect::from_center_size(route::point_at(p, 0.5), g.size()));
            }
        }
    }
    let bounds = bounds.expand(HEAD);

    // Page et cadrage.
    let (page, view) = match opts.paper {
        Paper::Fit => {
            let view = bounds.expand(32.0);
            let k = (MAX_PAGE / view.width().max(view.height())).min(1.0);
            (view.size() * k, view)
        }
        Paper::A4 | Paper::A3 => {
            let (w, h) = if opts.paper == Paper::A4 { (210.0, 297.0) } else { (297.0, 420.0) };
            let landscape = match opts.orientation {
                Orientation::Auto => bounds.width() > bounds.height(),
                Orientation::Portrait => false,
                Orientation::Landscape => true,
            };
            let page = if landscape { vec2(h, w) } else { vec2(w, h) } * MM;
            let margin = 10.0 * MM;
            let scale = ((page.x - 2.0 * margin) / bounds.width()).min((page.y - 2.0 * margin) / bounds.height());
            (page, Rect::from_center_size(bounds.center(), page / scale))
        }
    };

    let mut s = String::new();
    let _ = write!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{:.2}" height="{:.2}" viewBox="{:.2} {:.2} {:.2} {:.2}">"#,
        page.x,
        page.y,
        view.min.x,
        view.min.y,
        view.width(),
        view.height()
    );
    let _ = write!(s, r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="#ffffff"/>"##, view.min.x, view.min.y, view.width(), view.height());

    // Les flèches d'abord, sous les formes, comme à l'écran.
    for e in board.edges.iter().filter(|e| sc.edges.contains(&e.id)) {
        let Some(path) = routes.get(&e.id) else { continue };
        edge_svg(&mut s, path, c32(e.color), e.from.edge_id().is_some(), e.heads, e.dashed);
    }
    for (i, n) in board.nodes.iter().filter(|n| sc.nodes.contains(&n.id)).enumerate() {
        node_svg(&mut s, board, n, i, layout);
    }
    // Lignes des fiches, sous chaque objet.
    for n in board.nodes.iter().filter(|n| sc.nodes.contains(&n.id)) {
        for (line, bold, r) in text::fiche_placed(n, &measure) {
            let g = layout(text::fiche_job(&line, bold, text::FICHE_SIZE, text::FICHE_COLOR));
            galley_svg(&mut s, &g, r.min, text::FICHE_COLOR, &FontSpec { bold, ..FontSpec::label_sized(text::FICHE_SIZE) });
        }
    }
    for e in board.edges.iter().filter(|e| sc.edges.contains(&e.id)) {
        let label = fiche::edge_text(e);
        if label.is_empty() {
            continue;
        }
        let Some(path) = routes.get(&e.id) else { continue };
        let color = label_color(e.color);
        let g = layout(label_job(&label, color));
        let at = route::point_at(path, 0.5);
        let r = Rect::from_center_size(at, g.size());
        let bg = r.expand2(vec2(6.0, 2.0));
        let _ = write!(s, r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="3" fill="#ffffff"/>"##, bg.min.x, bg.min.y, bg.width(), bg.height());
        galley_svg(&mut s, &g, r.min, color, &FontSpec::label());
    }
    s.push_str("</svg>");
    Ok(s)
}

/// Police utilisée pour un texte, telle que le PDF doit la demander.
pub(crate) struct FontSpec {
    pub(crate) choice: crate::fonts::FontChoice,
    pub(crate) size: f32,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) underline: bool,
    pub(crate) strike: bool,
}

impl FontSpec {
    fn of(n: &Node) -> Self {
        FontSpec {
            choice: n.style.font,
            size: n.font_size(),
            bold: n.style.bold,
            italic: n.style.italic,
            underline: n.style.underline,
            strike: n.style.strike,
        }
    }

    fn label() -> Self {
        Self::label_sized(LABEL_SIZE)
    }

    fn label_sized(size: f32) -> Self {
        FontSpec {
            choice: crate::fonts::FontChoice::Inter,
            size,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
        }
    }
}

/// Recopie chaque ligne d'un galley egui en éléments <text> à la même place.
///
/// Chaque ligne est découpée en segments de même police : les caractères
/// absents de la police choisie passent en Inter du même style, exactement
/// comme à l'écran. Chaque segment est placé à la position calculée par
/// egui, ce qui évite toute réinterprétation par le convertisseur PDF.
pub(crate) fn galley_svg(s: &mut String, g: &Galley, pos: Pos2, color: Color32, f: &FontSpec) {
    use crate::fonts::{FontChoice, has_glyph};
    let mut deco = Vec::new();
    if f.underline {
        deco.push("underline");
    }
    if f.strike {
        deco.push("line-through");
    }
    let deco = if deco.is_empty() { String::new() } else { format!(r#" text-decoration="{}""#, deco.join(" ")) };
    let primary = |c: char| c.is_whitespace() || f.choice == FontChoice::Inter || has_glyph(f.choice, f.bold, f.italic, c);
    for row in &g.rows {
        let glyphs = &row.row.glyphs;
        let origin = pos + row.pos.to_vec2();
        let mut i = 0;
        while i < glyphs.len() {
            let main = primary(glyphs[i].chr);
            let mut j = i;
            while j < glyphs.len() && primary(glyphs[j].chr) == main {
                j += 1;
            }
            let run = &glyphs[i..j];
            i = j;
            // Espaces de début et de fin : la position suffit.
            let Some(a) = run.iter().position(|gl| !gl.chr.is_whitespace()) else { continue };
            let b = run.iter().rposition(|gl| !gl.chr.is_whitespace()).unwrap_or(a);
            let text: String = run[a..=b].iter().map(|gl| gl.chr).collect();
            let family = if main { f.choice.family_name() } else { FontChoice::Inter.family_name() };
            let _ = write!(
                s,
                r#"<text x="{:.2}" y="{:.2}" xml:space="preserve" font-family="{family}" font-size="{:.2}" font-weight="{}" font-style="{}" fill="{}"{deco}>{}</text>"#,
                origin.x + run[a].pos.x,
                origin.y + run[a].pos.y,
                f.size,
                if f.bold { 700 } else { 400 },
                if f.italic { "italic" } else { "normal" },
                paint(color),
                esc(&text)
            );
        }
    }
}

fn node_svg(s: &mut String, board: &Board, n: &Node, index: usize, layout: Layout) {
    let r = n.rect;
    match n.kind {
        Kind::Sticky => {
            let sh = r.translate(vec2(2.0, 4.0));
            let a = n.opacity.fill;
            let _ = write!(s, r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="3" fill="#000000" fill-opacity="{:.3}"/>"##, sh.min.x, sh.min.y, sh.width(), sh.height(), 0.11 * a);
            let _ = write!(s, r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="3" fill="{}"/>"#, r.min.x, r.min.y, r.width(), r.height(), paint(fade(c32(n.color), a)));
        }
        Kind::Rect => {
            let mut fill = n.color;
            fill[3] = 90;
            // Trait « intérieur » comme à l'écran : on rentre de la demi-épaisseur.
            let i = r.shrink(STROKE / 2.0);
            let _ = write!(
                s,
                r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="6" fill="{}" stroke="{}" stroke-width="{STROKE}"/>"#,
                i.min.x,
                i.min.y,
                i.width(),
                i.height(),
                paint(fade(c32(fill), n.opacity.fill)),
                spaint(fade(darker(n.color), n.opacity.stroke))
            );
        }
        Kind::Ellipse => {
            let mut fill = n.color;
            fill[3] = 90;
            let c = r.center();
            let _ = write!(
                s,
                r#"<ellipse cx="{:.2}" cy="{:.2}" rx="{:.2}" ry="{:.2}" fill="{}" stroke="{}" stroke-width="{STROKE}"/>"#,
                c.x,
                c.y,
                r.width() / 2.0,
                r.height() / 2.0,
                paint(fade(c32(fill), n.opacity.fill)),
                spaint(fade(darker(n.color), n.opacity.stroke))
            );
        }
        Kind::Image => {
            if let Some(asset) = n.image.as_ref().and_then(|k| board.assets.get(k)) {
                let _ = write!(
                    s,
                    r#"<image x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" opacity="{:.3}" preserveAspectRatio="none" href="data:{};base64,{}"/>"#,
                    r.min.x,
                    r.min.y,
                    r.width(),
                    r.height(),
                    n.opacity.fill,
                    asset.mime,
                    asset.data
                );
            }
        }
        Kind::Table => {
            table_svg(s, n, index, layout);
            return;
        }
        Kind::Text => {}
    }
    if !n.kind.has_text() || n.text.trim().is_empty() {
        return;
    }
    let inner = text::inner(n, r, 1.0);
    let g = layout(text::job(n, &n.text, 1.0, inner.width()));
    let pos = text::galley_pos(n, inner, g.size());
    // Le texte qui déborde est coupé au bord de la forme, comme à l'écran.
    let _ = write!(
        s,
        r#"<clipPath id="c{index}"><rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}"/></clipPath><g clip-path="url(#c{index})">"#,
        r.min.x,
        r.min.y,
        r.width(),
        r.height()
    );
    galley_svg(s, &g, pos, text::text_color(n), &FontSpec::of(n));
    s.push_str("</g>");
}

/// Tableau : fond, ligne d'en-tête, grille, puis le texte de chaque case,
/// mis en page comme à l'écran (mêmes coupures de lignes).
fn table_svg(s: &mut String, n: &Node, index: usize, layout: Layout) {
    use crate::table::{PAD_X, PAD_Y};
    let Some(t) = &n.table else { return };
    let r = n.rect;
    let (fa, sa) = (n.opacity.fill, n.opacity.stroke);
    let grid = spaint(fade(Color32::from_gray(200), sa));
    let _ = write!(s, r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="3" fill="{}"/>"#, r.min.x, r.min.y, r.width(), r.height(), paint(fade(Color32::WHITE, fa)));
    if t.header {
        let mut fill = n.color;
        fill[3] = 150;
        let h = t.rows[0];
        let _ = write!(
            s,
            r#"<path d="M {x0:.2} {y1:.2} V {y3:.2} Q {x0:.2} {y0:.2} {x3:.2} {y0:.2} H {x4:.2} Q {x1:.2} {y0:.2} {x1:.2} {y3:.2} V {y1:.2} Z" fill="{}"/>"#,
            paint(fade(c32(fill), fa)),
            x0 = r.min.x,
            x1 = r.max.x,
            x3 = r.min.x + 3.0,
            x4 = r.max.x - 3.0,
            y0 = r.min.y,
            y3 = r.min.y + 3.0,
            y1 = r.min.y + h
        );
    }
    let mut x = r.min.x;
    for w in &t.cols[..t.n_cols() - 1] {
        x += w;
        let _ = write!(s, r#"<line x1="{x:.2}" y1="{:.2}" x2="{x:.2}" y2="{:.2}" stroke="{grid}" stroke-width="1"/>"#, r.min.y, r.max.y);
    }
    let mut y = r.min.y;
    for h in &t.rows[..t.n_rows() - 1] {
        y += h;
        let _ = write!(s, r#"<line x1="{:.2}" y1="{y:.2}" x2="{:.2}" y2="{y:.2}" stroke="{grid}" stroke-width="1"/>"#, r.min.x, r.max.x);
    }
    let i = r.shrink(0.75);
    let _ = write!(
        s,
        r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="3" fill="none" stroke="{}" stroke-width="1.5"/>"#,
        i.min.x,
        i.min.y,
        i.width(),
        i.height(),
        spaint(fade(darker(n.color), sa))
    );
    let shown = t.evaluate();
    let size = n.font_size();
    for (ri, row) in shown.iter().enumerate() {
        for (ci, v) in row.iter().enumerate() {
            if v.text.is_empty() {
                continue;
            }
            let header = ri == 0 && t.header;
            let cr = t.cell_rect(r.min, ri, ci);
            let inner = cr.shrink2(vec2(PAD_X, PAD_Y));
            let g = layout(text::cell_job(n, &v.text, v.numeric, v.error, header, size, inner.width()));
            let pos = text::cell_pos(n, v.numeric, inner);
            let color = fade(
                if v.error {
                    text::ERROR_RED
                } else if header && is_dark(n.color) {
                    Color32::WHITE
                } else {
                    text::TEXT_DARK
                },
                n.opacity.text,
            );
            let mut f = FontSpec::of(n);
            f.bold |= header;
            let _ = write!(
                s,
                r#"<clipPath id="t{index}-{ri}-{ci}"><rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}"/></clipPath><g clip-path="url(#t{index}-{ri}-{ci})">"#,
                cr.min.x,
                cr.min.y,
                cr.width(),
                cr.height()
            );
            galley_svg(s, &g, pos, color, &f);
            s.push_str("</g>");
        }
    }
}

/// Tracé d'une flèche : ligne à coudes arrondis et pointe ouverte.
fn edge_svg(s: &mut String, pts: &[Pos2], color: Color32, branch: bool, heads: crate::board::Heads, dashed: bool) {
    if pts.len() < 2 {
        return;
    }
    let mut d = format!("M{:.2},{:.2}", pts[0].x, pts[0].y);
    for w in pts.windows(3) {
        let (a, v, b) = (w[0], w[1], w[2]);
        let (din, dout) = (v - a, b - v);
        let r = CORNER.min(din.length() / 2.0).min(dout.length() / 2.0);
        if r < 0.5 {
            let _ = write!(d, " L{:.2},{:.2}", v.x, v.y);
            continue;
        }
        let p0 = v - din.normalized() * r;
        let p2 = v + dout.normalized() * r;
        let _ = write!(d, " L{:.2},{:.2} Q{:.2},{:.2} {:.2},{:.2}", p0.x, p0.y, v.x, v.y, p2.x, p2.y);
    }
    let tip = *pts.last().unwrap();
    let _ = write!(d, " L{:.2},{:.2}", tip.x, tip.y);
    let col = hex(color);
    let dash = if dashed { format!(r#" stroke-dasharray="{:.1} {:.1}""#, 3.5 * STROKE + 3.0, 2.5 * STROKE + 3.0) } else { String::new() };
    let _ = write!(s, r#"<path d="{d}" fill="none" stroke="{col}" stroke-width="{STROKE}" stroke-linecap="round" stroke-linejoin="round"{dash}/>"#);
    if heads != crate::board::Heads::None {
        chevron_svg(s, pts[pts.len() - 2], tip, &col);
    }
    if heads == crate::board::Heads::Both && !branch {
        chevron_svg(s, pts[1], pts[0], &col);
    }
    if branch {
        let _ = write!(s, r#"<circle cx="{:.2}" cy="{:.2}" r="3.5" fill="{col}"/>"#, pts[0].x, pts[0].y);
    }
}

/// Pointe ouverte en `tip`, venant de `prev`.
fn chevron_svg(s: &mut String, prev: Pos2, tip: Pos2, col: &str) {
    let dir = tip - prev;
    if dir.length() >= 0.5 {
        let dir = dir.normalized();
        let head = HEAD.min((tip - prev).length() * 0.8).max(4.0);
        let rot = |v: Vec2, ang: f32| vec2(v.x * ang.cos() - v.y * ang.sin(), v.x * ang.sin() + v.y * ang.cos());
        let back = -dir * head;
        let (l, r) = (tip + rot(back, 0.7), tip + rot(back, -0.7));
        let _ = write!(
            s,
            r#"<path d="M{:.2},{:.2} L{:.2},{:.2} L{:.2},{:.2}" fill="none" stroke="{col}" stroke-width="{STROKE}" stroke-linecap="round" stroke-linejoin="round"/>"#,
            l.x,
            l.y,
            tip.x,
            tip.y,
            r.x,
            r.y
        );
    }
}

/// Convertit le SVG en PDF, avec nos polices et nos images.
pub fn svg_to_pdf(svg: &str) -> Result<Vec<u8>, String> {
    let opt = usvg::Options { fontdb: Arc::new(crate::fonts::database()), ..Default::default() };
    let tree = usvg::Tree::from_str(svg, &opt).map_err(|e| format!("Export impossible (SVG) : {e}"))?;
    svg2pdf::to_pdf(&tree, svg2pdf::ConversionOptions::default(), svg2pdf::PageOptions::default())
        .map_err(|e| format!("Export impossible (PDF) : {e:?}"))
}

/// Tableaux demandés dans `opts`, pour ce qui part dans le PDF.
pub fn reports(board: &Board, selection: &[Id], opts: Options) -> Vec<Report> {
    let sc = scope(board, selection, opts.only_selection);
    let mut b = board.clone();
    b.nodes.retain(|n| sc.nodes.contains(&n.id));
    b.edges.retain(|e| sc.edges.contains(&e.id));
    let mut out = Vec::new();
    if opts.bom {
        out.push(fiche::bom(&b));
    }
    if opts.connections {
        out.push(fiche::connections(&b));
    }
    if opts.ip_plan {
        out.push(fiche::ip_plan(&b));
    }
    out
}

/// Fichiers CSV à écrire à côté du PDF : « schema-materiel.csv »…
pub fn csv_files(pdf: &std::path::Path, reports: &[Report]) -> Vec<(std::path::PathBuf, String)> {
    let stem = pdf.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "schema".into());
    reports.iter().map(|r| (pdf.with_file_name(format!("{stem}-{}.csv", r.file_suffix)), fiche::to_csv(r))).collect()
}

/// PDF du schéma, suivi des pages de tableaux demandées. `doc` : nom du
/// schéma, en pied de ces pages.
pub fn to_pdf(board: &Board, selection: &[Id], opts: Options, doc: &str, layout: Layout) -> Result<Vec<u8>, String> {
    let svg = to_svg(board, selection, opts, layout)?;
    if !opts.any_report() {
        return svg_to_pdf(&svg);
    }
    let mut pages = vec![svg];
    pages.extend(crate::rapport::report_svgs(&reports(board, selection, opts), doc, layout));
    crate::rapport::svgs_to_pdf(&pages)
}

/// Exécute `f` avec un contexte egui dont les polices sont prêtes, sans
/// fenêtre (tests, serveur MCP).
pub fn with_layout<R>(f: impl FnOnce(Layout) -> R) -> R {
    let ctx = egui::Context::default();
    crate::fonts::install(&ctx);
    let mut out = None;
    let mut f = Some(f);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let ctx = ui.ctx().clone();
        let layout = move |job: LayoutJob| ctx.fonts_mut(|fo| fo.layout_job(job));
        if let Some(f) = f.take() {
            out = Some(f(&layout));
        }
    });
    // Pas de carte graphique ici : on jette les textures préparées.
    output.textures_delta.clear();
    out.expect("la passe egui a bien été exécutée")
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::board::{EdgeStyle, TextStyle};
    use crate::fonts::FontChoice;
    use egui::pos2;

    pub use super::with_layout;

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }

    pub fn sample() -> Board {
        let mut b = Board::default();
        let a = b.add_node(Kind::Rect, r(0., 0., 220., 120.), [255, 255, 255, 255]);
        b.nodes[0].text = "Matrice vidéo\n• entrée SDI & HDMI".into();
        let c = b.add_node(Kind::Sticky, r(400., 0., 180., 180.), [255, 226, 110, 255]);
        b.nodes[1].text = "Note <importante>".into();
        b.nodes[1].style = TextStyle { font: FontChoice::Serif, bold: true, italic: true, underline: true, ..Default::default() };
        let e = b.add_edge(End::Node(a), End::Node(c), [70, 170, 240, 255], EdgeStyle::Elbow);
        b.edge_mut(e).unwrap().label = "SDI".into();
        let key = b.add_asset(crate::images::tests::LOGO_SVG.as_bytes(), "image/svg+xml");
        b.add_image(key, r(0., 300., 120., 40.));
        b
    }

    #[test]
    fn svg_contains_everything_escaped() {
        let svg = with_layout(|l| to_svg(&sample(), &[], Options::default(), l)).unwrap();
        assert!(svg.contains(">Matrice vidéo</text>"));
        assert!(svg.contains("entrée SDI &amp; HDMI"), "& échappé");
        assert!(svg.contains("Note &lt;importante&gt;"), "< > échappés");
        assert!(svg.contains(r#"font-family="Source Serif 4""#) && svg.contains(r#"font-style="italic""#));
        assert!(svg.contains("text-decoration=\"underline\""));
        assert!(svg.contains(">SDI</text>"), "étiquette de flèche");
        assert!(svg.contains("data:image/svg+xml;base64,"), "logo embarqué");
    }

    #[test]
    fn pdf_is_produced_with_embedded_fonts() {
        let pdf = with_layout(|l| to_pdf(&sample(), &[], Options::default(), "essai", l)).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        let raw = String::from_utf8_lossy(&pdf);
        assert!(raw.contains("FontFile2") || raw.contains("FontFile3"), "les polices sont incluses");
    }

    #[test]
    fn paper_sizes_and_orientation() {
        let b = sample(); // plus large que haut
        let svg = with_layout(|l| to_svg(&b, &[], Options { paper: Paper::A4, ..Default::default() }, l)).unwrap();
        assert!(svg.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" width="841.89" height="595.28""#), "A4 paysage : {}", &svg[..120]);
        let svg = with_layout(|l| to_svg(&b, &[], Options { paper: Paper::A3, orientation: Orientation::Portrait, ..Default::default() }, l)).unwrap();
        assert!(svg.contains(r#"width="841.89" height="1190.55""#), "A3 portrait");
    }

    #[test]
    fn selection_only_keeps_inner_arrows() {
        let b = sample();
        let (a, c) = (b.nodes[0].id, b.nodes[1].id);
        let opts = Options { only_selection: true, ..Default::default() };
        let svg = with_layout(|l| to_svg(&b, &[a], opts, l)).unwrap();
        assert!(svg.contains("Matrice") && !svg.contains("importante") && !svg.contains(">SDI<"));
        let svg = with_layout(|l| to_svg(&b, &[a, c], opts, l)).unwrap();
        assert!(svg.contains(">SDI<"), "la flèche entre deux formes choisies part avec elles");
    }

    /// `TABLEAU_PDF_OUT=/chemin.pdf cargo test write_sample_pdf -- --ignored`
    #[test]
    #[ignore]
    fn write_sample_pdf() {
        let out = std::env::var("TABLEAU_PDF_OUT").expect("TABLEAU_PDF_OUT");
        let src = std::env::var("TABLEAU_BOARD_IN").ok();
        let b = match src {
            Some(p) => Board::from_json(&std::fs::read_to_string(p).unwrap()).unwrap(),
            None => sample(),
        };
        let paper = match std::env::var("TABLEAU_PAPER").as_deref() {
            Ok("A4") => Paper::A4,
            Ok("A3") => Paper::A3,
            _ => Paper::Fit,
        };
        let opts = Options { paper, ..Default::default() };
        let svg = with_layout(|l| to_svg(&b, &[], opts, l)).unwrap();
        if let Ok(p) = std::env::var("TABLEAU_SVG_OUT") {
            std::fs::write(p, &svg).unwrap();
        }
        std::fs::write(out, svg_to_pdf(&svg).unwrap()).unwrap();
    }

    #[test]
    fn missing_glyphs_fall_back_per_character_like_the_screen() {
        let mut b = Board::default();
        b.add_node(Kind::Sticky, r(0., 0., 200., 200.), [255, 226, 110, 255]);
        b.nodes[0].text = "    ◦ pain".into();
        b.nodes[0].style = TextStyle { font: FontChoice::Serif, bold: true, ..Default::default() };
        let svg = with_layout(|l| to_svg(&b, &[], Options::default(), l)).unwrap();
        assert!(svg.contains(r##"font-family="Inter" font-size="16.00" font-weight="700" font-style="normal" fill="#1e1e1e">◦</text>"##), "{svg}");
        assert!(svg.contains(r##"font-family="Source Serif 4" font-size="16.00" font-weight="700" font-style="normal" fill="#1e1e1e">pain</text>"##), "{svg}");
    }

    #[test]
    fn empty_board_gives_a_message() {
        let err = with_layout(|l| to_svg(&Board::default(), &[], Options::default(), l)).unwrap_err();
        assert!(err.contains("vide"));
    }
}
