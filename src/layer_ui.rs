//! Ordre des calques et opacité, dans la barre au-dessus de la sélection.

use super::*;
use crate::board::{Opacity, Order, Part};

impl SkemzApp {
    /// Blocs visés : la sélection, ou le bloc en cours d'édition.
    pub(super) fn layer_targets(&self) -> Vec<Id> {
        if let Some(e) = self.editing.or(self.cell.map(|c| c.0)) {
            return vec![e];
        }
        self.selection.clone()
    }

    pub(super) fn reorder_selection(&mut self, order: Order) {
        let ids = self.layer_targets();
        if ids.is_empty() {
            return;
        }
        let before = self.board.clone();
        if self.board.reorder(&ids, order) {
            self.history.push(before);
            self.changed();
            self.status = match order {
                Order::Front => "Mis au premier plan",
                Order::Forward => "Avancé d'un plan",
                Order::Backward => "Reculé d'un plan",
                Order::Back => "Mis à l'arrière-plan",
            }
            .into();
        }
    }

    pub(super) fn layer_controls(&mut self, ui: &mut Ui, ids: &[Id]) {
        let nodes: Vec<board::Node> = ids.iter().filter_map(|id| self.board.node(*id).cloned()).collect();
        if nodes.is_empty() {
            return;
        }
        let parts: Vec<Part> = [Part::Fill, Part::Stroke, Part::Text].into_iter().filter(|p| nodes.iter().any(|n| n.parts().contains(p))).collect();
        let faded = nodes.iter().any(|n| !n.opacity.is_opaque());
        let label = if faded { "Opacité •" } else { "Opacité" };
        ui.menu_button(label, |ui| {
            ui.set_min_width(250.0);
            let only_images = nodes.iter().all(|n| n.kind == Kind::Image);
            for p in parts {
                let Some(v0) = nodes.iter().find(|n| n.parts().contains(&p)).map(|n| n.opacity.get(p)) else { continue };
                let name = match p {
                    Part::Fill if only_images => "Image",
                    Part::Fill => "Fond",
                    Part::Stroke => "Contour",
                    Part::Text => "Texte",
                };
                let mut pct = (v0 * 100.0).round();
                ui.horizontal(|ui| {
                    ui.add_sized([60.0, 18.0], egui::Label::new(name));
                    let r = ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).step_by(1.0).fixed_decimals(0).suffix(" %"));
                    // Un glisser = une seule étape d'annulation.
                    if r.drag_started() || (r.changed() && !r.dragged()) {
                        self.checkpoint();
                    }
                    if r.changed() {
                        for id in ids {
                            if let Some(n) = self.board.node_mut(*id)
                                && n.parts().contains(&p)
                            {
                                n.opacity.set(p, pct / 100.0);
                            }
                        }
                        self.changed();
                    }
                });
            }
            ui.separator();
            if ui.add_enabled(faded, egui::Button::new("Tout opaque")).clicked() {
                self.checkpoint();
                for id in ids {
                    if let Some(n) = self.board.node_mut(*id) {
                        n.opacity = Opacity::default();
                    }
                }
                ui.close();
            }
        });
        ui.menu_button("Ordre", |ui| {
            for (order, name, keys) in [
                (Order::Front, "Premier plan", format!("{CMD}+Maj+]")),
                (Order::Forward, "Avancer", format!("{CMD}+]")),
                (Order::Backward, "Reculer", format!("{CMD}+[")),
                (Order::Back, "Arrière-plan", format!("{CMD}+Maj+[")),
            ] {
                if ui.add(egui::Button::new(name).shortcut_text(keys)).clicked() {
                    self.reorder_selection(order);
                    ui.close();
                }
            }
        });
    }
}
