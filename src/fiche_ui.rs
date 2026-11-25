//! Fenêtre « Fiche » d'un objet ou d'une flèche, et lignes de fiche
//! dessinées sous les objets.

use super::*;
use crate::fiche::{self, EDGE_FIELDS, Fiche, NODE_FIELDS, Sort};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FicheTarget {
    Node(Id),
    Edge(Id),
}

pub(crate) struct FicheEdit {
    target: FicheTarget,
    draft: Fiche,
    /// Étiquette d'une flèche (son texte habituel).
    label: String,
    focus: bool,
}

const WARN: Color32 = Color32::from_rgb(176, 96, 0);

impl SkemzApp {
    pub(super) fn open_fiche(&mut self, target: FicheTarget) {
        self.stop_editing();
        let (draft, label) = match target {
            FicheTarget::Node(id) => {
                let Some(n) = self.board.node(id) else { return };
                self.selection = vec![id];
                self.selected_edge = None;
                (n.fiche.clone().unwrap_or_default(), String::new())
            }
            FicheTarget::Edge(id) => {
                let Some(e) = self.board.edge(id) else { return };
                self.selection.clear();
                self.selected_edge = Some(id);
                (e.fiche.clone().unwrap_or_default(), e.label.clone())
            }
        };
        self.fiche_edit = Some(FicheEdit { target, draft, label, focus: true });
    }

    /// Bloc qui peut avoir une fiche (pas les textes ni les tableaux).
    pub(super) fn fiche_capable(&self, id: Id) -> bool {
        self.board.node(id).is_some_and(|n| matches!(n.kind, Kind::Image | Kind::Rect | Kind::Ellipse | Kind::Sticky))
    }

    /// Nom proposé quand le champ Nom est vide (numéro compris).
    fn default_name(&self, id: Id, f: &Fiche, original: Option<&Fiche>) -> String {
        let mut g = f.clone();
        g.set("nom", "");
        let same_base = original.is_some_and(|o| o.numero > 0 && o.base().to_lowercase() == g.base().to_lowercase());
        g.numero = if same_base { original.map_or(0, |o| o.numero) } else { fiche::next_number(&self.board, &g.base(), Some(id)) };
        g.name()
    }

    pub(super) fn fiche_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut ed) = self.fiche_edit.take() else { return };
        // Objet disparu (annulation, rechargement) : on ferme.
        let exists = match ed.target {
            FicheTarget::Node(id) => self.board.node(id).is_some(),
            FicheTarget::Edge(id) => self.board.edge(id).is_some(),
        };
        if !exists {
            return;
        }
        let (title, defs, original) = match ed.target {
            FicheTarget::Node(id) => {
                let n = self.board.node(id).expect("vérifié");
                (String::new(), NODE_FIELDS, n.fiche.clone())
            }
            FicheTarget::Edge(id) => {
                let e = self.board.edge(id).expect("vérifié");
                let end = |end: &board::End| end.node_id().and_then(|i| self.board.node(i)).map(fiche::node_name).unwrap_or_else(|| "—".into());
                (format!("Flèche — {} → {}", end(&e.from), end(&e.to)), EDGE_FIELDS, e.fiche.clone())
            }
        };
        let default_name = match ed.target {
            FicheTarget::Node(id) => self.default_name(id, &ed.draft, original.as_ref()),
            FicheTarget::Edge(_) => String::new(),
        };
        let title = match ed.target {
            FicheTarget::Node(_) => {
                let n = ed.draft.get("nom");
                format!("Fiche — {}", if n.is_empty() { default_name.as_str() } else { n })
            }
            FicheTarget::Edge(_) => title,
        };
        let errors: Vec<Option<&'static str>> = defs.iter().map(|d| fiche::check(d.sort, ed.draft.get(d.key))).collect();
        let has_errors = errors.iter().any(Option::is_some);
        let remarks = match ed.target {
            FicheTarget::Node(id) => fiche::remarks_for(&self.board, id, &ed.draft),
            FicheTarget::Edge(_) => Vec::new(),
        };

        let mut save = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("fiche")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.heading(title);
            ui.add_space(6.0);
            let field_w = 290.0;
            egui::Grid::new("fiche-champs").num_columns(3).spacing([10.0, 5.0]).show(ui, |ui| {
                ui.label("");
                ui.label("");
                ui.label(egui::RichText::new("Sur le schéma").small().weak());
                ui.end_row();
                if matches!(ed.target, FicheTarget::Edge(_)) {
                    ui.label("Étiquette");
                    let r = ui.add_sized([field_w, 22.0], TextEdit::singleline(&mut ed.label).hint_text("ex. SDI, HDMI, Dante"));
                    if ed.focus {
                        r.request_focus();
                        ed.focus = false;
                    }
                    ui.add_enabled(false, egui::Checkbox::new(&mut true, "")).on_disabled_hover_text("L'étiquette est toujours affichée sur la flèche");
                    ui.end_row();
                }
                for (i, d) in defs.iter().enumerate() {
                    ui.label(d.label);
                    let mut v = ed.draft.champs.get(d.key).cloned().unwrap_or_default();
                    let hint = if d.key == "nom" { default_name.as_str() } else { d.hint };
                    let r = if d.sort == Sort::Notes {
                        ui.add_sized([field_w, 48.0], TextEdit::multiline(&mut v).hint_text(hint))
                    } else {
                        ui.add_sized([field_w, 22.0], TextEdit::singleline(&mut v).hint_text(hint))
                    };
                    if ed.focus && i == 0 {
                        r.request_focus();
                        ed.focus = false;
                    }
                    if r.changed() {
                        // On garde la saisie telle quelle (espaces compris) pendant la frappe.
                        if v.is_empty() {
                            ed.draft.champs.remove(d.key);
                        } else {
                            ed.draft.champs.insert(d.key.to_string(), v);
                        }
                    }
                    let mut shown = ed.draft.shows(d.key);
                    if ui.checkbox(&mut shown, "").on_hover_text("Afficher ce champ sur le schéma et dans le PDF").changed() {
                        ed.draft.show(d.key, shown);
                    }
                    ui.end_row();
                    if let Some(err) = errors[i] {
                        ui.label("");
                        ui.label(egui::RichText::new(err).small().color(text::ERROR_RED));
                        ui.end_row();
                    }
                }
            });
            for r in &remarks {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(format!("⚠ {r}")).color(WARN));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let ok = ui.add_enabled(!has_errors, egui::Button::new("Enregistrer")).on_hover_text(format!("{CMD}+Entrée"));
                if ok.clicked() {
                    save = true;
                }
                if ui.button("Annuler").clicked() {
                    cancel = true;
                }
                if has_errors {
                    ui.label(egui::RichText::new("Corriger les champs en rouge").small().color(text::ERROR_RED));
                }
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                cancel = true;
            }
            if !has_errors && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter)) {
                save = true;
            }
        });
        if save {
            self.apply_fiche(ed);
        } else if !cancel {
            self.fiche_edit = Some(ed);
        }
    }

    fn apply_fiche(&mut self, ed: FicheEdit) {
        let mut f = ed.draft;
        // Espaces autour des valeurs retirés à l'enregistrement.
        let champs: Vec<(String, String)> = f.champs.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (k, v) in champs {
            f.set(&k, &v);
        }
        let before = self.board.clone();
        match ed.target {
            FicheTarget::Node(id) => {
                let original = self.board.node(id).and_then(|n| n.fiche.clone());
                let same_base = original.as_ref().is_some_and(|o| o.numero > 0 && o.base().to_lowercase() == f.base().to_lowercase());
                f.numero = if same_base { original.map_or(0, |o| o.numero) } else { fiche::next_number(&self.board, &f.base(), Some(id)) };
                let empty = f.champs.is_empty() && f.afficher.is_empty();
                let keep = !empty || self.board.node(id).is_some_and(|n| n.kind == Kind::Image);
                if let Some(n) = self.board.node_mut(id) {
                    n.fiche = keep.then_some(f);
                }
            }
            FicheTarget::Edge(id) => {
                if let Some(e) = self.board.edge_mut(id) {
                    e.label = ed.label.trim().to_string();
                    e.fiche = (f != Fiche::default()).then_some(f);
                }
            }
        }
        if !before.same_content(&self.board) {
            self.history.push(before);
            self.changed();
            self.status = "Fiche enregistrée".into();
        }
    }

    /// Lignes de fiche sous un objet (nom, IP…), à l'écran.
    pub(super) fn draw_fiche_lines(&self, painter: &egui::Painter, origin: Pos2, n: &board::Node) {
        if n.fiche.is_none() {
            return;
        }
        let z = self.cam.zoom;
        let measure = |line: &str, bold: bool| painter.layout_job(text::fiche_job(line, bold, text::FICHE_SIZE, Color32::BLACK)).size();
        let color = text::fade(text::FICHE_COLOR, if n.parts().contains(&board::Part::Text) { n.opacity.text } else { 1.0 });
        for (line, bold, r) in text::fiche_placed(n, &measure) {
            let at = self.cam.to_screen(origin, r.min);
            let g = painter.layout_job(text::fiche_job(&line, bold, text::FICHE_SIZE * z, color));
            // Centré sur l'objet à toutes les échelles.
            let x = self.cam.to_screen(origin, n.rect.center()).x - g.size().x / 2.0;
            painter.galley(pos2(x, at.y), g, color);
        }
    }
}
