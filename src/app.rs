//! Interface : barre d'outils, canvas infini, interactions souris/clavier.

use crate::board::{self, Board, Camera, EdgeStyle, End, History, Id, Kind};
use crate::route::{self, Side, Who};
use crate::files;
use egui::{
    Align, Color32, CornerRadius, CursorIcon, Event, FontId, Key, Modifiers, PointerButton, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, Vec2, pos2, vec2,
};
use std::path::PathBuf;
use std::sync::Arc;

// ---------------------------------------------------------------- Couleurs

const PALETTE: [(&str, [u8; 4]); 8] = [
    ("Jaune", [255, 226, 110, 255]),
    ("Orange", [255, 190, 120, 255]),
    ("Rose", [255, 170, 190, 255]),
    ("Violet", [205, 175, 255, 255]),
    ("Bleu", [150, 200, 255, 255]),
    ("Vert", [160, 225, 150, 255]),
    ("Gris", [205, 205, 205, 255]),
    ("Noir", [40, 40, 40, 255]),
];
const TEXT_DARK: Color32 = Color32::from_rgb(30, 30, 30);
const ACCENT: Color32 = Color32::from_rgb(40, 120, 245);
const CANVAS_BG: Color32 = Color32::from_rgb(244, 244, 241);
const GRID_DOT: Color32 = Color32::from_rgb(205, 205, 200);
/// Nom de la touche "commande" affiché dans l'interface.
const CMD: &str = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
const DEFAULT_TEXT_COLOR: [u8; 4] = [40, 40, 40, 255];
/// Poignées « + » : distance au bord et rayon, en pixels écran.
const PLUS_OFFSET: f32 = 26.0;
const PLUS_RADIUS: f32 = 10.0;
/// Écart entre un élément et celui créé par « + », en unités monde.
const SPAWN_GAP: f32 = 100.0;
/// Distance (pixels écran) sous laquelle une extrémité se fixe sur un bord.
const PIN_SNAP: f32 = 16.0;
/// Rayon des coudes dessinés, en unités monde.
const CORNER: f32 = 14.0;

fn c32(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

fn darker(c: [u8; 4]) -> Color32 {
    let f = |v: u8| (v as f32 * 0.55) as u8;
    Color32::from_rgb(f(c[0]), f(c[1]), f(c[2]))
}

fn is_dark(c: [u8; 4]) -> bool {
    (0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32) < 110.0
}

// ---------------------------------------------------------------- État

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Select,
    Sticky,
    Rect,
    Ellipse,
    Text,
    Arrow,
}

impl Tool {
    const ALL: [(Tool, &'static str, &'static str, Key); 6] = [
        (Tool::Select, "Sélection", "V", Key::V),
        (Tool::Sticky, "Post-it", "S", Key::S),
        (Tool::Rect, "Rectangle", "R", Key::R),
        (Tool::Ellipse, "Ellipse", "O", Key::O),
        (Tool::Text, "Texte", "T", Key::T),
        (Tool::Arrow, "Flèche", "A", Key::A),
    ];

    fn kind(self) -> Option<Kind> {
        match self {
            Tool::Sticky => Some(Kind::Sticky),
            Tool::Rect => Some(Kind::Rect),
            Tool::Ellipse => Some(Kind::Ellipse),
            Tool::Text => Some(Kind::Text),
            _ => None,
        }
    }
}

enum Drag {
    None,
    Pan,
    Move { before: Board, start: Pos2, origins: Vec<(Id, Rect)> },
    Resize { before: Board, id: Id, orig: Rect, start: Pos2 },
    Create { kind: Kind, start: Pos2, cur: Pos2 },
    /// `spawn` : tirée depuis un « + », lâcher dans le vide crée un élément.
    Arrow { from: End, start: Pos2, cur: Pos2, spawn: bool },
    Marquee { start: Pos2, cur: Pos2, base: Vec<Id> },
    /// Déplacement d'une extrémité de flèche.
    EdgeEnd { before: Board, edge: Id, to_end: bool },
    /// Déplacement d'un segment de flèche (`base` : tracé complet au départ).
    Segment { before: Board, edge: Id, base: Vec<Pos2>, k: usize, horizontal: bool, start: Pos2 },
}

/// Poignées d'une flèche sélectionnée.
#[derive(Clone, Copy, PartialEq)]
enum EdgeHandle {
    From,
    To,
    Segment(usize),
}

#[derive(Clone, Copy)]
enum Pending {
    New,
    Open,
}

pub struct TableauApp {
    board: Board,
    history: History,
    cam: Camera,
    cam_ready: bool,
    canvas_size: Vec2,
    tool: Tool,
    color: [u8; 4],
    selection: Vec<Id>,
    selected_edge: Option<Id>,
    /// Étiquette de flèche en cours d'édition.
    editing_label: Option<Id>,
    label_before: Option<Board>,
    focus_label: bool,
    /// Tracés des flèches, recalculés seulement quand la géométrie change.
    routes: (u64, std::collections::HashMap<Id, Vec<Pos2>>),
    /// Élément survolé qui affiche ses poignées « + ».
    hover: Option<Id>,
    /// Instant du dernier clic sur un « + » (pour ignorer le double-clic qui suit).
    last_plus_click: f64,
    drag: Drag,
    editing: Option<Id>,
    edit_before: Option<Board>,
    focus_editor: bool,
    path: Option<PathBuf>,
    dirty: bool,
    session_dirty: bool,
    last_session_write: f64,
    now: f64,
    status: String,
    /// Texte placé dans le presse-papiers système + éléments copiés.
    clipboard: Option<(String, Board)>,
    pending: Option<Pending>,
    title: String,
}

impl TableauApp {
    pub fn new(cc: &eframe::CreationContext<'_>, open: Option<PathBuf>) -> Self {
        cc.egui_ctx.set_theme(egui::Theme::Light);
        let mut app = Self {
            board: Board::default(),
            history: History::default(),
            cam: Camera::default(),
            cam_ready: false,
            canvas_size: vec2(1200.0, 800.0),
            tool: Tool::Select,
            color: PALETTE[0].1,
            selection: Vec::new(),
            selected_edge: None,
            hover: None,
            routes: (0, std::collections::HashMap::new()),
            editing_label: None,
            label_before: None,
            focus_label: false,
            last_plus_click: f64::NEG_INFINITY,
            drag: Drag::None,
            editing: None,
            edit_before: None,
            focus_editor: false,
            path: None,
            dirty: false,
            session_dirty: false,
            last_session_write: 0.0,
            now: 0.0,
            status: String::new(),
            clipboard: None,
            pending: None,
            title: String::new(),
        };
        match open {
            Some(p) => app.open_path(p),
            None => {
                if let Some(s) = files::load_session() {
                    app.board = s.board;
                    app.path = s.path;
                    app.dirty = s.dirty;
                    app.status = "Session précédente restaurée".into();
                }
            }
        }
        app
    }

    // ------------------------------------------------------------ Modifs

    /// Enregistre l'état actuel dans l'historique, avant une modification.
    fn checkpoint(&mut self) {
        self.history.push(self.board.clone());
        self.changed();
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.session_dirty = true;
    }

    fn clean_selection(&mut self) {
        let b = &self.board;
        self.selection.retain(|id| b.node(*id).is_some());
        if self.selected_edge.is_some_and(|e| !b.edges.iter().any(|x| x.id == e)) {
            self.selected_edge = None;
        }
    }

    fn undo(&mut self) {
        self.stop_editing();
        if self.history.undo(&mut self.board) {
            self.changed();
            self.clean_selection();
        }
    }

    fn redo(&mut self) {
        self.stop_editing();
        if self.history.redo(&mut self.board) {
            self.changed();
            self.clean_selection();
        }
    }

    fn delete_selection(&mut self) {
        if self.selection.is_empty() && self.selected_edge.is_none() {
            return;
        }
        self.checkpoint();
        let sel = std::mem::take(&mut self.selection);
        self.board.delete_nodes(&sel);
        if let Some(e) = self.selected_edge.take() {
            self.board.delete_edge(e);
        }
    }

    fn duplicate_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint();
        self.selection = self.board.duplicate(&self.selection, vec2(24.0, 24.0));
    }

    fn set_color(&mut self, c: [u8; 4]) {
        self.color = c;
        if self.selection.is_empty() && self.selected_edge.is_none() {
            return;
        }
        self.checkpoint();
        for id in self.selection.clone() {
            if let Some(n) = self.board.node_mut(id) {
                n.color = c;
            }
        }
        if let Some(eid) = self.selected_edge
            && let Some(e) = self.board.edges.iter_mut().find(|e| e.id == eid)
        {
            e.color = c;
        }
    }

    fn nudge(&mut self, d: Vec2) {
        if self.selection.is_empty() {
            return;
        }
        self.checkpoint();
        for id in self.selection.clone() {
            if let Some(n) = self.board.node_mut(id) {
                n.rect = n.rect.translate(d);
            }
        }
    }

    fn create_node(&mut self, kind: Kind, rect: Rect) -> Id {
        self.stop_editing();
        let before = self.board.clone();
        let color = if kind == Kind::Text {
            if is_dark(self.color) || self.color == PALETTE[6].1 { self.color } else { DEFAULT_TEXT_COLOR }
        } else if kind == Kind::Sticky && is_dark(self.color) {
            PALETTE[0].1
        } else {
            self.color
        };
        let id = self.board.add_node(kind, rect, color);
        self.selection = vec![id];
        self.selected_edge = None;
        self.tool = Tool::Select;
        if matches!(kind, Kind::Sticky | Kind::Text) {
            // L'historique sera alimenté à la fin de l'édition : créer puis
            // abandonner un texte vide ne laisse ainsi aucune trace.
            self.begin_edit(id, before);
        } else {
            self.history.push(before);
            self.changed();
        }
        id
    }

    fn start_editing(&mut self, id: Id) {
        self.stop_editing();
        let before = self.board.clone();
        self.begin_edit(id, before);
    }

    fn begin_edit(&mut self, id: Id, before: Board) {
        self.edit_before = Some(before);
        self.editing = Some(id);
        self.focus_editor = true;
        self.selection = vec![id];
    }

    fn is_editing(&self) -> bool {
        self.editing.is_some() || self.editing_label.is_some()
    }

    fn start_label_edit(&mut self, edge: Id) {
        self.stop_editing();
        self.label_before = Some(self.board.clone());
        self.editing_label = Some(edge);
        self.focus_label = true;
        self.selected_edge = Some(edge);
        self.selection.clear();
    }

    fn stop_label_edit(&mut self) {
        let Some(id) = self.editing_label.take() else { return };
        if let Some(e) = self.board.edge_mut(id) {
            let trimmed = e.label.trim().to_string();
            e.label = trimmed;
        }
        if let Some(before) = self.label_before.take()
            && !before.same_content(&self.board)
        {
            self.history.push(before);
            self.changed();
        }
    }

    fn stop_editing(&mut self) {
        self.stop_label_edit();
        let Some(id) = self.editing.take() else { return };
        let before = self.edit_before.take();
        // Un bloc de texte vide n'a pas de raison d'exister.
        if let Some(n) = self.board.node(id)
            && n.kind == Kind::Text
            && n.text.trim().is_empty()
        {
            self.board.delete_nodes(&[id]);
            self.selection.retain(|x| *x != id);
        }
        if let Some(before) = before
            && !before.same_content(&self.board)
        {
            self.history.push(before);
            self.changed();
        }
    }

    // ------------------------------------------------------------ Presse-papiers

    fn copy(&mut self, ctx: &egui::Context) {
        if self.selection.is_empty() {
            return;
        }
        let mut sub = self.board.clone();
        let keep: Vec<Id> = self.selection.clone();
        let drop: Vec<Id> = sub.nodes.iter().map(|n| n.id).filter(|id| !keep.contains(id)).collect();
        sub.delete_nodes(&drop);
        sub.edges.retain(|e| e.from.node_id().is_some() && e.to.node_id().is_some());
        let text = sub.nodes.iter().map(|n| n.text.as_str()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n");
        // Marqueur pour reconnaître notre propre copie au moment de coller.
        let marker = if text.is_empty() { "\u{200B}".to_string() } else { text };
        ctx.copy_text(marker.clone());
        self.clipboard = Some((marker, sub));
        self.status = format!("{} élément(s) copié(s)", keep.len());
    }

    fn paste(&mut self, text: &str) {
        self.checkpoint();
        if let Some((marker, sub)) = &self.clipboard
            && marker == text
        {
            // Colle nos éléments, décalés pour qu'ils restent visibles.
            let offset = vec2(30.0, 30.0);
            let sub = sub.clone();
            let new_ids = self.board.import(&sub, offset);
            // La copie suivante se collera encore un cran plus loin.
            if let Some((_, s)) = &mut self.clipboard {
                for n in &mut s.nodes {
                    n.rect = n.rect.translate(offset);
                }
                for e in &mut s.edges {
                    for p in &mut e.points {
                        *p += offset;
                    }
                }
            }
            self.selection = new_ids;
        } else if !text.trim().is_empty() {
            // Texte venant d'ailleurs : on en fait un post-it au centre de la vue.
            let center = self.cam.to_world(Pos2::ZERO, (self.canvas_size / 2.0).to_pos2());
            let rect = Rect::from_center_size(center, Kind::Sticky.default_size());
            let color = if is_dark(self.color) { PALETTE[0].1 } else { self.color };
            let id = self.board.add_node(Kind::Sticky, rect, color);
            self.board.node_mut(id).unwrap().text = text.to_string();
            self.selection = vec![id];
        }
        self.selected_edge = None;
    }

    // ------------------------------------------------------------ Fichiers

    fn file_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Sans titre".into())
    }

    fn save(&mut self) {
        self.stop_editing();
        match self.path.clone() {
            Some(p) => self.write_to(p),
            None => self.save_as(),
        }
    }

    fn save_as(&mut self) {
        self.stop_editing();
        if let Some(p) = files::pick_save(self.path.as_deref()) {
            self.write_to(p);
        }
    }

    fn write_to(&mut self, p: PathBuf) {
        match files::write_atomic(&p, &self.board.to_json()) {
            Ok(()) => {
                self.status = format!("Enregistré : {}", p.display());
                self.path = Some(p);
                self.dirty = false;
                self.write_session();
            }
            Err(e) => self.status = format!("Échec de l'enregistrement : {e}"),
        }
    }

    fn request(&mut self, action: Pending) {
        self.stop_editing();
        if self.dirty && !(self.board.nodes.is_empty() && self.board.edges.is_empty()) {
            self.pending = Some(action);
        } else {
            self.run(action);
        }
    }

    fn run(&mut self, action: Pending) {
        match action {
            Pending::New => {
                self.replace_board(Board::default(), None);
                self.status = "Nouveau tableau".into();
            }
            Pending::Open => {
                if let Some(p) = files::pick_open() {
                    self.open_path(p);
                }
            }
        }
    }

    fn open_path(&mut self, p: PathBuf) {
        match files::load(&p) {
            Ok(b) => {
                self.status = format!("Ouvert : {}", p.display());
                self.replace_board(b, Some(p));
            }
            Err(e) => self.status = e,
        }
    }

    fn replace_board(&mut self, b: Board, path: Option<PathBuf>) {
        self.board = b;
        self.path = path;
        self.history.clear();
        self.selection.clear();
        self.selected_edge = None;
        self.editing = None;
        self.edit_before = None;
        self.drag = Drag::None;
        self.dirty = false;
        self.cam_ready = false;
        self.write_session();
    }

    fn write_session(&mut self) {
        let s = files::Session { path: self.path.clone(), dirty: self.dirty, board: self.board.clone() };
        if let Err(e) = files::save_session(&s) {
            self.status = format!("Sauvegarde de session impossible : {e}");
        }
        self.session_dirty = false;
        self.last_session_write = self.now;
    }

    // ------------------------------------------------------------ Vue

    fn fit_all(&mut self) {
        let size = self.canvas_size;
        let bounds = self.board.nodes.iter().map(|n| n.rect).reduce(|a, b| a.union(b));
        match bounds {
            Some(b) => {
                let margin = 80.0;
                let z = ((size.x - 2.0 * margin) / b.width().max(1.0))
                    .min((size.y - 2.0 * margin) / b.height().max(1.0))
                    .clamp(board::MIN_ZOOM, 1.5);
                self.cam.zoom = z;
                self.cam.center_on(b.center(), size);
            }
            None => {
                self.cam.zoom = 1.0;
                self.cam.center_on(Pos2::ZERO, size);
            }
        }
    }

    fn zoom_by(&mut self, f: f32) {
        let c = (self.canvas_size / 2.0).to_pos2();
        self.cam.zoom_at(Pos2::ZERO, c, f);
    }

    // ------------------------------------------------------------ Clavier

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() {
            return;
        }
        let cmd = Modifiers::COMMAND;
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;

        // Disponibles même pendant l'édition de texte.
        let (save_as, save) =
            ctx.input_mut(|i| (i.consume_key(cmd_shift, Key::S), i.consume_key(cmd, Key::S)));
        if save_as {
            self.save_as();
        } else if save {
            self.save();
        }
        if self.is_editing() {
            return;
        }

        let mut paste_text = None;
        let mut copy = false;
        let mut cut = false;
        let a = ctx.input_mut(|i| {
            for e in &i.events {
                match e {
                    Event::Copy => copy = true,
                    Event::Cut => cut = true,
                    Event::Paste(t) => paste_text = Some(t.clone()),
                    _ => {}
                }
            }
            let mut tool = None;
            if !i.modifiers.command && !i.modifiers.alt {
                for (t, _, _, k) in Tool::ALL {
                    if i.consume_key(Modifiers::NONE, k) {
                        tool = Some(t);
                    }
                }
            }
            let step = if i.modifiers.shift { 10.0 } else { 1.0 };
            let mut nudge = Vec2::ZERO;
            for (k, d) in [(Key::ArrowLeft, vec2(-1., 0.)), (Key::ArrowRight, vec2(1., 0.)), (Key::ArrowUp, vec2(0., -1.)), (Key::ArrowDown, vec2(0., 1.))] {
                if i.key_pressed(k) {
                    nudge += d * step;
                }
            }
            (
                i.consume_key(cmd_shift, Key::Z) || i.consume_key(cmd, Key::Y),
                i.consume_key(cmd, Key::Z),
                i.consume_key(cmd, Key::O),
                i.consume_key(cmd, Key::N),
                i.consume_key(cmd, Key::D),
                i.consume_key(cmd, Key::A),
                i.consume_key(cmd, Key::Num0),
                i.consume_key(cmd, Key::Num1),
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter),
                tool,
                nudge,
            )
        });
        let (redo, undo, open, new, dup, all, z100, fit, del, esc, enter, tool, nudge) = a;
        if redo {
            self.redo();
        } else if undo {
            self.undo();
        }
        if open {
            self.request(Pending::Open);
        }
        if new {
            self.request(Pending::New);
        }
        if dup {
            self.duplicate_selection();
        }
        if all {
            self.selection = self.board.nodes.iter().map(|n| n.id).collect();
        }
        if z100 {
            let c = (self.canvas_size / 2.0).to_pos2();
            let f = 1.0 / self.cam.zoom;
            self.cam.zoom_at(Pos2::ZERO, c, f);
        }
        if fit {
            self.fit_all();
        }
        if del {
            self.delete_selection();
        }
        if esc {
            self.selection.clear();
            self.selected_edge = None;
            self.tool = Tool::Select;
            self.drag = Drag::None;
        }
        if enter && self.selection.len() == 1 {
            self.start_editing(self.selection[0]);
        } else if enter
            && self.selection.is_empty()
            && let Some(e) = self.selected_edge
        {
            self.start_label_edit(e);
        }
        if let Some(t) = tool {
            self.tool = t;
        }
        if nudge != Vec2::ZERO {
            self.nudge(nudge);
        }
        if copy || cut {
            self.copy(ctx);
            if cut {
                self.delete_selection();
            }
        }
        if let Some(t) = paste_text {
            self.paste(&t);
        }
    }

    // ------------------------------------------------------------ Barre d'outils

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            self.file_menu(ui);
            ui.separator();
            for (t, label, key, _) in Tool::ALL {
                if ui.selectable_label(self.tool == t, label).on_hover_text(format!("Raccourci : {key}")).clicked() {
                    self.stop_editing();
                    self.tool = t;
                }
            }
            ui.separator();
            for (name, c) in PALETTE {
                let size = vec2(20.0, 20.0);
                let (r, resp) = ui.allocate_exact_size(size, Sense::click());
                let selected = self.color == c;
                ui.painter().rect_filled(r, CornerRadius::same(10), c32(c));
                ui.painter().rect_stroke(
                    r,
                    CornerRadius::same(10),
                    if selected { Stroke::new(2.5, ACCENT) } else { Stroke::new(1.0, Color32::from_gray(150)) },
                    StrokeKind::Outside,
                );
                if resp.on_hover_text(name).clicked() {
                    self.set_color(c);
                }
            }
            ui.separator();
            if ui.add_enabled(self.history.can_undo(), egui::Button::new("Annuler")).on_hover_text(format!("{CMD}+Z")).clicked() {
                self.undo();
            }
            if ui.add_enabled(self.history.can_redo(), egui::Button::new("Rétablir")).on_hover_text(format!("Maj+{CMD}+Z")).clicked() {
                self.redo();
            }
            ui.separator();
            if ui.button("−").on_hover_text("Dézoomer").clicked() {
                self.zoom_by(1.0 / 1.25);
            }
            if ui.button(format!("{:.0} %", self.cam.zoom * 100.0)).on_hover_text(format!("Revenir à 100 % ({CMD}+0)")).clicked() {
                let c = (self.canvas_size / 2.0).to_pos2();
                let f = 1.0 / self.cam.zoom;
                self.cam.zoom_at(Pos2::ZERO, c, f);
            }
            if ui.button("+").on_hover_text("Zoomer").clicked() {
                self.zoom_by(1.25);
            }
            if ui.button("Tout voir").on_hover_text(format!("{CMD}+1")).clicked() {
                self.fit_all();
            }
            if let Some(eid) = self.selected_edge
                && let Some(style) = self.board.edges.iter().find(|e| e.id == eid).map(|e| e.style)
            {
                ui.separator();
                ui.label("Flèche :");
                for (st, label) in [(EdgeStyle::Elbow, "Coudée"), (EdgeStyle::Straight, "Droite")] {
                    if ui.selectable_label(style == st, label).clicked() && style != st {
                        self.checkpoint();
                        if let Some(e) = self.board.edges.iter_mut().find(|e| e.id == eid) {
                            e.style = st;
                        }
                    }
                }
                let manual = self.board.edge(eid).is_some_and(|e| !e.points.is_empty());
                if ui
                    .add_enabled(manual, egui::Button::new("Route auto"))
                    .on_hover_text("Oublier les coudes posés à la main")
                    .clicked()
                {
                    self.checkpoint();
                    if let Some(e) = self.board.edge_mut(eid) {
                        e.points.clear();
                    }
                }
                ui.weak("Double-clic : étiquette");
            }
        });
    }

    fn file_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("Fichier", |ui| {
            if ui.add(egui::Button::new("Nouveau").shortcut_text(format!("{CMD}+N"))).clicked() {
                self.request(Pending::New);
            }
            if ui.add(egui::Button::new("Ouvrir…").shortcut_text(format!("{CMD}+O"))).clicked() {
                self.request(Pending::Open);
            }
            ui.separator();
            if ui.add(egui::Button::new("Enregistrer").shortcut_text(format!("{CMD}+S"))).clicked() {
                self.save();
            }
            if ui.add(egui::Button::new("Enregistrer sous…").shortcut_text(format!("Maj+{CMD}+S"))).clicked() {
                self.save_as();
            }
        });
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(format!("{}{}", self.file_name(), if self.dirty { " — modifié" } else { "" }));
            ui.separator();
            ui.label(format!("{} élément(s), {} flèche(s)", self.board.nodes.len(), self.board.edges.len()));
            if !self.status.is_empty() {
                ui.separator();
                ui.label(&self.status);
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.weak(format!("Double-clic : éditer · Espace+glisser : déplacer la vue · {CMD}+molette ou pincer : zoom"));
            });
        });
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending else { return };
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("confirmer")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.heading("Modifications non enregistrées");
            ui.label(format!("Enregistrer « {} » avant de continuer ?", self.file_name()));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Enregistrer").clicked() {
                    choice = Some(0);
                }
                if ui.button("Ne pas enregistrer").clicked() {
                    choice = Some(1);
                }
                if ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    choice = Some(2);
                }
            });
        });
        match choice {
            Some(0) => {
                self.pending = None;
                self.save();
                if !self.dirty {
                    self.run(action);
                }
            }
            Some(1) => {
                self.pending = None;
                self.run(action);
            }
            Some(_) => self.pending = None,
            None => {}
        }
    }

    // ------------------------------------------------------------ Canvas

    fn canvas(&mut self, ui: &mut Ui) {
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let area = resp.rect;
        let origin = area.min;
        // La caméra travaille avec une origine à (0,0) pour les actions de la barre d'outils.
        self.canvas_size = area.size();
        if !self.cam_ready {
            self.fit_all();
            self.cam_ready = true;
        }
        // Pour le reste de la fonction, on raisonne dans le repère du canvas.
        let cam = |s: &Self| s.cam;
        let to_world = |s: &Self, sp: Pos2| cam(s).to_world(origin, sp);

        // --- Zoom et défilement
        if resp.contains_pointer() && self.pending.is_none() {
            let (scroll, zoom, hover) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
            if (zoom - 1.0).abs() > f32::EPSILON {
                if let Some(h) = hover {
                    self.cam.zoom_at(origin, h, zoom);
                }
            } else if scroll != Vec2::ZERO {
                self.cam.offset += scroll;
            }
        }

        let (pointer, press, space, shift, alt) = ui.input(|i| {
            (
                i.pointer.interact_pos().or(i.pointer.hover_pos()),
                i.pointer.press_origin(),
                i.key_down(Key::Space),
                i.modifiers.shift,
                i.modifiers.alt,
            )
        });
        let space = space && !self.is_editing();

        // --- Déplacement de la vue au bouton du milieu
        if resp.dragged_by(PointerButton::Middle) || resp.dragged_by(PointerButton::Secondary) {
            self.cam.offset += resp.drag_delta();
        }

        self.update_hover(origin, pointer, space);

        // --- Bouton principal
        if resp.drag_started_by(PointerButton::Primary)
            && let Some(sp) = press
        {
            if let Some(h) = self.edge_handle_hit(origin, sp).filter(|_| !space) {
                self.begin_edge_handle_drag(h, origin, sp);
            } else {
                match self.plus_hit(origin, sp) {
                    Some((id, side)) if !space => self.begin_plus_drag(id, side),
                    _ => self.begin_drag(origin, sp, space, shift, alt),
                }
            }
        }
        if resp.dragged_by(PointerButton::Primary)
            && let Some(cur) = pointer
        {
            let w = to_world(self, cur);
            self.update_drag(w, resp.drag_delta());
        }
        if resp.drag_stopped_by(PointerButton::Primary) {
            self.end_drag();
        }
        if resp.clicked()
            && let Some(sp) = pointer
        {
            match self.plus_hit(origin, sp) {
                Some((id, side)) => self.create_next(id, side),
                None => {
                    let w = to_world(self, sp);
                    self.click(w, shift);
                }
            }
        }
        if resp.double_clicked()
            && self.now - self.last_plus_click > 0.6
            && let Some(sp) = pointer
        {
            let w = to_world(self, sp);
            self.double_click(w);
        }

        // --- Curseur
        if resp.hovered()
            && let Some(sp) = pointer
        {
            let icon = if space || matches!(self.drag, Drag::Pan) {
                if ui.input(|i| i.pointer.primary_down()) { CursorIcon::Grabbing } else { CursorIcon::Grab }
            } else if self.tool != Tool::Select {
                CursorIcon::Crosshair
            } else if let Some(h) = self.edge_handle_hit(origin, sp) {
                match h {
                    EdgeHandle::Segment(k) => {
                        let horizontal = self.selected_route().is_some_and(|(_, p)| p.get(k + 1).is_some_and(|b| (p[k].y - b.y).abs() < 0.5));
                        if horizontal { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal }
                    }
                    _ => CursorIcon::Grab,
                }
            } else if self.plus_hit(origin, sp).is_some() {
                CursorIcon::PointingHand
            } else if self.handle_hit(origin, sp).is_some() || matches!(self.drag, Drag::Resize { .. }) {
                CursorIcon::ResizeNwSe
            } else if self.board.node_at(to_world(self, sp)).is_some() {
                CursorIcon::Move
            } else {
                CursorIcon::Default
            };
            ui.ctx().set_cursor_icon(icon);
        }

        // --- Dessin
        let fp = route::fingerprint(&self.board);
        if fp != self.routes.0 || self.routes.1.len() != self.board.edges.len() {
            self.routes = (fp, route::route_all(&self.board));
        }
        let painter = painter.with_clip_rect(area);
        painter.rect_filled(area, CornerRadius::ZERO, CANVAS_BG);
        self.draw_grid(&painter, area);
        self.draw_edges(&painter, origin);
        let grow = self.draw_nodes(&painter, origin);
        self.draw_overlays(&painter, origin, pointer);

        // Les blocs de texte s'agrandissent pour contenir leur texte.
        for (id, h) in grow {
            if let Some(n) = self.board.node_mut(id) {
                n.rect.max.y = n.rect.min.y + h;
            }
        }

        self.text_editor(ui, origin);
        self.label_editor(ui, origin);
    }

    fn handle_rect(&self, origin: Pos2) -> Option<(Id, Rect)> {
        if self.selection.len() != 1 || self.editing.is_some() {
            return None;
        }
        let id = self.selection[0];
        let n = self.board.node(id)?;
        let sr = self.cam.rect_to_screen(origin, n.rect);
        Some((id, Rect::from_center_size(sr.max, vec2(12.0, 12.0))))
    }

    fn handle_hit(&self, origin: Pos2, sp: Pos2) -> Option<Id> {
        self.handle_rect(origin).filter(|(_, r)| r.expand(3.0).contains(sp)).map(|(id, _)| id)
    }

    fn begin_drag(&mut self, origin: Pos2, sp: Pos2, space: bool, shift: bool, alt: bool) {
        if space {
            self.drag = Drag::Pan;
            return;
        }
        let w = self.cam.to_world(origin, sp);
        // Clic dans le nœud en cours d'édition : laisser le champ de texte gérer.
        if let Some(e) = self.editing
            && self.board.node(e).is_some_and(|n| n.contains(w))
        {
            return;
        }
        let resize = self.handle_hit(origin, sp);
        self.stop_editing();
        match self.tool {
            Tool::Select if alt && self.edge_near(w, 8.0 / self.cam.zoom, None).is_some() => {
                // Option+glisser depuis une flèche : nouvelle branche.
                let (id, t) = self.edge_near(w, 8.0 / self.cam.zoom, None).expect("vérifié");
                self.drag = Drag::Arrow { from: End::Edge { id, t }, start: w, cur: w, spawn: false };
            }
            Tool::Select => {
                if let Some(id) = resize
                    && let Some(n) = self.board.node(id)
                {
                    self.drag = Drag::Resize { before: self.board.clone(), id, orig: n.rect, start: w };
                } else if let Some(id) = self.board.node_at(w) {
                    if !self.selection.contains(&id) {
                        if shift {
                            self.selection.push(id);
                        } else {
                            self.selection = vec![id];
                        }
                    }
                    self.selected_edge = None;
                    let before = self.board.clone();
                    self.board.bring_to_front(&self.selection);
                    let origins = self.selection.iter().filter_map(|id| self.board.node(*id).map(|n| (*id, n.rect))).collect();
                    self.drag = Drag::Move { before, start: w, origins };
                } else {
                    let base = if shift { self.selection.clone() } else { Vec::new() };
                    if !shift {
                        self.selection.clear();
                        self.selected_edge = None;
                    }
                    self.drag = Drag::Marquee { start: w, cur: w, base };
                }
            }
            Tool::Arrow => {
                let from = self.target_end(w, None, End::Point(w));
                self.drag = Drag::Arrow { from, start: w, cur: w, spawn: false };
            }
            t => {
                if let Some(kind) = t.kind() {
                    self.drag = Drag::Create { kind, start: w, cur: w };
                }
            }
        }
    }

    fn update_drag(&mut self, w: Pos2, screen_delta: Vec2) {
        match &mut self.drag {
            Drag::None => {}
            Drag::Pan => self.cam.offset += screen_delta,
            Drag::Move { start, origins, .. } => {
                let d = w - *start;
                for (id, r) in origins.clone() {
                    if let Some(n) = self.board.node_mut(id) {
                        n.rect = r.translate(d);
                    }
                }
            }
            Drag::Resize { id, orig, start, .. } => {
                let (id, orig, start) = (*id, *orig, *start);
                let max = (orig.max + (w - start)).max(orig.min + vec2(24.0, 24.0));
                if let Some(n) = self.board.node_mut(id) {
                    n.rect = Rect::from_min_max(orig.min, max);
                }
            }
            Drag::Create { cur, .. } | Drag::Arrow { cur, .. } => *cur = w,
            Drag::EdgeEnd { edge, to_end, .. } => {
                let (edge, to_end) = (*edge, *to_end);
                let Some(e) = self.board.edge(edge) else { return };
                let other = if to_end { e.from } else { e.to };
                let end = self.target_end(w, Some(edge), other);
                if let Some(e) = self.board.edge_mut(edge) {
                    if to_end { e.to = end } else { e.from = end }
                }
            }
            Drag::Segment { edge, base, k, horizontal, start, .. } => {
                let delta = if *horizontal { w.y - start.y } else { w.x - start.x };
                let full = route::move_segment(base, *k, delta);
                let edge = *edge;
                if let Some(e) = self.board.edge_mut(edge) {
                    e.points = full[1..full.len() - 1].to_vec();
                }
            }
            Drag::Marquee { start, cur, base } => {
                *cur = w;
                let mut sel = base.clone();
                for id in self.board.nodes_in(board::rect_from_points(*start, w)) {
                    if !sel.contains(&id) {
                        sel.push(id);
                    }
                }
                self.selection = sel;
            }
        }
    }

    fn end_drag(&mut self) {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::EdgeEnd { before, .. } | Drag::Segment { before, .. } => {
                if !before.same_content(&self.board) {
                    self.history.push(before);
                    self.changed();
                }
            }
            Drag::Move { before, .. } | Drag::Resize { before, .. } => {
                if before != self.board {
                    self.history.push(before);
                    self.changed();
                }
            }
            Drag::Create { kind, start, cur } => {
                let r = board::rect_from_points(start, cur);
                let r = if r.width() < 12.0 || r.height() < 12.0 {
                    Rect::from_center_size(start, kind.default_size())
                } else {
                    r
                };
                self.create_node(kind, r);
            }
            Drag::Arrow { from, start, cur, spawn } => {
                let to = self.target_end(cur, None, from);
                if spawn {
                    self.finish_plus_drag(from, to, start, cur);
                    return;
                }
                let degenerate = !(from.node_id().is_some() && to.node_id().is_some()) && (cur - start).length() < 12.0;
                if !degenerate {
                    self.checkpoint();
                    // Une branche garde la couleur de sa flèche mère (même signal).
                    let color = match from.edge_id().and_then(|p| self.board.edge(p)) {
                        Some(parent) => parent.color,
                        None if self.color == PALETTE[0].1 => DEFAULT_TEXT_COLOR,
                        None => self.color,
                    };
                    let id = self.board.add_edge(from, to, color, EdgeStyle::Elbow);
                    self.selection.clear();
                    self.selected_edge = Some(id);
                    self.tool = Tool::Select;
                }
            }
            Drag::None | Drag::Pan | Drag::Marquee { .. } => {}
        }
    }

    fn click(&mut self, w: Pos2, shift: bool) {
        if let Some(e) = self.editing {
            if self.board.node(e).is_some_and(|n| n.contains(w)) {
                return;
            }
            self.stop_editing();
        }
        match self.tool {
            Tool::Select => {
                if let Some(id) = self.board.node_at(w) {
                    if shift {
                        if let Some(pos) = self.selection.iter().position(|x| *x == id) {
                            self.selection.remove(pos);
                        } else {
                            self.selection.push(id);
                        }
                    } else {
                        self.selection = vec![id];
                    }
                    self.selected_edge = None;
                } else if let Some((e, _)) = self.edge_near(w, 6.0 / self.cam.zoom, None) {
                    self.selection.clear();
                    self.selected_edge = Some(e);
                } else if !shift {
                    self.selection.clear();
                    self.selected_edge = None;
                }
            }
            Tool::Arrow => {}
            t => {
                if let Some(kind) = t.kind() {
                    self.create_node(kind, Rect::from_center_size(w, kind.default_size()));
                }
            }
        }
    }

    fn double_click(&mut self, w: Pos2) {
        if let Some(id) = self.board.node_at(w) {
            if self.editing != Some(id) {
                self.start_editing(id);
            }
        } else if let Some((e, _)) = self.edge_near(w, 8.0 / self.cam.zoom, None) {
            self.start_label_edit(e);
        } else if self.tool == Tool::Select {
            let size = Kind::Text.default_size();
            self.create_node(Kind::Text, Rect::from_min_size(w - vec2(10.0, size.y / 2.0), size));
        }
    }

    // ------------------------------------------------------------ Dessin

    fn draw_grid(&self, painter: &egui::Painter, area: Rect) {
        let mut step = 40.0 * self.cam.zoom;
        while step < 16.0 {
            step *= 5.0;
        }
        let off = area.min + self.cam.offset;
        let start_x = area.min.x + (off.x - area.min.x).rem_euclid(step);
        let start_y = area.min.y + (off.y - area.min.y).rem_euclid(step);
        let r = (1.2 * self.cam.zoom.sqrt()).clamp(0.8, 1.6);
        let mut y = start_y;
        while y < area.max.y {
            let mut x = start_x;
            while x < area.max.x {
                painter.circle_filled(pos2(x, y), r, GRID_DOT);
                x += step;
            }
            y += step;
        }
    }

    fn font_size(&self, kind: Kind) -> f32 {
        let base = match kind {
            Kind::Text => 20.0,
            _ => 16.0,
        };
        // Tailles arrondies pour limiter le nombre de polices à rastériser.
        ((base * self.cam.zoom * 2.0).round() / 2.0).clamp(1.0, 160.0)
    }

    fn padding(&self, kind: Kind) -> f32 {
        let base = match kind {
            Kind::Text => 4.0,
            Kind::Ellipse => 22.0,
            _ => 12.0,
        };
        base * self.cam.zoom
    }

    fn text_color(n: &board::Node) -> Color32 {
        match n.kind {
            Kind::Text => c32(n.color),
            Kind::Sticky if is_dark(n.color) => Color32::WHITE,
            _ => TEXT_DARK,
        }
    }

    fn layout(painter: &egui::Painter, text: &str, size: f32, color: Color32, wrap: f32, center: bool) -> Arc<egui::Galley> {
        let mut job = egui::text::LayoutJob::simple(text.to_owned(), FontId::proportional(size), color, wrap.max(1.0));
        if center {
            job.halign = Align::Center;
        }
        painter.layout_job(job)
    }

    /// Dessine les éléments ; renvoie les blocs de texte à agrandir.
    fn draw_nodes(&self, painter: &egui::Painter, origin: Pos2) -> Vec<(Id, f32)> {
        let mut grow = Vec::new();
        let z = self.cam.zoom;
        let visible = painter.clip_rect();
        for n in &self.board.nodes {
            let sr = self.cam.rect_to_screen(origin, n.rect);
            if !sr.expand(10.0).intersects(visible) {
                continue;
            }
            match n.kind {
                Kind::Sticky => {
                    painter.rect_filled(sr.translate(vec2(2.0, 4.0) * z), CornerRadius::same(3), Color32::from_black_alpha(28));
                    painter.rect_filled(sr, CornerRadius::same(3), c32(n.color));
                }
                Kind::Rect => {
                    let mut fill = n.color;
                    fill[3] = 90;
                    painter.rect_filled(sr, CornerRadius::same(6), c32(fill));
                    painter.rect_stroke(sr, CornerRadius::same(6), Stroke::new((2.0 * z).max(1.0), darker(n.color)), StrokeKind::Inside);
                }
                Kind::Ellipse => {
                    let mut fill = n.color;
                    fill[3] = 90;
                    painter.add(Shape::ellipse_filled(sr.center(), sr.size() / 2.0, c32(fill)));
                    painter.add(Shape::ellipse_stroke(sr.center(), sr.size() / 2.0, Stroke::new((2.0 * z).max(1.0), darker(n.color))));
                }
                Kind::Text => {}
            }
            if self.editing == Some(n.id) || n.text.is_empty() {
                if n.kind == Kind::Text && self.editing != Some(n.id) {
                    painter.rect_stroke(sr, CornerRadius::ZERO, Stroke::new(1.0, Color32::from_gray(170)), StrokeKind::Inside);
                }
                continue;
            }
            let pad = self.padding(n.kind);
            let inner = sr.shrink(pad);
            let center = matches!(n.kind, Kind::Rect | Kind::Ellipse);
            let g = Self::layout(painter, &n.text, self.font_size(n.kind), Self::text_color(n), inner.width(), center);
            let pos = if center {
                pos2(inner.center().x, inner.center().y - g.size().y / 2.0)
            } else {
                inner.min
            };
            if n.kind == Kind::Text {
                let needed = (g.size().y + 2.0 * pad) / z;
                if needed > n.rect.height() + 0.5 {
                    grow.push((n.id, needed));
                }
            }
            painter.with_clip_rect(sr.intersect(visible)).galley(pos, g, TEXT_DARK);
        }
        grow
    }

    fn draw_edges(&self, painter: &egui::Painter, origin: Pos2) {
        let z = self.cam.zoom;
        let width = (2.0 * z).max(1.5);
        for e in &self.board.edges {
            let Some(path) = self.routes.1.get(&e.id) else { continue };
            let pts: Vec<Pos2> = path.iter().map(|p| self.cam.to_screen(origin, *p)).collect();
            if self.selected_edge == Some(e.id) {
                painter.add(Shape::line(rounded(&pts, CORNER * z), Stroke::new(width + 5.0, ACCENT.gamma_multiply(0.35))));
            }
            draw_arrow(painter, &pts, Stroke::new(width, c32(e.color)), 12.0 * z.max(0.5), CORNER * z);
            // Point de jonction d'un embranchement.
            if e.from.edge_id().is_some() {
                painter.circle_filled(pts[0], (3.5 * z).max(2.5), c32(e.color));
            }
        }
        // Étiquettes par-dessus les lignes : un fond couleur canvas « coupe » la ligne.
        for e in &self.board.edges {
            if e.label.is_empty() || self.editing_label == Some(e.id) {
                continue;
            }
            let Some(path) = self.routes.1.get(&e.id) else { continue };
            let at = self.cam.to_screen(origin, route::point_at(path, 0.5));
            let color = if is_dark(e.color) { c32(e.color) } else { darker(e.color) };
            let g = Self::layout(painter, &e.label, self.label_size(), color, f32::INFINITY, false);
            let r = Rect::from_center_size(at, g.size());
            painter.rect_filled(r.expand2(vec2(6.0, 2.0) * z.max(0.5)), CornerRadius::same(3), CANVAS_BG);
            painter.galley(r.min, g, color);
        }
    }

    fn label_size(&self) -> f32 {
        ((15.0 * self.cam.zoom * 2.0).round() / 2.0).clamp(1.0, 120.0)
    }

    fn draw_overlays(&self, painter: &egui::Painter, origin: Pos2, pointer: Option<Pos2>) {
        let sel_stroke = Stroke::new(2.0, ACCENT);
        for id in &self.selection {
            if let Some(n) = self.board.node(*id) {
                let sr = self.cam.rect_to_screen(origin, n.rect).expand(3.0);
                painter.rect_stroke(sr, CornerRadius::same(4), sel_stroke, StrokeKind::Outside);
            }
        }
        if let Some((_, h)) = self.handle_rect(origin) {
            painter.rect_filled(h, CornerRadius::same(2), Color32::WHITE);
            painter.rect_stroke(h, CornerRadius::same(2), sel_stroke, StrokeKind::Inside);
        }
        match &self.drag {
            Drag::Marquee { start, cur, .. } => {
                let r = Rect::from_two_pos(self.cam.to_screen(origin, *start), self.cam.to_screen(origin, *cur));
                painter.rect_filled(r, CornerRadius::ZERO, ACCENT.gamma_multiply(0.08));
                painter.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
            }
            Drag::Create { kind, start, cur } => {
                let r = Rect::from_two_pos(self.cam.to_screen(origin, *start), self.cam.to_screen(origin, *cur));
                let s = Stroke::new(1.5, ACCENT);
                if *kind == Kind::Ellipse {
                    painter.add(Shape::ellipse_stroke(r.center(), r.size() / 2.0, s));
                } else {
                    painter.rect_stroke(r, CornerRadius::same(4), s, StrokeKind::Inside);
                }
            }
            Drag::Arrow { from, cur, spawn, .. } => {
                let to = self.target_end(*cur, None, *from);
                self.draw_snap_hints(painter, origin, *cur);
                if let Some(n) = to.node_id().and_then(|id| self.board.node(id)) {
                    let r = self.cam.rect_to_screen(origin, n.rect).expand(4.0);
                    painter.rect_stroke(r, CornerRadius::same(6), Stroke::new(2.0, ACCENT.gamma_multiply(0.6)), StrokeKind::Outside);
                } else if *spawn
                    && let End::Node(src) = from
                    && let Some(n) = self.board.node(*src)
                {
                    // Aperçu de l'élément qui sera créé au lâcher.
                    let ghost = self.cam.rect_to_screen(origin, Rect::from_center_size(*cur, n.rect.size()));
                    draw_ghost(painter, ghost, n.kind);
                }
                let who = Who::of(None, *from, to);
                if let Some(path) = route::route_edge(&self.board, *from, to, EdgeStyle::Elbow, &[], who, &self.routes.1, &self.occupied()) {
                    let pts: Vec<Pos2> = path.iter().map(|p| self.cam.to_screen(origin, *p)).collect();
                    draw_arrow(painter, &pts, Stroke::new(2.0, ACCENT), 12.0, CORNER * self.cam.zoom);
                }
            }
            Drag::EdgeEnd { .. } => {
                if let Some(p) = pointer {
                    self.draw_snap_hints(painter, origin, self.cam.to_world(origin, p));
                }
                self.draw_edge_handles(painter, origin, pointer);
            }
            Drag::Segment { .. } => self.draw_edge_handles(painter, origin, pointer),
            _ => {
                // Survol en mode flèche : montrer l'élément de départ.
                if self.tool == Tool::Arrow
                    && let Some(sp) = pointer
                    && let Some(id) = self.board.node_at(self.cam.to_world(origin, sp))
                    && let Some(n) = self.board.node(id)
                {
                    let r = self.cam.rect_to_screen(origin, n.rect).expand(4.0);
                    painter.rect_stroke(r, CornerRadius::same(6), Stroke::new(2.0, ACCENT.gamma_multiply(0.6)), StrokeKind::Outside);
                }
                self.draw_pluses(painter, origin, pointer);
                self.draw_edge_handles(painter, origin, pointer);
            }
        }
    }

    // ------------------------------------------------------------ Poignées « + »

    /// Met à jour l'élément qui affiche ses « + ». On les garde visibles
    /// pendant que la souris va de l'élément vers un « + ».
    fn update_hover(&mut self, origin: Pos2, pointer: Option<Pos2>, space: bool) {
        let active = self.tool == Tool::Select
            && matches!(self.drag, Drag::None)
            && !self.is_editing()
            && self.pending.is_none()
            && !space;
        let Some(sp) = pointer.filter(|_| active) else {
            self.hover = None;
            return;
        };
        // Près des poignées d'une flèche sélectionnée, les « + » gêneraient.
        if self.edge_handles(origin).iter().any(|(_, c)| (*c - sp).length() < 28.0) {
            self.hover = None;
            return;
        }
        let w = self.cam.to_world(origin, sp);
        let accepts = |b: &Board, id: Id| b.node(id).is_some_and(|n| n.kind != Kind::Text);
        if let Some(id) = self.board.node_at(w).filter(|id| accepts(&self.board, *id)) {
            self.hover = Some(id);
            return;
        }
        let keep = self.hover.filter(|id| {
            self.board.node(*id).is_some_and(|n| {
                self.cam.rect_to_screen(origin, n.rect).expand(PLUS_OFFSET + PLUS_RADIUS + 8.0).contains(sp)
            })
        });
        self.hover = keep;
    }

    fn plus_targets(&self, origin: Pos2) -> Vec<(Id, Side, Pos2)> {
        let Some(id) = self.hover else { return Vec::new() };
        let Some(n) = self.board.node(id) else { return Vec::new() };
        let sr = self.cam.rect_to_screen(origin, n.rect);
        Side::ALL.iter().map(|s| (id, *s, s.anchor(sr) + s.normal() * PLUS_OFFSET)).collect()
    }

    fn plus_hit(&self, origin: Pos2, sp: Pos2) -> Option<(Id, Side)> {
        if self.tool != Tool::Select || self.is_editing() {
            return None;
        }
        self.plus_targets(origin)
            .into_iter()
            .find(|(_, _, c)| (*c - sp).length() <= PLUS_RADIUS + 4.0)
            .map(|(id, s, _)| (id, s))
    }

    /// Clic sur un « + » : élément suivant, relié, prêt à recevoir du texte.
    fn create_next(&mut self, id: Id, side: Side) {
        self.stop_editing();
        let before = self.board.clone();
        if let Some((new, _)) = self.board.spawn_next(id, side, SPAWN_GAP, DEFAULT_TEXT_COLOR) {
            self.selection = vec![new];
            self.selected_edge = None;
            self.hover = None;
            self.last_plus_click = self.now;
            if let Some(r) = self.board.node(new).map(|n| n.rect) {
                self.ensure_visible(r);
            }
            self.begin_edit(new, before);
        }
    }

    fn begin_plus_drag(&mut self, id: Id, side: Side) {
        self.stop_editing();
        if let Some(n) = self.board.node(id) {
            let start = side.anchor(n.rect);
            self.drag = Drag::Arrow { from: End::Node(id), start, cur: start, spawn: true };
            self.hover = None;
        }
    }

    /// Fin d'un glisser depuis un « + » : relie à l'élément visé,
    /// ou crée un élément là où on lâche.
    fn finish_plus_drag(&mut self, from: End, to: End, start: Pos2, cur: Pos2) {
        let End::Node(src) = from else { return };
        let before = self.board.clone();
        match to {
            End::Point(_) if (cur - start).length() < 30.0 => {}
            End::Node(_) | End::Pin { .. } | End::Edge { .. } => {
                let id = self.board.add_edge(from, to, DEFAULT_TEXT_COLOR, EdgeStyle::Elbow);
                self.history.push(before);
                self.changed();
                self.selection.clear();
                self.selected_edge = Some(id);
            }
            End::Point(_) => {
                let Some((kind, color, size)) = self.board.node(src).map(|n| (n.kind, n.color, n.rect.size())) else { return };
                let new = self.board.add_node(kind, Rect::from_center_size(cur, size), color);
                self.board.add_edge(from, End::Node(new), DEFAULT_TEXT_COLOR, EdgeStyle::Elbow);
                self.selection = vec![new];
                self.selected_edge = None;
                self.begin_edit(new, before);
            }
        }
    }

    /// Fait défiler la vue pour que `r` (monde) soit entièrement visible.
    fn ensure_visible(&mut self, r: Rect) {
        let view = Rect::from_min_size(Pos2::ZERO, self.canvas_size).shrink(40.0);
        let sr = self.cam.rect_to_screen(Pos2::ZERO, r);
        let shift = |lo: f32, hi: f32, vlo: f32, vhi: f32| {
            if lo < vlo || hi - lo > vhi - vlo {
                vlo - lo
            } else if hi > vhi {
                vhi - hi
            } else {
                0.0
            }
        };
        self.cam.offset += vec2(shift(sr.min.x, sr.max.x, view.min.x, view.max.x), shift(sr.min.y, sr.max.y, view.min.y, view.max.y));
    }

    /// Segments des flèches existantes, pour que les aperçus les évitent.
    fn occupied(&self) -> Vec<route::Occ> {
        route::occupancy(&self.routes.1, &self.board)
    }

    fn draw_pluses(&self, painter: &egui::Painter, origin: Pos2, pointer: Option<Pos2>) {
        for (id, side, c) in self.plus_targets(origin) {
            let hot = pointer.is_some_and(|p| (p - c).length() <= PLUS_RADIUS + 4.0);
            if hot && let Some(slot) = self.board.next_slot(id, side, SPAWN_GAP) {
                // Aperçu : l'élément et la flèche qui seraient créés.
                let kind = self.board.node(id).map_or(Kind::Rect, |n| n.kind);
                let ghost = self.cam.rect_to_screen(origin, slot);
                draw_ghost(painter, ghost, kind);
                let mut tmp = self.board.clone();
                let new = tmp.add_node(kind, slot, [0; 4]);
                let (from, to) = (End::Node(id), End::Node(new));
                if let Some(path) = route::route_edge(&tmp, from, to, EdgeStyle::Elbow, &[], Who::of(None, from, to), &self.routes.1, &self.occupied()) {
                    let pts: Vec<Pos2> = path.iter().map(|p| self.cam.to_screen(origin, *p)).collect();
                    draw_arrow(painter, &pts, Stroke::new(1.5, ACCENT.gamma_multiply(0.6)), 10.0, CORNER * self.cam.zoom);
                }
            }
            let (fill, ink) = if hot { (ACCENT, Color32::WHITE) } else { (Color32::WHITE, ACCENT) };
            painter.circle_filled(c + vec2(0.0, 1.0), PLUS_RADIUS, Color32::from_black_alpha(25));
            painter.circle(c, PLUS_RADIUS, fill, Stroke::new(1.5, ACCENT));
            let a = PLUS_RADIUS * 0.5;
            painter.line_segment([c - vec2(a, 0.0), c + vec2(a, 0.0)], Stroke::new(2.0, ink));
            painter.line_segment([c - vec2(0.0, a), c + vec2(0.0, a)], Stroke::new(2.0, ink));
        }
    }

    // ------------------------------------------------------------ Édition des flèches

    fn selected_route(&self) -> Option<(Id, &Vec<Pos2>)> {
        let id = self.selected_edge?;
        self.routes.1.get(&id).map(|p| (id, p))
    }

    /// Flèche la plus proche de `w` (monde), avec la position le long de son
    /// tracé. `exclude` écarte une flèche et toutes ses branches.
    fn edge_near(&self, w: Pos2, tol: f32, exclude: Option<Id>) -> Option<(Id, f32)> {
        self.board
            .edges
            .iter()
            .filter(|e| exclude.is_none_or(|x| !self.board.descends_from(e.id, x)))
            .filter_map(|e| {
                let path = self.routes.1.get(&e.id)?;
                let (t, _, d) = route::project(path, w);
                (d <= tol).then_some((e.id, t, d))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(id, t, _)| (id, t))
    }

    /// Où accrocher une extrémité posée en `w` : sur le bord d'une forme
    /// (point fixe), dans une forme (côté automatique), sur une autre flèche
    /// (embranchement) ou dans le vide.
    fn target_end(&self, w: Pos2, exclude: Option<Id>, other: End) -> End {
        let z = self.cam.zoom;
        let band = PIN_SNAP / z;
        if let Some(n) = self.board.nodes.iter().rev().find(|n| n.rect.expand(band).contains(w)) {
            let (side, t, dist) = route::nearest_side(n.rect, w);
            if dist <= band {
                let t = if (t - 0.5).abs() < 0.08 { 0.5 } else { t };
                return End::Pin { id: n.id, side, t };
            }
            if Some(n.id) != other.node_id() && n.contains(w) {
                return End::Node(n.id);
            }
        }
        if let Some((id, t)) = self.edge_near(w, 8.0 / z, exclude)
            && other.edge_id() != Some(id)
        {
            return End::Edge { id, t };
        }
        End::Point(w)
    }

    fn edge_handles(&self, origin: Pos2) -> Vec<(EdgeHandle, Pos2)> {
        if self.tool != Tool::Select || self.is_editing() {
            return Vec::new();
        }
        let Some((id, path)) = self.selected_route() else { return Vec::new() };
        let pts: Vec<Pos2> = path.iter().map(|p| self.cam.to_screen(origin, *p)).collect();
        let mut v = Vec::new();
        if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
            v.push((EdgeHandle::From, *first));
            v.push((EdgeHandle::To, *last));
        }
        if self.board.edge(id).is_some_and(|e| e.style == EdgeStyle::Elbow) {
            for k in 0..pts.len().saturating_sub(1) {
                let (a, b) = (pts[k], pts[k + 1]);
                if (b - a).length() >= 28.0 {
                    v.push((EdgeHandle::Segment(k), a + (b - a) / 2.0));
                }
            }
        }
        v
    }

    fn edge_handle_hit(&self, origin: Pos2, sp: Pos2) -> Option<EdgeHandle> {
        self.edge_handles(origin)
            .into_iter()
            .map(|(h, c)| (h, (c - sp).length()))
            .filter(|(_, d)| *d <= 9.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(h, _)| h)
    }

    fn begin_edge_handle_drag(&mut self, h: EdgeHandle, origin: Pos2, sp: Pos2) {
        self.stop_editing();
        let Some((id, path)) = self.selected_route() else { return };
        let path = path.clone();
        let before = self.board.clone();
        match h {
            EdgeHandle::From | EdgeHandle::To => {
                self.drag = Drag::EdgeEnd { before, edge: id, to_end: h == EdgeHandle::To };
            }
            EdgeHandle::Segment(k) => {
                // Dès qu'on touche au tracé, ses extrémités automatiques sont
                // figées là où elles sont, pour que le reste ne saute pas.
                let freeze = |b: &Board, end: End, at: Pos2| match end {
                    End::Node(nid) => b.node(nid).map_or(end, |n| {
                        let (side, t, _) = route::nearest_side(n.rect, at);
                        End::Pin { id: nid, side, t }
                    }),
                    other => other,
                };
                let Some(e) = self.board.edge(id) else { return };
                let (from, to) = (freeze(&self.board, e.from, path[0]), freeze(&self.board, e.to, *path.last().unwrap()));
                if let Some(e) = self.board.edge_mut(id) {
                    e.from = from;
                    e.to = to;
                    e.points = path[1..path.len() - 1].to_vec();
                }
                let horizontal = (path[k].y - path[k + 1].y).abs() < 0.5;
                let start = self.cam.to_world(origin, sp);
                self.drag = Drag::Segment { before, edge: id, base: path, k, horizontal, start };
            }
        }
    }

    fn draw_edge_handles(&self, painter: &egui::Painter, origin: Pos2, pointer: Option<Pos2>) {
        let path = self.selected_route().map(|(_, p)| p.clone());
        for (h, c) in self.edge_handles(origin) {
            let hot = pointer.is_some_and(|p| (p - c).length() <= 9.0)
                || matches!((&self.drag, h), (Drag::Segment { k, .. }, EdgeHandle::Segment(j)) if *k == j);
            let fill = if hot { ACCENT } else { Color32::WHITE };
            match h {
                EdgeHandle::From | EdgeHandle::To => {
                    painter.circle(c, 6.0, fill, Stroke::new(2.0, ACCENT));
                }
                EdgeHandle::Segment(k) => {
                    let horizontal = path.as_ref().is_some_and(|p| p.get(k + 1).is_some_and(|b| (p[k].y - b.y).abs() < 0.5));
                    let size = if horizontal { vec2(16.0, 6.0) } else { vec2(6.0, 16.0) };
                    let r = Rect::from_center_size(c, size);
                    painter.rect_filled(r, CornerRadius::same(3), fill);
                    painter.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.5, ACCENT), StrokeKind::Middle);
                }
            }
        }
    }

    /// Pendant qu'on accroche une flèche : les milieux des côtés de la forme
    /// survolée, là où l'extrémité se fixe par aimantation.
    fn draw_snap_hints(&self, painter: &egui::Painter, origin: Pos2, w: Pos2) {
        let band = PIN_SNAP / self.cam.zoom;
        let Some(n) = self.board.nodes.iter().rev().find(|n| n.rect.expand(band).contains(w)) else { return };
        for s in Side::ALL {
            let c = self.cam.to_screen(origin, s.anchor(n.rect));
            painter.circle(c, 4.0, Color32::WHITE, Stroke::new(1.5, ACCENT.gamma_multiply(0.8)));
        }
    }

    fn label_editor(&mut self, ui: &mut Ui, origin: Pos2) {
        let Some(id) = self.editing_label else { return };
        let Some(path) = self.routes.1.get(&id).cloned() else {
            self.editing_label = None;
            return;
        };
        let at = self.cam.to_screen(origin, route::point_at(&path, 0.5));
        let size = self.label_size();
        let Some(e) = self.board.edge_mut(id) else { return };
        let text_w = ui.painter().layout_no_wrap(e.label.clone(), FontId::proportional(size), TEXT_DARK).size().x;
        let rect = Rect::from_center_size(at, vec2(text_w.max(size * 4.0) + size, size * 1.5));
        ui.painter().rect_filled(rect, CornerRadius::same(4), CANVAS_BG);
        ui.painter().rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.5, ACCENT), StrokeKind::Outside);
        let edit = TextEdit::singleline(&mut e.label)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .background_color(Color32::TRANSPARENT)
            .font(FontId::proportional(size))
            .text_color(TEXT_DARK)
            .align(egui::Align2::CENTER_CENTER)
            .desired_width(rect.width());
        let r = ui.put(rect, edit);
        if self.focus_label {
            r.request_focus();
            self.focus_label = false;
        } else if r.lost_focus() {
            self.stop_label_edit();
        }
        if r.changed() {
            self.changed();
        }
    }

    fn text_editor(&mut self, ui: &mut Ui, origin: Pos2) {
        let Some(id) = self.editing else { return };
        let Some(n) = self.board.node(id) else {
            self.editing = None;
            return;
        };
        let kind = n.kind;
        let color = Self::text_color(n);
        let inner = self.cam.rect_to_screen(origin, n.rect).shrink(self.padding(kind));
        let size = self.font_size(kind);
        let align = if matches!(kind, Kind::Rect | Kind::Ellipse) { egui::Align2::CENTER_TOP } else { egui::Align2::LEFT_TOP };
        let node = self.board.node_mut(id).expect("vérifié ci-dessus");
        let edit = TextEdit::multiline(&mut node.text)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .background_color(Color32::TRANSPARENT)
            .font(FontId::proportional(size))
            .text_color(color)
            .align(align)
            .desired_width(inner.width())
            .desired_rows(1)
            .lock_focus(true);
        let r = ui.put(inner, edit);
        if self.focus_editor {
            r.request_focus();
            self.focus_editor = false;
        } else if r.lost_focus() {
            self.stop_editing();
        }
        if r.changed() {
            self.changed();
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let t = format!("{}{} — Tableau", if self.dirty { "• " } else { "" }, self.file_name());
        if t != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(t.clone()));
            self.title = t;
        }
    }

    fn autosave(&mut self, ctx: &egui::Context) {
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing {
            self.stop_editing();
            self.write_session();
            return;
        }
        if self.session_dirty && self.drag_idle() {
            if self.now - self.last_session_write > 3.0 {
                self.write_session();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(3.1));
            }
        }
    }

    fn drag_idle(&self) -> bool {
        matches!(self.drag, Drag::None)
    }
}

/// Adoucit les coudes d'une ligne brisée (arcs de rayon `radius`).
fn rounded(pts: &[Pos2], radius: f32) -> Vec<Pos2> {
    if pts.len() < 3 || radius < 0.5 {
        return pts.to_vec();
    }
    let mut out = vec![pts[0]];
    for w in pts.windows(3) {
        let (a, v, b) = (w[0], w[1], w[2]);
        let (din, dout) = (v - a, b - v);
        let r = radius.min(din.length() / 2.0).min(dout.length() / 2.0);
        if r < 0.5 {
            out.push(v);
            continue;
        }
        let p0 = v - din.normalized() * r;
        let p2 = v + dout.normalized() * r;
        for i in 0..=6 {
            let t = i as f32 / 6.0;
            let u = 1.0 - t;
            out.push((p0.to_vec2() * u * u + v.to_vec2() * 2.0 * u * t + p2.to_vec2() * t * t).to_pos2());
        }
    }
    out.push(*pts.last().unwrap());
    out
}

/// Ligne brisée terminée par une pointe ouverte (chevron).
fn draw_arrow(painter: &egui::Painter, pts: &[Pos2], stroke: Stroke, head: f32, radius: f32) {
    if pts.len() < 2 {
        return;
    }
    let (a, b) = (pts[pts.len() - 2], pts[pts.len() - 1]);
    let d = b - a;
    if d.length() < 0.5 {
        return;
    }
    let dir = d.normalized();
    let head = head.min(d.length() * 0.8).max(4.0);
    painter.add(Shape::line(rounded(pts, radius), stroke));
    let rot = |v: Vec2, ang: f32| vec2(v.x * ang.cos() - v.y * ang.sin(), v.x * ang.sin() + v.y * ang.cos());
    let back = -dir * head;
    let chevron = vec![b + rot(back, 0.7), b, b + rot(back, -0.7)];
    painter.add(Shape::line(chevron, stroke));
    // Bouts arrondis du chevron.
    for p in [b + rot(back, 0.7), b + rot(back, -0.7), b] {
        painter.circle_filled(p, stroke.width / 2.0, stroke.color);
    }
}

/// Silhouette en pointillés d'un élément à venir.
fn draw_ghost(painter: &egui::Painter, r: Rect, kind: Kind) {
    painter.rect_filled(r, CornerRadius::same(4), ACCENT.gamma_multiply(0.06));
    let stroke = Stroke::new(1.5, ACCENT.gamma_multiply(0.7));
    if kind == Kind::Ellipse {
        painter.add(Shape::ellipse_stroke(r.center(), r.size() / 2.0, stroke));
    } else {
        let c = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        painter.extend(Shape::dashed_line(&c, stroke, 6.0, 4.0));
    }
}

impl eframe::App for TableauApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.now = ctx.input(|i| i.time);
        self.shortcuts(&ctx);
        egui::Panel::top("outils").show(ui, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(2.0);
        });
        egui::Panel::bottom("etat").show(ui, |ui| self.status_bar(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.canvas(ui));
        self.confirm_dialog(&ctx);
        self.update_title(&ctx);
        self.autosave(&ctx);
    }

    /// Fermeture de l'app (y compris Cmd+Q) : on fige la session.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop_editing();
        self.write_session();
    }
}
