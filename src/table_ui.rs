//! Tableaux dans l'interface : dessin, édition des cases, collage depuis
//! un tableur, ajout de lignes et de colonnes, largeur des colonnes.

use super::*;
use crate::table::{self, MIN_COL, PAD_X, PAD_Y, Table};

/// Hauteur d'une ligne neuve, avant la première mesure.
pub(super) const ROW_H: f32 = 30.0;

fn cell_edit_id(node: Id, r: usize, c: usize) -> egui::Id {
    egui::Id::unique(("case", node, r, c))
}

/// Largeur de colonne qui laisse lire `cells` (estimation, police 14).
fn guess_width(lines: impl Iterator<Item = usize>) -> f32 {
    let chars = lines.max().unwrap_or(0) as f32;
    (chars * 8.2 + 2.0 * PAD_X + 8.0).clamp(64.0, 280.0)
}

impl SkemzApp {
    // ------------------------------------------------------------ Création

    pub(super) fn create_table(&mut self, rect: Rect) -> Id {
        self.stop_editing();
        let before = self.board.clone();
        let col_w = (rect.width() / 3.0).max(80.0);
        let t = Table::new(3, 3, col_w, ROW_H);
        let id = self.board.add_table(rect.min, t, self.color);
        self.selected_edge = None;
        self.tool = Tool::Select;
        // L'historique est alimenté à la fin de l'édition de la première case.
        self.edit_before = Some(before);
        self.cell = Some((id, 0, 0));
        self.focus_cell = true;
        self.selection = vec![id];
        self.table_cursor = Some((id, 0, 0));
        id
    }

    /// Texte collé venant d'un tableur : nouveau tableau au centre de la vue.
    pub(super) fn paste_table(&mut self, text: &str) {
        let grid = table::parse_tsv(text);
        if grid.is_empty() {
            return;
        }
        let n_cols = grid[0].len();
        let mut t = Table::from_grid(grid.clone(), 120.0, ROW_H);
        for c in 0..n_cols {
            t.cols[c] = guess_width(grid.iter().map(|r| r[c].lines().map(|l| l.chars().count()).max().unwrap_or(0)));
        }
        let center = self.cam.to_world(Pos2::ZERO, (self.canvas_size / 2.0).to_pos2());
        let at = center - t.size() / 2.0;
        let id = self.board.add_table(at, t, self.color);
        self.selection = vec![id];
        self.table_cursor = Some((id, 0, 0));
        self.status = format!("Tableau collé : {} ligne(s), {} colonne(s)", grid.len(), n_cols);
    }

    pub(super) fn start_cell_edit(&mut self, id: Id, r: usize, c: usize) {
        self.stop_editing();
        self.edit_before = Some(self.board.clone());
        self.cell = Some((id, r, c));
        self.focus_cell = true;
        self.selection = vec![id];
        self.selected_edge = None;
        self.table_cursor = Some((id, r, c));
    }

    fn move_cell(&mut self, id: Id, r: usize, c: usize) {
        self.cell = Some((id, r, c));
        self.focus_cell = true;
        self.table_cursor = Some((id, r, c));
    }

    /// Case sous le point `w` du tableau `id`.
    pub(super) fn cell_at(&self, id: Id, w: Pos2) -> Option<(usize, usize)> {
        let n = self.board.node(id)?;
        n.table.as_ref()?.cell_at(n.rect.min, w)
    }

    /// Bord de colonne du tableau sélectionné sous le pointeur.
    pub(super) fn col_border_hit(&self, w: Pos2) -> Option<(Id, usize)> {
        if self.selection.len() != 1 || self.cell.is_some() {
            return None;
        }
        let id = self.selection[0];
        let n = self.board.node(id)?;
        let c = n.table.as_ref()?.col_border_at(n.rect.min, w, 4.0 / self.cam.zoom)?;
        Some((id, c))
    }

    // ------------------------------------------------------------ Dessin

    pub(super) fn draw_table(&self, painter: &egui::Painter, n: &board::Node, sr: Rect) {
        let Some(t) = &n.table else { return };
        let z = self.cam.zoom;
        let o = sr.min;
        let to_screen = |r: Rect| Rect::from_min_size(o + (r.min - n.rect.min) * z, r.size() * z);
        let (fa, sa) = (n.opacity.fill, n.opacity.stroke);
        painter.rect_filled(sr, CornerRadius::same(3), fade(Color32::WHITE, fa));
        if t.header {
            let mut fill = n.color;
            fill[3] = 150;
            let hr = to_screen(t.cell_rect(n.rect.min, 0, 0).union(t.cell_rect(n.rect.min, 0, t.n_cols() - 1)));
            painter.rect_filled(hr, CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, fade(c32(fill), fa));
        }
        // Grille.
        let grid = Stroke::new(1.0, fade(Color32::from_gray(200), sa));
        let mut x = o.x;
        for w in &t.cols[..t.n_cols() - 1] {
            x += w * z;
            painter.line_segment([pos2(x, sr.min.y), pos2(x, sr.max.y)], grid);
        }
        let mut y = o.y;
        for h in &t.rows[..t.n_rows() - 1] {
            y += h * z;
            painter.line_segment([pos2(sr.min.x, y), pos2(sr.max.x, y)], grid);
        }
        painter.rect_stroke(sr, CornerRadius::same(3), Stroke::new((1.5 * z).max(1.0), fade(darker(n.color), sa)), StrokeKind::Inside);

        // Texte des cases.
        let shown = t.evaluate();
        let size = text::screen_size(n, z);
        if size < 3.0 {
            return;
        }
        let visible = painter.clip_rect();
        for (r, row) in shown.iter().enumerate() {
            for (c, s) in row.iter().enumerate() {
                if self.cell == Some((n.id, r, c)) {
                    continue;
                }
                if s.text.is_empty() {
                    continue;
                }
                let cr = to_screen(t.cell_rect(n.rect.min, r, c));
                if !cr.intersects(visible) {
                    continue;
                }
                let inner = cr.shrink2(vec2(PAD_X, PAD_Y) * z);
                let g = painter.layout_job(text::cell_job(n, &s.text, s.numeric, s.error, r == 0 && t.header, size, inner.width()));
                let pos = text::cell_pos(n, s.numeric, inner);
                painter.with_clip_rect(cr.intersect(visible)).galley(pos, g, TEXT_DARK);
            }
        }
        // Case active d'un tableau sélectionné.
        if let Some((id, r, c)) = self.table_cursor
            && id == n.id
            && self.selection.contains(&id)
            && self.cell.is_none()
            && r < t.n_rows()
            && c < t.n_cols()
        {
            let cr = to_screen(t.cell_rect(n.rect.min, r, c));
            painter.rect_stroke(cr, CornerRadius::ZERO, Stroke::new(1.5, ACCENT.gamma_multiply(0.6)), StrokeKind::Inside);
        }
    }

    /// Hauteurs de lignes d'après le contenu ; renvoie les tableaux dont la
    /// géométrie change.
    pub(super) fn measure_tables(&self, painter: &egui::Painter) -> Vec<(Id, Vec<f32>)> {
        let mut out = Vec::new();
        for n in &self.board.nodes {
            let Some(t) = &n.table else { continue };
            let shown = t.evaluate();
            let size = n.font_size();
            let rows: Vec<f32> = (0..t.n_rows())
                .map(|r| {
                    (0..t.n_cols())
                        .map(|c| {
                            // La case en cours d'édition : son texte tapé.
                            let (txt, num, err) = if self.cell == Some((n.id, r, c)) {
                                (t.cells[r][c].as_str(), false, false)
                            } else {
                                (shown[r][c].text.as_str(), shown[r][c].numeric, shown[r][c].error)
                            };
                            let job = text::cell_job(n, txt, num, err, r == 0 && t.header, size, t.cols[c] - 2.0 * PAD_X);
                            painter.layout_job(job).size().y + 2.0 * PAD_Y
                        })
                        .fold(0.0, f32::max)
                        .ceil()
                })
                .collect();
            let same_rows = rows.len() == t.rows.len() && rows.iter().zip(&t.rows).all(|(a, b)| (a - b).abs() < 0.5);
            let size_ok = (n.rect.size() - t.size()).length() < 0.5;
            if !same_rows || !size_ok {
                out.push((n.id, rows));
            }
        }
        out
    }

    pub(super) fn apply_table_rows(&mut self, rows: Vec<(Id, Vec<f32>)>) {
        for (id, h) in rows {
            if let Some(n) = self.board.node_mut(id)
                && let Some(t) = &mut n.table
            {
                if h.len() == t.rows.len() {
                    t.rows = h;
                }
                n.rect = Rect::from_min_size(n.rect.min, t.size());
            }
        }
    }

    // ------------------------------------------------------------ Édition

    pub(super) fn cell_editor(&mut self, ui: &mut Ui, origin: Pos2) {
        let Some((id, r, c)) = self.cell else { return };
        let Some((rect, n_rows, n_cols)) = self.board.node(id).and_then(|n| n.table.as_ref().map(|t| (n.rect, t.n_rows(), t.n_cols()))) else {
            self.cell = None;
            return;
        };
        if r >= n_rows || c >= n_cols {
            self.move_cell(id, r.min(n_rows - 1), c.min(n_cols - 1));
            return;
        }
        let eid = cell_edit_id(id, r, c);
        let has_focus = ui.memory(|m| m.has_focus(eid));
        if has_focus && !self.focus_cell {
            if self.cell_keys(ui.ctx(), id, r, c) {
                return;
            }
            // Cases copiées dans un tableur : collées à partir d'ici.
            let pasted = ui.ctx().input_mut(|i| {
                let k = i.events.iter().position(|e| matches!(e, Event::Paste(t) if t.contains('\t') || t.trim_end().contains('\n')))?;
                match i.events.remove(k) {
                    Event::Paste(t) => Some(t),
                    _ => None,
                }
            });
            if let Some(text) = pasted {
                let grid = table::parse_tsv(&text);
                if let Some(t) = self.board.node_mut(id).and_then(|n| n.table.as_mut()) {
                    let w = t.cols.iter().sum::<f32>() / t.n_cols() as f32;
                    t.paste_at(r, c, &grid, w, ROW_H);
                }
                self.changed();
                self.status = format!("{} ligne(s) collée(s)", grid.len());
            }
        }
        let z = self.cam.zoom;
        let Some(n) = self.board.node(id).cloned() else { return };
        let Some(t) = n.table.as_ref() else { return };
        let cr = self.cam.rect_to_screen(origin, t.cell_rect(rect.min, r, c));
        let header = r == 0 && t.header;
        ui.painter().rect_filled(cr, CornerRadius::ZERO, Color32::WHITE);
        ui.painter().rect_stroke(cr, CornerRadius::ZERO, Stroke::new(2.0, ACCENT), StrokeKind::Outside);
        let inner = cr.shrink2(vec2(PAD_X, PAD_Y) * z);
        let size = text::screen_size(&n, z);
        let style_node = n.clone();
        let mut layouter = move |ui: &Ui, buf: &dyn egui::TextBuffer, wrap: f32| -> Arc<egui::Galley> {
            // Formule ou texte : toujours à gauche pendant la saisie.
            let mut sn = style_node.clone();
            sn.style.align = Some(TextAlign::Left);
            ui.fonts_mut(|f| f.layout_job(text::cell_job(&sn, buf.as_str(), false, false, header, size, wrap)))
        };
        let Some(cell) = self.board.node_mut(id).and_then(|n| n.table.as_mut()).map(|t| &mut t.cells[r][c]) else { return };
        let out = ui
            .scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                TextEdit::multiline(cell)
                    .id(eid)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .background_color(Color32::TRANSPARENT)
                    .layouter(&mut layouter)
                    .desired_width(inner.width())
                    .desired_rows(1)
                    .lock_focus(true)
                    .show(ui)
            })
            .inner;
        let resp = &out.response;
        if self.focus_cell {
            resp.request_focus();
            let len = self.board.node(id).and_then(|n| n.table.as_ref()).map(|t| t.cells[r][c].chars().count()).unwrap_or(0);
            set_cursor(ui.ctx(), eid, len, len);
            self.focus_cell = false;
        } else if resp.lost_focus() {
            let escape = ui.input(|i| i.key_pressed(Key::Escape));
            if !escape && ui.ctx().is_pointer_over_egui() {
                resp.request_focus();
            } else {
                self.stop_editing();
                return;
            }
        }
        if resp.changed() {
            self.changed();
        }
    }

    /// Tab, Maj+Tab et Entrée passent d'une case à l'autre.
    fn cell_keys(&mut self, ctx: &egui::Context, id: Id, r: usize, c: usize) -> bool {
        let (tab, back, enter) = ctx.input_mut(|i| {
            (i.consume_key(Modifiers::NONE, Key::Tab), i.consume_key(Modifiers::SHIFT, Key::Tab), i.consume_key(Modifiers::NONE, Key::Enter))
        });
        if !(tab || back || enter) {
            return false;
        }
        let Some((n_rows, n_cols)) = self.board.node(id).and_then(|n| n.table.as_ref()).map(|t| (t.n_rows(), t.n_cols())) else { return false };
        if tab {
            if c + 1 < n_cols {
                self.move_cell(id, r, c + 1);
            } else {
                // Tab dans la dernière case : nouvelle ligne, comme dans un traitement de texte.
                if r + 1 == n_rows {
                    if let Some(t) = self.board.node_mut(id).and_then(|n| n.table.as_mut()) {
                        t.insert_row(n_rows, ROW_H);
                    }
                    self.changed();
                }
                self.move_cell(id, r + 1, 0);
            }
        } else if back {
            if c > 0 {
                self.move_cell(id, r, c - 1);
            } else if r > 0 {
                self.move_cell(id, r - 1, n_cols - 1);
            }
        } else if r + 1 < n_rows {
            self.move_cell(id, r + 1, c);
        } else {
            self.stop_editing();
        }
        true
    }

    // ------------------------------------------------------------ Barre

    /// Ligne et colonne de référence pour les boutons de la barre.
    fn table_anchor(&self, id: Id) -> Option<(usize, usize)> {
        let (tid, r, c) = self.cell.or(self.table_cursor)?;
        (tid == id).then_some((r, c))
    }

    pub(super) fn table_controls(&mut self, ui: &mut Ui, id: Id) {
        let Some(t) = self.board.node(id).and_then(|n| n.table.clone()) else { return };
        let anchor = self.table_anchor(id);
        let (r, c) = anchor.unwrap_or((t.n_rows() - 1, t.n_cols() - 1));
        let where_ = if anchor.is_some() { "de la case active" } else { "du tableau" };
        enum Op {
            AddRow,
            AddCol,
            DelRow,
            DelCol,
            Header,
        }
        let mut op = None;
        if ui.button("+ Ligne").on_hover_text(format!("Ajouter une ligne sous celle {where_}")).clicked() {
            op = Some(Op::AddRow);
        }
        if ui.button("+ Colonne").on_hover_text(format!("Ajouter une colonne à droite de celle {where_}")).clicked() {
            op = Some(Op::AddCol);
        }
        if ui.add_enabled(t.n_rows() > 1, egui::Button::new("− Ligne")).on_hover_text(format!("Supprimer la ligne {} ({where_})", r + 1)).clicked() {
            op = Some(Op::DelRow);
        }
        if ui.add_enabled(t.n_cols() > 1, egui::Button::new("− Colonne")).on_hover_text(format!("Supprimer la colonne {} ({where_})", table::col_name(c))).clicked() {
            op = Some(Op::DelCol);
        }
        if ui.selectable_label(t.header, "En-tête").on_hover_text("Première ligne en titres de colonnes").clicked() {
            op = Some(Op::Header);
        }
        let Some(op) = op else { return };
        if self.cell.is_some() {
            self.changed();
        } else {
            self.checkpoint();
        }
        let avg = t.cols.iter().sum::<f32>() / t.n_cols() as f32;
        let mut cursor = (r, c);
        if let Some(t) = self.board.node_mut(id).and_then(|n| n.table.as_mut()) {
            match op {
                Op::AddRow => {
                    t.insert_row(r + 1, ROW_H);
                    cursor = (r + 1, c);
                }
                Op::AddCol => {
                    t.insert_col(c + 1, avg);
                    cursor = (r, c + 1);
                }
                Op::DelRow => {
                    t.delete_row(r);
                    cursor = (r.min(t.n_rows() - 1), c);
                }
                Op::DelCol => {
                    t.delete_col(c);
                    cursor = (r, c.min(t.n_cols() - 1));
                }
                Op::Header => t.header = !t.header,
            }
        }
        if let Some(n) = self.board.node_mut(id)
            && let Some(t) = &n.table
        {
            n.rect = Rect::from_min_size(n.rect.min, t.size());
        }
        self.table_cursor = Some((id, cursor.0, cursor.1));
        if self.cell.is_some() {
            self.move_cell(id, cursor.0, cursor.1);
        }
    }

    // ------------------------------------------------------------ Largeurs

    /// Redimensionnement du tableau entier : les colonnes suivent.
    pub(super) fn resize_table(&mut self, id: Id, orig_cols: &[f32], orig: Rect, new_w: f32) {
        let k = new_w / orig.width().max(1.0);
        if let Some(n) = self.board.node_mut(id)
            && let Some(t) = &mut n.table
            && t.cols.len() == orig_cols.len()
        {
            for (w, o) in t.cols.iter_mut().zip(orig_cols) {
                *w = (o * k).max(MIN_COL);
            }
            n.rect = Rect::from_min_size(orig.min, t.size());
        }
    }

    pub(super) fn set_col_width(&mut self, id: Id, col: usize, w: f32) {
        if let Some(n) = self.board.node_mut(id)
            && let Some(t) = &mut n.table
            && col < t.cols.len()
        {
            t.cols[col] = w.max(MIN_COL);
            n.rect = Rect::from_min_size(n.rect.min, t.size());
        }
    }
}
