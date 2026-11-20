//! Schéma modifié sur le disque par un autre programme (un agent via le
//! serveur MCP, un collègue sur un dossier partagé) : SKEMZ le recharge.
//! Sans modification en cours, c'est immédiat et Cmd+Z revient en arrière ;
//! sinon on demande.

use super::*;
use std::time::{Duration, SystemTime};

/// Empreinte d'un fichier : date de modification + taille (certains disques
/// ne datent qu'à la seconde près).
pub(super) type Stamp = Option<(SystemTime, u64)>;

pub(super) fn stamp(p: &std::path::Path) -> Stamp {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

impl SkemzApp {
    /// À appeler après avoir lu ou écrit le fichier courant.
    pub(super) fn remember_disk(&mut self) {
        self.disk_stamp = self.path.as_deref().and_then(stamp);
    }

    pub(super) fn watch_disk(&mut self, ctx: &egui::Context) {
        let Some(p) = self.path.clone() else { return };
        ctx.request_repaint_after(Duration::from_secs(1));
        if self.now - self.last_disk_check < 1.0 || self.reload_prompt {
            return;
        }
        self.last_disk_check = self.now;
        let now = stamp(&p);
        if now.is_none() || now == self.disk_stamp {
            return;
        }
        // Pas en pleine saisie ni en plein glisser : on réessaiera.
        if self.is_editing() || !matches!(self.drag, Drag::None) || self.pending.is_some() {
            return;
        }
        self.disk_stamp = now;
        if self.dirty {
            self.reload_prompt = true;
        } else {
            self.reload_from_disk();
        }
    }

    fn reload_from_disk(&mut self) {
        let Some(p) = self.path.clone() else { return };
        match files::load(&p) {
            Ok(b) => {
                if !self.board.same_content(&b) {
                    self.history.push(std::mem::replace(&mut self.board, b));
                }
                self.clean_selection();
                self.table_cursor = None;
                self.dirty = false;
                self.session_dirty = true;
                self.remember_disk();
                self.status = format!("« {} » modifié par un autre programme : rechargé ({CMD}+Z pour revenir)", file_label(&p));
            }
            Err(e) => self.status = format!("Rechargement impossible : {e}"),
        }
    }

    pub(super) fn reload_dialog(&mut self, ctx: &egui::Context) {
        if !self.reload_prompt {
            return;
        }
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("recharger")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading("Fichier modifié ailleurs");
            ui.label(format!(
                "« {} » vient d'être modifié par un autre programme (un agent, un collègue…), alors que tu as des modifications non enregistrées.",
                self.file_name()
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Recharger").on_hover_text(format!("Prendre la version du disque ; {CMD}+Z rend la tienne")).clicked() {
                    choice = Some(true);
                }
                if ui.button("Garder ma version").on_hover_text("Le prochain enregistrement remplacera la version du disque").clicked()
                    || ui.input(|i| i.key_pressed(Key::Escape))
                {
                    choice = Some(false);
                }
            });
        });
        match choice {
            Some(true) => {
                self.reload_prompt = false;
                self.reload_from_disk();
            }
            Some(false) => {
                self.reload_prompt = false;
                self.status = "Version du disque ignorée : ta version sera enregistrée par-dessus".into();
            }
            None => {}
        }
    }
}
