//! Pages de tableaux ajoutées au PDF (matériel, connexions, adresses IP)
//! et assemblage d'un PDF de plusieurs pages.
//!
//! Chaque page est décrite en SVG, comme le schéma, avec la mise en page du
//! texte d'egui : mêmes polices, texte sélectionnable dans le PDF.

use crate::export::{FontSpec, Layout, galley_svg};
use crate::fiche::Report;
use crate::fonts::FontChoice;
use egui::text::LayoutJob;
use egui::{Color32, FontId, Galley, Pos2, pos2};
use std::fmt::Write as _;
use std::sync::Arc;

/// A4 paysage, en points.
const PAGE_W: f32 = 841.89;
const PAGE_H: f32 = 595.28;
const MARGIN: f32 = 36.0;
const SIZE: f32 = 9.0;
const PAD_X: f32 = 4.0;
const PAD_Y: f32 = 3.0;
const MIN_COL: f32 = 34.0;
const FOOTER: f32 = 22.0;

const INK: Color32 = Color32::from_rgb(30, 30, 30);
const GREY: Color32 = Color32::from_rgb(110, 110, 115);
const RED: Color32 = Color32::from_rgb(190, 30, 30);

fn spec(size: f32, bold: bool) -> FontSpec {
    FontSpec { choice: FontChoice::Inter, size, bold, italic: false, underline: false, strike: false }
}

fn font(size: f32, bold: bool) -> FontId {
    FontId::new(size, FontChoice::Inter.family(bold, false))
}

fn line(layout: Layout, text: &str, size: f32, bold: bool, color: Color32) -> Arc<Galley> {
    layout(LayoutJob::simple_singleline(text.to_owned(), font(size, bold), color))
}

fn wrapped(layout: Layout, text: &str, bold: bool, color: Color32, width: f32) -> Arc<Galley> {
    layout(LayoutJob::simple(text.to_owned(), font(SIZE, bold), color, width.max(10.0)))
}

/// Largeurs de colonnes : la largeur naturelle si tout tient, sinon les
/// colonnes les plus larges sont ramenées à une même limite (et passent
/// à la ligne).
pub fn column_widths(natural: &[f32], avail: f32) -> Vec<f32> {
    let nat: Vec<f32> = natural.iter().map(|w| w.max(MIN_COL)).collect();
    if nat.iter().sum::<f32>() <= avail {
        return nat;
    }
    // Limite `cap` telle que somme(min(w, cap)) = avail.
    let (mut lo, mut hi) = (MIN_COL, nat.iter().copied().fold(MIN_COL, f32::max));
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if nat.iter().map(|w| w.min(mid)).sum::<f32>() > avail {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    nat.iter().map(|w| w.min(lo)).collect()
}

/// Corps d'une page (sans l'en-tête <svg> ni le pied de page).
struct Page {
    body: String,
}

fn rect(s: &mut String, x: f32, y: f32, w: f32, h: f32, fill: &str) {
    let _ = write!(s, r#"<rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" fill="{fill}"/>"#);
}

fn hline(s: &mut String, x: f32, y: f32, w: f32, color: &str, width: f32) {
    let _ = write!(s, r#"<path d="M{x:.2},{y:.2} H{:.2}" stroke="{color}" stroke-width="{width}" fill="none"/>"#, x + w);
}

/// Met un tableau en pages.
fn report_pages(r: &Report, layout: Layout) -> Vec<Page> {
    let avail = PAGE_W - 2.0 * MARGIN;
    let n = r.headers.len();
    let mut natural = vec![0.0f32; n];
    let all_rows = r.rows.iter().chain(r.total.iter());
    for (i, h) in r.headers.iter().enumerate() {
        natural[i] = line(layout, h, SIZE, true, INK).size().x;
    }
    for row in all_rows {
        for (i, c) in row.iter().enumerate().take(n) {
            let w = c.lines().map(|l| line(layout, l, SIZE, false, INK).size().x).fold(0.0, f32::max);
            natural[i] = natural[i].max(w);
        }
    }
    let widths = column_widths(&natural.iter().map(|w| w + 2.0 * PAD_X + 1.0).collect::<Vec<_>>(), avail);
    let xs: Vec<f32> = widths.iter().scan(MARGIN, |x, w| {
        let at = *x;
        *x += w;
        Some(at)
    }).collect();
    let table_w: f32 = widths.iter().sum();

    let mut pages = Vec::new();
    let mut s = String::new();
    let mut y;

    // Titre (et « suite » sur les pages suivantes), puis ligne d'en-tête.
    let start = |s: &mut String, cont: bool| -> f32 {
        let title = if cont { format!("{} (suite)", r.title) } else { r.title.to_string() };
        let g = line(layout, &title, 16.0, true, INK);
        let mut y = MARGIN;
        galley_svg(s, &g, pos2(MARGIN, y), INK, &spec(16.0, true));
        y += g.size().y + 4.0;
        if !cont && let Some(note) = &r.note {
            let g = wrapped(layout, note, false, GREY, avail);
            galley_svg(s, &g, pos2(MARGIN, y), GREY, &spec(SIZE, false));
            y += g.size().y + 2.0;
        }
        y += 6.0;
        if r.rows.is_empty() {
            return y;
        }
        let cells: Vec<Arc<Galley>> = r.headers.iter().zip(&widths).map(|(h, w)| wrapped(layout, h, true, INK, w - 2.0 * PAD_X)).collect();
        let h = cells.iter().map(|g| g.size().y).fold(0.0, f32::max) + 2.0 * PAD_Y;
        rect(s, MARGIN, y, table_w, h, "#ececec");
        for (i, g) in cells.iter().enumerate() {
            let x = if r.numeric.contains(&i) { xs[i] + widths[i] - PAD_X - g.size().x } else { xs[i] + PAD_X };
            galley_svg(s, g, pos2(x, y + PAD_Y), INK, &spec(SIZE, true));
        }
        hline(s, MARGIN, y + h, table_w, "#8a8a8a", 0.8);
        y + h
    };

    y = start(&mut s, false);
    if r.rows.is_empty() {
        let g = line(layout, r.empty, 11.0, false, GREY);
        galley_svg(&mut s, &g, pos2(MARGIN, y + 4.0), GREY, &spec(11.0, false));
        pages.push(Page { body: s });
        return pages;
    }
    let bottom = PAGE_H - MARGIN - FOOTER;
    let total = r.total.iter().map(|t| (t, true, false));
    let rows = r.rows.iter().enumerate().map(|(i, row)| (row, false, r.flagged.contains(&i)));
    for (k, (row, is_total, flagged)) in rows.chain(total).enumerate() {
        let color = if flagged { RED } else { INK };
        let cells: Vec<Arc<Galley>> =
            (0..n).map(|i| wrapped(layout, row.get(i).map(String::as_str).unwrap_or(""), is_total, color, widths[i] - 2.0 * PAD_X)).collect();
        let h = cells.iter().map(|g| g.size().y).fold(0.0, f32::max) + 2.0 * PAD_Y;
        if y + h > bottom {
            pages.push(Page { body: std::mem::take(&mut s) });
            y = start(&mut s, true);
        }
        if is_total {
            hline(&mut s, MARGIN, y, table_w, "#1e1e1e", 1.0);
        } else if k % 2 == 1 {
            rect(&mut s, MARGIN, y, table_w, h, "#f6f6f6");
        }
        for (i, g) in cells.iter().enumerate() {
            let x = if r.numeric.contains(&i) { xs[i] + widths[i] - PAD_X - g.size().x } else { xs[i] + PAD_X };
            galley_svg(&mut s, g, pos2(x, y + PAD_Y), color, &spec(SIZE, is_total));
        }
        y += h;
        hline(&mut s, MARGIN, y, table_w, "#d6d6d6", 0.5);
    }
    pages.push(Page { body: s });
    pages
}

/// Pages SVG complètes des tableaux demandés, numérotées à partir de
/// `first` sur `total` pages (le schéma est la page 1).
pub fn report_svgs(reports: &[Report], doc: &str, layout: Layout) -> Vec<String> {
    let bodies: Vec<Page> = reports.iter().flat_map(|r| report_pages(r, layout)).collect();
    let total = bodies.len() + 1;
    bodies
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let mut s = String::new();
            let _ = write!(s, r#"<svg xmlns="http://www.w3.org/2000/svg" width="{PAGE_W}" height="{PAGE_H}" viewBox="0 0 {PAGE_W} {PAGE_H}">"#);
            rect(&mut s, 0.0, 0.0, PAGE_W, PAGE_H, "#ffffff");
            s.push_str(&p.body);
            let y = PAGE_H - MARGIN - 10.0;
            let left = line(layout, doc, 8.0, false, GREY);
            galley_svg(&mut s, &left, pos2(MARGIN, y), GREY, &spec(8.0, false));
            let right = line(layout, &format!("{} / {total}", i + 2), 8.0, false, GREY);
            galley_svg(&mut s, &right, Pos2::new(PAGE_W - MARGIN - right.size().x, y), GREY, &spec(8.0, false));
            s.push_str("</svg>");
            s
        })
        .collect()
}

/// Assemble plusieurs pages SVG en un seul PDF.
pub fn svgs_to_pdf(svgs: &[String]) -> Result<Vec<u8>, String> {
    use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref};
    let opt = usvg::Options { fontdb: Arc::new(crate::fonts::database()), ..Default::default() };
    let mut alloc = Ref::new(1);
    let catalog = alloc.bump();
    let tree_id = alloc.bump();
    let mut pdf = Pdf::new();
    let mut page_ids = Vec::new();
    let mut chunks = Vec::new();
    for svg in svgs {
        let tree = usvg::Tree::from_str(svg, &opt).map_err(|e| format!("Export impossible (SVG) : {e}"))?;
        let size = tree.size();
        let (chunk, xref) = svg2pdf::to_chunk(&tree, svg2pdf::ConversionOptions::default()).map_err(|e| format!("Export impossible (PDF) : {e:?}"))?;
        let mut map = std::collections::HashMap::new();
        let chunk = chunk.renumber(|old| *map.entry(old).or_insert_with(|| alloc.bump()));
        let xref = map[&xref];
        let (page_id, content_id) = (alloc.bump(), alloc.bump());
        let name = Name(b"S1");
        let mut page = pdf.page(page_id);
        page.media_box(Rect::new(0.0, 0.0, size.width(), size.height()));
        page.parent(tree_id);
        page.contents(content_id);
        page.resources().x_objects().pair(name, xref);
        page.finish();
        let mut content = Content::new();
        content.transform([size.width(), 0.0, 0.0, size.height(), 0.0, 0.0]).x_object(name);
        pdf.stream(content_id, &content.finish());
        page_ids.push(page_id);
        chunks.push(chunk);
    }
    pdf.catalog(catalog).pages(tree_id);
    pdf.pages(tree_id).kids(page_ids.iter().copied()).count(page_ids.len() as i32);
    for c in &chunks {
        pdf.extend(c);
    }
    Ok(pdf.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_fit_the_page() {
        assert_eq!(column_widths(&[50.0, 60.0], 500.0), vec![50.0, 60.0]);
        let w = column_widths(&[50.0, 900.0, 600.0], 700.0);
        assert!((w.iter().sum::<f32>() - 700.0).abs() < 0.5, "{w:?}");
        assert_eq!(w[0], 50.0, "les petites colonnes gardent leur largeur");
        assert!((w[1] - w[2]).abs() < 0.5);
    }
}
