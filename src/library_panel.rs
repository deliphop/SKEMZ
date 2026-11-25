//! Panneau « Bibliothèque » : vignettes des images du dossier bibliothèque,
//! à glisser sur le schéma (ou à cliquer pour les poser au centre).

use super::*;
use crate::library::{self, Item};
use std::time::SystemTime;

/// Taille des vignettes, en points.
const THUMB: f32 = 92.0;
/// Plus grand côté d'un élément de bibliothèque posé sur le schéma.
const LIB_MAX: f32 = 240.0;
/// Délai entre deux vérifications du dossier (changements faits ailleurs).
const RESCAN_SECS: f64 = 2.0;

/// Élément tiré depuis la bibliothèque (charge utile du glisser-déposer).
#[derive(Clone)]
pub(super) struct LibDrag(pub PathBuf);

pub(super) enum LibDialog {
    Rename(Item, String),
    Delete(Item),
}

pub(super) struct LibraryState {
    pub open: bool,
    app_dir: PathBuf,
    pub dir: PathBuf,
    items: Vec<Item>,
    stamp: u64,
    last_check: f64,
    /// Délai entre deux relectures du dossier : 2 s en local, plus long si la
    /// lecture est lente (disque réseau), pour ne jamais figer l'interface.
    interval: f64,
    search: String,
    /// Le champ de recherche a le clavier : les raccourcis du schéma se taisent.
    pub typing: bool,
    thumbs: HashMap<PathBuf, (Option<SystemTime>, egui::TextureHandle)>,
    broken: HashSet<PathBuf>,
    pub dialog: Option<LibDialog>,
}

impl LibraryState {
    pub fn new() -> Self {
        let app_dir = files::app_dir();
        let dir = library::current_dir(&app_dir);
        // Symboles de départ, une seule fois, et seulement dans le dossier par
        // défaut : jamais dans un dossier partagé choisi par l'utilisateur.
        if !library::is_custom(&app_dir) {
            let _ = library::seed(&app_dir, &dir);
        }
        let mut s = LibraryState {
            open: false,
            app_dir,
            dir,
            items: Vec::new(),
            stamp: 0,
            last_check: f64::NEG_INFINITY,
            interval: RESCAN_SECS,
            search: String::new(),
            typing: false,
            thumbs: HashMap::new(),
            broken: HashSet::new(),
            dialog: None,
        };
        s.rescan();
        s
    }

    fn rescan(&mut self) {
        self.items = library::scan(&self.dir);
        self.stamp = library::fingerprint(&self.dir);
    }

    fn matches(&self, it: &Item) -> bool {
        let q = self.search.trim().to_lowercase();
        q.is_empty() || it.name.to_lowercase().contains(&q) || it.category.to_lowercase().contains(&q)
    }
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

impl SkemzApp {
    /// Vérifie de temps en temps si le dossier a changé (Finder, collègue…).
    fn library_poll(&mut self) {
        if self.now - self.lib.last_check < self.lib.interval {
            return;
        }
        self.lib.last_check = self.now;
        let t0 = std::time::Instant::now();
        let changed = library::fingerprint(&self.lib.dir) != self.lib.stamp;
        // Lecture qui coûte plus de 1 % du temps : on espace (jusqu'à 30 s).
        self.lib.interval = (t0.elapsed().as_secs_f64() * 100.0).clamp(RESCAN_SECS, 30.0);
        if changed {
            self.lib.rescan();
        }
    }

    fn library_thumb(&mut self, ctx: &egui::Context, it: &Item) -> Option<egui::TextureHandle> {
        let m = mtime(&it.path);
        if let Some((t, tex)) = self.lib.thumbs.get(&it.path)
            && *t == m
        {
            return Some(tex.clone());
        }
        if self.lib.broken.contains(&it.path) {
            return None;
        }
        let px = (THUMB * ctx.pixels_per_point() * 1.5) as u32;
        let svg = it.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
        let img = std::fs::read(&it.path).map_err(|e| e.to_string()).and_then(|b| images::rasterize_bytes(&b, svg, px));
        match img {
            Ok(img) => {
                let tex = ctx.load_texture(format!("biblio-{}", it.path.display()), img, egui::TextureOptions::LINEAR);
                self.lib.thumbs.insert(it.path.clone(), (m, tex.clone()));
                Some(tex)
            }
            Err(_) => {
                self.lib.broken.insert(it.path.clone());
                None
            }
        }
    }

    /// Pose un élément de la bibliothèque sur le schéma (`at` : point du tableau).
    pub(super) fn insert_library_item(&mut self, path: &Path, at: Option<Pos2>) {
        let at = at.unwrap_or_else(|| self.cam.to_world(Pos2::ZERO, (self.canvas_size / 2.0).to_pos2()));
        let before = self.board.next_id;
        self.import_images_sized(vec![path.to_path_buf()], at, LIB_MAX);
        // L'objet posé reçoit sa fiche : modèle = nom du symbole, « Modèle N » affiché.
        let name = self.lib.items.iter().find(|it| it.path == path).map(|it| it.name.clone());
        let name = name.or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_default();
        let added: Vec<Id> = self.selection.iter().copied().filter(|id| *id >= before).collect();
        for id in added {
            let f = crate::fiche::for_library_object(&self.board, &name);
            if let Some(n) = self.board.node_mut(id) {
                n.fiche = Some(f);
            }
        }
        self.status = format!("« {name} » ajouté au schéma (double-clic : sa fiche)");
    }

    /// Glisser-déposer depuis le panneau vers le canevas.
    pub(super) fn handle_library_drop(&mut self, resp: &egui::Response, origin: Pos2, painter: &egui::Painter) {
        if resp.dnd_hover_payload::<LibDrag>().is_some() {
            let area = resp.rect.shrink(6.0);
            painter.rect_stroke(area, CornerRadius::same(10), Stroke::new(2.0, ACCENT.gamma_multiply(0.7)), StrokeKind::Inside);
        }
        if let Some(p) = resp.dnd_release_payload::<LibDrag>() {
            let at = resp.ctx.pointer_interact_pos().map(|s| self.cam.to_world(origin, s));
            self.insert_library_item(&p.0.clone(), at);
        }
    }

    /// Ajoute à la bibliothèque l'image sélectionnée sur le schéma.
    fn add_selected_image_to_library(&mut self) {
        let Some(node) = self.selection.first().and_then(|id| self.board.node(*id)).filter(|n| n.kind == Kind::Image) else {
            return;
        };
        let Some(asset) = node.image.as_ref().and_then(|k| self.board.assets.get(k)).cloned() else { return };
        let result = images::asset_bytes(&asset).and_then(|b| library::add_bytes(&self.lib.dir, "", "Image du schéma", &asset.mime, &b));
        self.status = match result {
            Ok(p) => {
                self.lib.rescan();
                // Nom générique : proposer tout de suite de le renommer.
                if let Some(it) = self.lib.items.iter().find(|it| it.path == p).cloned() {
                    self.lib.dialog = Some(LibDialog::Rename(it.clone(), it.name.clone()));
                }
                format!("Ajoutée à la bibliothèque : {}", file_label(&p))
            }
            Err(e) => e,
        };
    }

    fn add_files_to_library(&mut self) {
        if self.dialogs_missing() {
            return;
        }
        let picked = files::pick_images();
        if picked.is_empty() {
            return;
        }
        self.status = match library::add_files(&self.lib.dir, "", &picked) {
            Ok(v) => format!("{} image(s) ajoutée(s) à la bibliothèque", v.len()),
            Err(e) => e,
        };
        self.lib.rescan();
    }

    fn choose_library_folder(&mut self) {
        if self.dialogs_missing() {
            return;
        }
        if let Some(dir) = files::pick_folder(Some(&self.lib.dir)) {
            self.set_library_dir(Some(dir));
        }
    }

    fn set_library_dir(&mut self, dir: Option<PathBuf>) {
        if let Err(e) = library::set_dir(&self.lib.app_dir, dir) {
            self.status = format!("Réglage impossible à enregistrer : {e}");
            return;
        }
        self.lib.dir = library::current_dir(&self.lib.app_dir);
        if !library::is_custom(&self.lib.app_dir) {
            let _ = library::seed(&self.lib.app_dir, &self.lib.dir);
        }
        self.lib.thumbs.clear();
        self.lib.broken.clear();
        self.lib.rescan();
        self.status = format!("Bibliothèque : {}", self.lib.dir.display());
    }

    /// Contenu du panneau latéral.
    pub(super) fn library_panel(&mut self, ui: &mut Ui) {
        self.library_poll();
        // Sans cela, egui ne redessine pas au repos et un fichier ajouté
        // depuis le Finder (ou par un collègue) n'apparaîtrait qu'au prochain geste.
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(self.lib.interval));
        let ctx = ui.ctx().clone();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.heading("Bibliothèque");
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if ui.button("×").on_hover_text(format!("Fermer ({CMD}+L)")).clicked() {
                    self.lib.open = false;
                }
                ui.menu_button("Options", |ui| self.library_menu(ui));
            });
        });
        let r = ui.add(egui::TextEdit::singleline(&mut self.lib.search).hint_text("Rechercher…").desired_width(f32::INFINITY));
        self.lib.typing = r.has_focus();
        ui.add_space(4.0);

        let items: Vec<Item> = self.lib.items.iter().filter(|it| self.lib.matches(it)).cloned().collect();
        if self.lib.items.is_empty() {
            ui.add_space(12.0);
            ui.weak("La bibliothèque est vide.");
            if ui.button("Ajouter des images…").clicked() {
                self.add_files_to_library();
            }
            if ui.button("Remettre les symboles de départ").clicked() {
                self.restore_starter();
            }
        } else if items.is_empty() {
            ui.weak("Aucun résultat.");
        }

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let mut category: Option<&str> = None;
            let mut start = 0;
            // Groupes par catégorie, dans l'ordre déjà trié par `scan`.
            for i in 0..=items.len() {
                let cat = items.get(i).map(|it| it.category.as_str());
                if i == items.len() || cat != category {
                    if let Some(c) = category {
                        let title = if c.is_empty() { "Sans catégorie" } else { c };
                        let group = &items[start..i];
                        egui::CollapsingHeader::new(egui::RichText::new(title).strong())
                            .id_salt(("categorie", c))
                            .default_open(true)
                            .show(ui, |ui| self.library_grid(ui, &ctx, group));
                    }
                    category = cat;
                    start = i;
                }
            }
            ui.add_space(8.0);
            ui.weak("Glisser une image sur le schéma, ou cliquer pour la poser au centre.");
        });
        self.library_drag_ghost(&ctx);
    }

    fn library_menu(&mut self, ui: &mut Ui) {
        if ui.button("Ajouter des images…").clicked() {
            self.add_files_to_library();
        }
        let one_image = self.selection.len() == 1 && self.selection.first().and_then(|id| self.board.node(*id)).is_some_and(|n| n.kind == Kind::Image);
        if ui.add_enabled(one_image, egui::Button::new("Ajouter l'image sélectionnée")).clicked() {
            self.add_selected_image_to_library();
        }
        ui.separator();
        if ui.button("Ouvrir le dossier").clicked()
            && let Err(e) = files::reveal(&self.lib.dir)
        {
            self.status = e;
        }
        if ui.button("Changer d'emplacement…").on_hover_text("Par exemple un dossier partagé avec les collègues").clicked() {
            self.choose_library_folder();
        }
        let custom = library::is_custom(&self.lib.app_dir);
        if ui.add_enabled(custom, egui::Button::new("Revenir au dossier par défaut")).clicked() {
            self.set_library_dir(None);
        }
        ui.separator();
        if ui.button("Remettre les symboles de départ").clicked() {
            self.restore_starter();
        }
        ui.separator();
        ui.weak(self.lib.dir.display().to_string());
    }

    fn restore_starter(&mut self) {
        self.status = match library::add_starter(&self.lib.dir) {
            Ok(0) => "Les symboles de départ sont déjà tous là.".into(),
            Ok(n) => format!("{n} symbole(s) de départ remis"),
            Err(e) => format!("Impossible : {e}"),
        };
        self.lib.rescan();
    }

    fn library_grid(&mut self, ui: &mut Ui, ctx: &egui::Context, group: &[Item]) {
        let cols = ((ui.available_width() + 6.0) / (THUMB + 14.0)).floor().max(1.0) as usize;
        let cell = vec2((ui.available_width() - 6.0 * (cols as f32 - 1.0)) / cols as f32, THUMB + 22.0);
        for row in group.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for it in row {
                    self.library_tile(ui, ctx, it, cell);
                }
            });
            ui.add_space(4.0);
        }
    }

    fn library_tile(&mut self, ui: &mut Ui, ctx: &egui::Context, it: &Item, cell: Vec2) {
        let (rect, resp) = ui.allocate_exact_size(cell, Sense::click_and_drag());
        resp.dnd_set_drag_payload(LibDrag(it.path.clone()));
        let hovered = resp.hovered() || resp.dragged();
        if hovered {
            ui.painter().rect_filled(rect, CornerRadius::same(6), ui.visuals().widgets.hovered.weak_bg_fill);
        }
        let img_area = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(rect.width() - 8.0, THUMB - 6.0));
        match self.library_thumb(ctx, it) {
            Some(tex) => {
                let s = tex.size_vec2();
                let k = (img_area.width() / s.x).min(img_area.height() / s.y);
                let r = Rect::from_center_size(img_area.center(), s * k);
                ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                ui.painter().rect_stroke(img_area.shrink(10.0), CornerRadius::same(4), Stroke::new(1.0, Color32::GRAY), StrokeKind::Inside);
            }
        }
        let name_rect = Rect::from_min_max(pos2(rect.min.x + 2.0, rect.max.y - 20.0), pos2(rect.max.x - 2.0, rect.max.y));
        let mut job = egui::text::LayoutJob::simple_singleline(it.name.clone(), FontId::proportional(12.0), ui.visuals().text_color());
        job.wrap = egui::text::TextWrapping::truncate_at_width(name_rect.width());
        let g = ui.painter().layout_job(job);
        let clipped = ui.painter().with_clip_rect(name_rect);
        let x = if g.size().x <= name_rect.width() { name_rect.center().x - g.size().x / 2.0 } else { name_rect.min.x };
        clipped.galley(pos2(x, name_rect.min.y + 2.0), g, Color32::BLACK);

        let resp = resp.on_hover_text(if it.category.is_empty() { it.name.clone() } else { format!("{} · {}", it.name, it.category) });
        if resp.clicked() {
            self.insert_library_item(&it.path, None);
        }
        resp.context_menu(|ui| {
            if ui.button("Poser au centre du schéma").clicked() {
                self.insert_library_item(&it.path, None);
                ui.close();
            }
            if ui.button("Renommer…").clicked() {
                self.lib.dialog = Some(LibDialog::Rename(it.clone(), it.name.clone()));
                ui.close();
            }
            if ui.button("Afficher dans le dossier").clicked() {
                if let Err(e) = files::reveal(&it.path) {
                    self.status = e;
                }
                ui.close();
            }
            ui.separator();
            if ui.button("Supprimer…").clicked() {
                self.lib.dialog = Some(LibDialog::Delete(it.clone()));
                ui.close();
            }
        });
    }

    /// Vignette qui suit le pointeur pendant un glisser depuis le panneau.
    fn library_drag_ghost(&self, ctx: &egui::Context) {
        let Some(p) = egui::DragAndDrop::payload::<LibDrag>(ctx) else { return };
        let Some(pos) = ctx.pointer_interact_pos() else { return };
        let Some((_, tex)) = self.lib.thumbs.get(&p.0) else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("fantome-biblio")));
        let s = tex.size_vec2();
        let k = 72.0 / s.x.max(s.y);
        let r = Rect::from_center_size(pos, s * k);
        painter.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha(200));
        ctx.set_cursor_icon(CursorIcon::Grabbing);
    }

    /// Fenêtres « Renommer » et « Supprimer ».
    pub(super) fn library_dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.lib.dialog.take() else { return };
        let mut keep = true;
        let mut outcome: Option<Result<String, String>> = None;
        let dialog = match dialog {
            LibDialog::Rename(item, mut text) => {
                egui::Modal::new(egui::Id::unique("biblio-renommer")).show(ctx, |ui| {
                    ui.set_width(320.0);
                    ui.heading("Renommer");
                    let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY));
                    r.request_focus();
                    let enter = ui.input(|i| i.key_pressed(Key::Enter));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Renommer").clicked() || enter {
                            outcome = Some(library::rename(&item, &text).map(|_| format!("Renommé en « {} »", text.trim())));
                            keep = false;
                        }
                        if ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            keep = false;
                        }
                    });
                });
                LibDialog::Rename(item, text)
            }
            LibDialog::Delete(item) => {
                let shared = library::is_custom(&self.lib.app_dir);
                egui::Modal::new(egui::Id::unique("biblio-supprimer")).show(ctx, |ui| {
                    ui.set_width(360.0);
                    ui.heading(format!("Supprimer « {} » ?", item.name));
                    ui.label("Le fichier est supprimé du dossier de la bibliothèque. Les schémas qui l'utilisent déjà ne changent pas.");
                    if shared {
                        ui.colored_label(Color32::from_rgb(200, 90, 20), "Ce dossier est peut-être partagé : l'image disparaîtra aussi pour les collègues.");
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Supprimer").clicked() {
                            outcome = Some(library::remove(&item).map(|_| format!("« {} » supprimé de la bibliothèque", item.name)));
                            keep = false;
                        }
                        if ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            keep = false;
                        }
                    });
                });
                LibDialog::Delete(item)
            }
        };
        if keep {
            self.lib.dialog = Some(dialog);
        }
        if let Some(r) = outcome {
            self.status = match r {
                Ok(m) | Err(m) => m,
            };
            self.lib.rescan();
        }
    }
}
