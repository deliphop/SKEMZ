//! Interface : barre d'outils, canvas infini, interactions souris/clavier.

use crate::board::{self, Board, Camera, EdgeStyle, End, FONT_SIZES, History, Id, Kind, TextAlign, TextStyle};
use crate::export::{self, CORNER, Orientation, Paper};
use crate::files;
use crate::fonts::FontChoice;
use crate::images;
use crate::layout::{self, AlignOp, Axis, Guide};
use crate::lists::{self, ListKind};
use crate::route::{self, Side, Who};
use crate::table;
use crate::text::{self, TEXT_DARK, c32, darker, fade, is_dark};

#[path = "library_panel.rs"]
mod library_panel;
#[path = "table_ui.rs"]
mod table_ui;
#[path = "fiche_ui.rs"]
mod fiche_ui;
#[path = "layer_ui.rs"]
mod layer_ui;
#[path = "disk_ui.rs"]
mod disk_ui;
use egui::{
    Align, Color32, CornerRadius, CursorIcon, Event, FontId, Key, Modifiers, PointerButton, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, Vec2, pos2, vec2,
};
use egui::text::{CCursor, CCursorRange, LayoutJob};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

// ---------------------------------------------------------------- Couleurs

pub(crate) const PALETTE: [(&str, [u8; 4]); 8] = [
    ("Jaune", [255, 226, 110, 255]),
    ("Orange", [255, 190, 120, 255]),
    ("Rose", [255, 170, 190, 255]),
    ("Violet", [205, 175, 255, 255]),
    ("Bleu", [150, 200, 255, 255]),
    ("Vert", [160, 225, 150, 255]),
    ("Gris", [205, 205, 205, 255]),
    ("Noir", [40, 40, 40, 255]),
];
const ACCENT: Color32 = Color32::from_rgb(40, 120, 245);
const CANVAS_BG: Color32 = Color32::from_rgb(244, 244, 241);
const GRID_DOT: Color32 = Color32::from_rgb(205, 205, 200);
/// Nom de la touche "commande" affiché dans l'interface.
const CMD: &str = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
pub(crate) const DEFAULT_TEXT_COLOR: [u8; 4] = [40, 40, 40, 255];
/// Poignées « + » : distance au bord et rayon, en pixels écran.
const PLUS_OFFSET: f32 = 26.0;
const PLUS_RADIUS: f32 = 10.0;
/// Écart entre un élément et celui créé par « + », en unités monde.
const SPAWN_GAP: f32 = 100.0;
/// Distance (pixels écran) sous laquelle une extrémité se fixe sur un bord.
const PIN_SNAP: f32 = 16.0;
/// Distance de capture des repères, en pixels écran.
const SNAP_PX: f32 = 6.0;
/// Couleur des repères d'alignement.
const GUIDE: Color32 = Color32::from_rgb(242, 48, 138);
/// Plus grand côté d'une image à l'import, en unités du tableau.
const IMAGE_MAX: f32 = 400.0;
/// Largeur minimale d'un tableau redimensionné.
const MIN_TABLE_W: f32 = 80.0;

/// Modification de mise en forme demandée par la barre ou un raccourci.
#[derive(Clone, Copy)]
enum StyleOp {
    Font(FontChoice),
    Size(f32),
    Bold(bool),
    Italic(bool),
    Underline(bool),
    Strike(bool),
    Align(TextAlign),
    /// Alignement par défaut du type (tableau : selon le contenu).
    AutoAlign,
}

impl StyleOp {
    fn apply(self, s: &mut TextStyle) {
        match self {
            StyleOp::Font(f) => s.font = f,
            StyleOp::Size(v) => s.size = Some(v),
            StyleOp::Bold(v) => s.bold = v,
            StyleOp::Italic(v) => s.italic = v,
            StyleOp::Underline(v) => s.underline = v,
            StyleOp::Strike(v) => s.strike = v,
            StyleOp::Align(a) => s.align = Some(a),
            StyleOp::AutoAlign => s.align = None,
        }
    }
}

fn edit_id(node: Id) -> egui::Id {
    egui::Id::unique(("editeur", node))
}

// ---------------------------------------------------------------- État

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Select,
    Sticky,
    Rect,
    Ellipse,
    Text,
    Table,
    Arrow,
}

impl Tool {
    const ALL: [(Tool, &'static str, &'static str, Key); 7] = [
        (Tool::Select, "Sélection", "V", Key::V),
        (Tool::Sticky, "Post-it", "S", Key::S),
        (Tool::Rect, "Rectangle", "R", Key::R),
        (Tool::Ellipse, "Ellipse", "O", Key::O),
        (Tool::Text, "Texte", "T", Key::T),
        (Tool::Table, "Tableau", "G", Key::G),
        (Tool::Arrow, "Flèche", "A", Key::A),
    ];

    fn kind(self) -> Option<Kind> {
        match self {
            Tool::Sticky => Some(Kind::Sticky),
            Tool::Rect => Some(Kind::Rect),
            Tool::Ellipse => Some(Kind::Ellipse),
            Tool::Text => Some(Kind::Text),
            Tool::Table => Some(Kind::Table),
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
    /// Largeur d'une colonne de tableau.
    ColResize { before: Board, id: Id, col: usize, start: Pos2, orig_w: f32 },
}

/// Poignées d'une flèche sélectionnée.
#[derive(Clone, Copy, PartialEq)]
enum EdgeHandle {
    From,
    To,
    Segment(usize),
}

#[derive(Clone)]
enum Pending {
    New,
    Open,
    /// Fichier envoyé par le système (Finder, « Ouvrir avec »).
    OpenPath(PathBuf),
}

pub struct SkemzApp {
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
    /// Images prêtes pour l'écran, par (clé, résolution).
    textures: HashMap<(String, u32), egui::TextureHandle>,
    broken_images: HashSet<String>,
    mods: Modifiers,
    export_opts: export::Options,
    export_open: bool,
    files_hovered: bool,
    last_ctx: egui::Context,
    /// Repères affichés pendant un déplacement ou un redimensionnement.
    guides: Vec<Guide>,
    lib: library_panel::LibraryState,
    /// Case de tableau en cours d'édition (tableau, ligne, colonne).
    cell: Option<(Id, usize, usize)>,
    focus_cell: bool,
    /// Dernière case active d'un tableau (pour ajouter ou supprimer une ligne).
    table_cursor: Option<(Id, usize, usize)>,
    /// Empreinte du fichier courant sur le disque (voir disk_ui).
    disk_stamp: disk_ui::Stamp,
    last_disk_check: f64,
    reload_prompt: bool,
    fiche_edit: Option<fiche_ui::FicheEdit>,
    /// Pointes et pointillés des prochains liens : les derniers choisis.
    new_heads: board::Heads,
    new_dashed: bool,
}

impl SkemzApp {
    pub fn new(cc: &eframe::CreationContext<'_>, open: Option<PathBuf>) -> Self {
        cc.egui_ctx.set_theme(egui::Theme::Light);
        crate::ouverture::set_context(&cc.egui_ctx);
        crate::fonts::install(&cc.egui_ctx);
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
            textures: HashMap::new(),
            broken_images: HashSet::new(),
            mods: Modifiers::NONE,
            export_opts: export::Options::default(),
            export_open: false,
            files_hovered: false,
            last_ctx: cc.egui_ctx.clone(),
            guides: Vec::new(),
            lib: library_panel::LibraryState::new(),
            cell: None,
            focus_cell: false,
            table_cursor: None,
            disk_stamp: None,
            last_disk_check: f64::NEG_INFINITY,
            reload_prompt: false,
            fiche_edit: None,
            new_heads: board::Heads::End,
            new_dashed: false,
        };
        match open {
            Some(p) => app.open_path(p),
            None => {
                if let Some(s) = files::load_session() {
                    app.board = s.board;
                    app.path = s.path;
                    app.dirty = s.dirty;
                    app.status = "Session précédente restaurée".into();
                    // Rien de non enregistré : le fichier sur le disque fait foi
                    // (un agent a pu le modifier pendant que l'app était fermée).
                    if !app.dirty
                        && let Some(b) = app.path.as_deref().and_then(|p| files::load(p).ok())
                    {
                        app.board = b;
                    }
                    app.remember_disk();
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
        if kind == Kind::Table {
            return self.create_table(rect);
        }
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
        if self.board.node(id).is_some_and(|n| n.kind == Kind::Table) {
            let (r, c) = self.table_cursor.filter(|t| t.0 == id).map(|t| (t.1, t.2)).unwrap_or((0, 0));
            self.start_cell_edit(id, r, c);
            return;
        }
        if !self.board.node(id).is_some_and(|n| n.kind.has_text()) {
            return;
        }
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
        self.editing.is_some() || self.editing_label.is_some() || self.cell.is_some()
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
        let cell = self.cell.take().map(|c| c.0);
        let Some(id) = self.editing.take().or(cell) else { return };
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
        // Un tableau part en texte tabulé : il se colle tel quel dans un tableur.
        let text = sub
            .nodes
            .iter()
            .map(|n| n.table.as_ref().map(|t| t.to_tsv()).unwrap_or_else(|| n.text.clone()))
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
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
        } else if table::looks_tabular(text) {
            self.paste_table(text);
            self.selected_edge = None;
            return;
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
        if self.dialogs_missing() {
            return;
        }
        if let Some(p) = files::pick_save(self.path.as_deref()) {
            self.write_to(p);
        }
    }

    fn write_to(&mut self, p: PathBuf) {
        match files::write_atomic(&p, &self.board.to_json()) {
            Ok(()) => {
                self.status = format!("Enregistré : {}", file_label(&p));
                self.path = Some(p);
                self.dirty = false;
                self.remember_disk();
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
            Pending::OpenPath(p) => self.open_path(p),
            Pending::Open => {
                if self.dialogs_missing() {
                    return;
                }
                if let Some(p) = files::pick_open() {
                    self.open_path(p);
                }
            }
        }
    }

    fn open_path(&mut self, p: PathBuf) {
        match files::load(&p) {
            Ok(b) => {
                self.status = format!("Ouvert : {}", file_label(&p));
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
        self.remember_disk();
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
        if self.pending.is_some() || self.export_open || self.fiche_edit.is_some() {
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
        let (bold, italic, underline, export, import) = ctx.input_mut(|i| {
            (
                i.consume_key(cmd, Key::B),
                i.consume_key(cmd, Key::I),
                i.consume_key(cmd, Key::U),
                i.consume_key(cmd, Key::E),
                i.consume_key(cmd_shift, Key::K),
            )
        });
        if ctx.input_mut(|i| i.consume_key(cmd, Key::L)) {
            self.lib.open = !self.lib.open;
        }
        // Ordre des calques : Cmd+] / Cmd+[ (avec Maj : tout devant / tout derrière).
        let order = ctx.input_mut(|i| {
            if i.consume_key(cmd_shift, Key::CloseBracket) || i.consume_key(cmd_shift, Key::CloseCurlyBracket) {
                Some(board::Order::Front)
            } else if i.consume_key(cmd_shift, Key::OpenBracket) || i.consume_key(cmd_shift, Key::OpenCurlyBracket) {
                Some(board::Order::Back)
            } else if i.consume_key(cmd, Key::CloseBracket) {
                Some(board::Order::Forward)
            } else if i.consume_key(cmd, Key::OpenBracket) {
                Some(board::Order::Backward)
            } else {
                None
            }
        });
        if let Some(o) = order {
            self.reorder_selection(o);
        }
        if bold || italic || underline {
            let targets = self.format_targets();
            if let Some(first) = targets.first().and_then(|id| self.board.node(*id)) {
                let s = &first.style;
                let op = if bold {
                    StyleOp::Bold(!s.bold)
                } else if italic {
                    StyleOp::Italic(!s.italic)
                } else {
                    StyleOp::Underline(!s.underline)
                };
                self.apply_style(&targets, op);
            }
        }
        if export {
            self.stop_editing();
            self.export_open = true;
        }
        if import {
            self.stop_editing();
            self.import_dialog();
        }
        if self.is_editing() || (self.lib.open && self.lib.typing) || self.lib.dialog.is_some() {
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
            ui.separator();
            if ui.selectable_label(self.lib.open, "Bibliothèque").on_hover_text(format!("Équipements à glisser sur le schéma ({CMD}+L)")).clicked() {
                self.lib.open = !self.lib.open;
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
            ui.separator();
            if ui.add(egui::Button::new("Importer une image…").shortcut_text(format!("Maj+{CMD}+K"))).clicked() {
                self.stop_editing();
                self.import_dialog();
            }
            if ui.add(egui::Button::new("Exporter en PDF…").shortcut_text(format!("{CMD}+E"))).clicked() {
                self.stop_editing();
                self.export_open = true;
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
                ui.add(egui::Label::new(&self.status).truncate());
            }
            // L'aide n'apparaît que si elle tient sans chevaucher le message.
            let hint = format!("Double-clic : éditer · Espace+glisser : déplacer la vue · {CMD}+molette ou pincer : zoom");
            let width = ui.painter().layout_no_wrap(hint.clone(), FontId::proportional(ui.style().text_styles[&egui::TextStyle::Body].size), Color32::GRAY).size().x;
            if ui.available_width() > width + 24.0 {
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.weak(hint);
                });
            }
        });
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending.clone() else { return };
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
        self.mods = ui.input(|i| i.modifiers);

        // --- Fichiers glissés depuis le Finder
        let (dropped, hovering): (Vec<PathBuf>, bool) =
            ui.input(|i| (i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect(), !i.raw.hovered_files.is_empty()));
        self.files_hovered = hovering;
        if !dropped.is_empty() {
            let at = pointer.map(|p| to_world(self, p)).unwrap_or_else(|| to_world(self, area.center()));
            self.import_images(dropped, at);
        }
        self.handle_library_drop(&resp, origin, &painter);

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
            } else if self.col_border_hit(to_world(self, sp)).is_some() || matches!(self.drag, Drag::ColResize { .. }) {
                CursorIcon::ResizeHorizontal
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
        self.prepare_textures(ui.ctx(), origin, area);
        let painter = painter.with_clip_rect(area);
        painter.rect_filled(area, CornerRadius::ZERO, CANVAS_BG);
        self.draw_grid(&painter, area);
        self.draw_edges(&painter, origin);
        let grow = self.draw_nodes(&painter, origin);
        self.draw_overlays(&painter, origin, pointer);
        let rows = self.measure_tables(&painter);
        self.apply_table_rows(rows);

        // Les blocs de texte prennent la hauteur de leur texte.
        if matches!(self.drag, Drag::None) {
            for (id, h) in grow {
                if let Some(n) = self.board.node_mut(id) {
                    n.rect.max.y = n.rect.min.y + h;
                }
            }
        }
        if self.files_hovered {
            painter.rect_filled(area.shrink(8.0), CornerRadius::same(12), ACCENT.gamma_multiply(0.08));
            painter.rect_stroke(area.shrink(8.0), CornerRadius::same(12), Stroke::new(2.0, ACCENT), StrokeKind::Inside);
            painter.text(area.center(), egui::Align2::CENTER_CENTER, "Déposer l'image ici (PNG, JPEG, SVG)", FontId::proportional(18.0), ACCENT);
        }

        self.text_editor(ui, origin);
        self.cell_editor(ui, origin);
        self.label_editor(ui, origin);
    }

    fn handle_rect(&self, origin: Pos2) -> Option<(Id, Rect)> {
        if self.selection.len() != 1 || self.editing.is_some() || self.cell.is_some() {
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
        if let Some(e) = self.editing.or(self.cell.map(|c| c.0))
            && self.board.node(e).is_some_and(|n| n.contains(w))
        {
            return;
        }
        let resize = self.handle_hit(origin, sp);
        let border = if resize.is_none() && self.tool == Tool::Select { self.col_border_hit(w) } else { None };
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
                } else if let Some((id, col)) = border {
                    let orig_w = self.board.node(id).and_then(|n| n.table.as_ref()).map(|t| t.cols[col]).unwrap_or(0.0);
                    self.drag = Drag::ColResize { before: self.board.clone(), id, col, start: w, orig_w };
                } else if let Some(id) = self.board.node_at(w) {
                    if !self.selection.contains(&id) {
                        if shift {
                            self.selection.push(id);
                        } else {
                            self.selection = vec![id];
                        }
                    }
                    self.selected_edge = None;
                    // L'ordre des calques ne change pas en déplaçant : une zone
                    // de fond reste derrière (Cmd+] / Cmd+[ pour le changer).
                    let before = self.board.clone();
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
                let mut d = w - *start;
                let origins = origins.clone();
                // Repères : le groupe déplacé se cale sur les autres blocs
                // (Cmd maintenu : déplacement libre).
                self.guides.clear();
                if !self.mods.command {
                    let moving = origins.iter().map(|(_, r)| r.translate(d)).reduce(Rect::union);
                    if let Some(m) = moving {
                        let ids: Vec<Id> = origins.iter().map(|(id, _)| *id).collect();
                        let snap = layout::snap_move(m, &self.others(&ids, m), SNAP_PX / self.cam.zoom);
                        d += snap.offset;
                        self.guides = snap.guides;
                    }
                }
                for (id, r) in origins {
                    if let Some(n) = self.board.node_mut(id) {
                        n.rect = r.translate(d);
                    }
                }
            }
            Drag::ColResize { id, col, start, orig_w, .. } => {
                let (id, col, w) = (*id, *col, *orig_w + (w.x - start.x));
                self.set_col_width(id, col, w);
            }
            Drag::Resize { before, id, orig, start } => {
                let (id, orig, start) = (*id, *orig, *start);
                // Un tableau s'élargit en élargissant ses colonnes ; sa hauteur suit le contenu.
                if let Some(cols) = before.node(id).and_then(|n| n.table.as_ref()).map(|t| t.cols.clone()) {
                    let new_w = (orig.width() + w.x - start.x).max(MIN_TABLE_W);
                    self.resize_table(id, &cols, orig, new_w);
                    return;
                }
                let mut max = (orig.max + (w - start)).max(orig.min + vec2(24.0, 24.0));
                // Une image garde ses proportions (Maj pour les libérer).
                if self.board.node(id).is_some_and(|n| n.kind == Kind::Image) && !self.mods.shift {
                    let size = max - orig.min;
                    let k = (size.x / orig.width().max(1.0)).max(size.y / orig.height().max(1.0));
                    let k = k.max(24.0 / orig.width().min(orig.height()).max(1.0));
                    max = orig.min + orig.size() * k;
                    self.guides.clear();
                } else if !self.mods.command {
                    let r = Rect::from_min_max(orig.min, max);
                    let snap = layout::snap_resize(r, &self.others(&[id], r), SNAP_PX / self.cam.zoom);
                    max = (max + snap.offset).max(orig.min + vec2(24.0, 24.0));
                    self.guides = snap.guides;
                } else {
                    self.guides.clear();
                }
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
        self.guides.clear();
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::EdgeEnd { before, .. } | Drag::Segment { before, .. } | Drag::ColResize { before, .. } => {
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
                    let id = self.add_link(from, to, color);
                    self.selection.clear();
                    self.selected_edge = Some(id);
                    self.tool = Tool::Select;
                }
            }
            Drag::None | Drag::Pan | Drag::Marquee { .. } => {}
        }
    }

    fn click(&mut self, w: Pos2, shift: bool) {
        // Édition d'une case : un clic dans le même tableau change de case.
        if let Some((id, _, _)) = self.cell {
            if let Some((r, c)) = self.cell_at(id, w) {
                self.cell = Some((id, r, c));
                self.focus_cell = true;
                self.table_cursor = Some((id, r, c));
                return;
            }
            self.stop_editing();
        }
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
                    if let Some((r, c)) = self.cell_at(id, w) {
                        self.table_cursor = Some((id, r, c));
                    }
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
        if let Some(id) = self.board.node_at(w)
            && let Some((r, c)) = self.cell_at(id, w)
        {
            if self.cell != Some((id, r, c)) {
                self.start_cell_edit(id, r, c);
            }
            return;
        }
        if let Some(id) = self.board.node_at(w) {
            // Un objet (image) : sa fiche.
            if self.board.node(id).is_some_and(|n| n.kind == Kind::Image) {
                self.open_fiche(fiche_ui::FicheTarget::Node(id));
                return;
            }
            if !self.board.node(id).is_some_and(|n| n.kind.has_text()) {
                return;
            }
            if self.editing != Some(id) {
                self.start_editing(id);
            }
        } else if let Some((e, _)) = self.edge_near(w, 8.0 / self.cam.zoom, None) {
            self.open_fiche(fiche_ui::FicheTarget::Edge(e));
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

    /// Dessine les éléments ; renvoie les blocs de texte dont la hauteur change.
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
                    let a = n.opacity.fill;
                    painter.rect_filled(sr.translate(vec2(2.0, 4.0) * z), CornerRadius::same(3), fade(Color32::from_black_alpha(28), a));
                    painter.rect_filled(sr, CornerRadius::same(3), fade(c32(n.color), a));
                }
                Kind::Rect => {
                    let mut fill = n.color;
                    fill[3] = 90;
                    let line = Stroke::new((2.0 * z).max(1.0), fade(darker(n.color), n.opacity.stroke));
                    painter.rect_filled(sr, CornerRadius::same(6), fade(c32(fill), n.opacity.fill));
                    painter.rect_stroke(sr, CornerRadius::same(6), line, StrokeKind::Inside);
                }
                Kind::Ellipse => {
                    let mut fill = n.color;
                    fill[3] = 90;
                    let line = Stroke::new((2.0 * z).max(1.0), fade(darker(n.color), n.opacity.stroke));
                    painter.add(Shape::ellipse_filled(sr.center(), sr.size() / 2.0, fade(c32(fill), n.opacity.fill)));
                    painter.add(Shape::ellipse_stroke(sr.center(), sr.size() / 2.0, line));
                }
                Kind::Image => self.draw_image(painter, n, sr),
                Kind::Table => self.draw_table(painter, n, sr),
                Kind::Text => {}
            }
            self.draw_fiche_lines(painter, origin, n);
            if !n.kind.has_text() {
                continue;
            }
            if self.editing == Some(n.id) || n.text.is_empty() {
                if n.kind == Kind::Text && self.editing != Some(n.id) {
                    painter.rect_stroke(sr, CornerRadius::ZERO, Stroke::new(1.0, Color32::from_gray(170)), StrokeKind::Inside);
                }
                continue;
            }
            let inner = text::inner(n, sr, z);
            let g = painter.layout_job(text::job(n, &n.text, z, inner.width()));
            let pos = text::galley_pos(n, inner, g.size());
            if n.kind == Kind::Text {
                let needed = g.size().y / z + 2.0 * n.padding();
                if (needed - n.rect.height()).abs() > 0.5 {
                    grow.push((n.id, needed));
                }
            }
            painter.with_clip_rect(sr.intersect(visible)).galley(pos, g, TEXT_DARK);
        }
        grow
    }

    // ------------------------------------------------------------ Images

    /// Résolution de texture voulue pour une image affichée dans `sr`.
    /// 0 = image matricielle (une seule texture, à sa taille).
    fn image_bucket(&self, key: &str, sr: Rect, ppp: f32) -> u32 {
        match self.board.assets.get(key) {
            Some(a) if images::is_vector(a) => {
                let px = (sr.width().max(sr.height()) * ppp).max(1.0) as u32;
                px.next_power_of_two().clamp(128, images::MAX_TEXTURE_PX)
            }
            _ => 0,
        }
    }

    /// Prépare les textures des images visibles (avant le dessin).
    fn prepare_textures(&mut self, ctx: &egui::Context, origin: Pos2, area: Rect) {
        let ppp = ctx.pixels_per_point();
        let mut wanted = Vec::new();
        for n in &self.board.nodes {
            let Some(key) = &n.image else { continue };
            let sr = self.cam.rect_to_screen(origin, n.rect);
            if !sr.intersects(area) || self.broken_images.contains(key) {
                continue;
            }
            let bucket = self.image_bucket(key, sr, ppp);
            if !self.textures.contains_key(&(key.clone(), bucket)) {
                wanted.push((key.clone(), bucket));
            }
        }
        for (key, bucket) in wanted {
            let Some(asset) = self.board.assets.get(&key) else {
                self.broken_images.insert(key);
                continue;
            };
            let px = if bucket == 0 { images::MAX_TEXTURE_PX } else { bucket };
            match images::rasterize(asset, px) {
                Ok(img) => {
                    // Une seule résolution gardée par image vectorielle.
                    self.textures.retain(|(k, _), _| *k != key);
                    let tex = ctx.load_texture(format!("image-{key}-{bucket}"), img, egui::TextureOptions::LINEAR);
                    self.textures.insert((key, bucket), tex);
                }
                Err(e) => {
                    self.status = e;
                    self.broken_images.insert(key);
                }
            }
        }
    }

    fn draw_image(&self, painter: &egui::Painter, n: &board::Node, sr: Rect) {
        let ppp = painter.ctx().pixels_per_point();
        let tex = n.image.as_ref().and_then(|k| self.textures.get(&(k.clone(), self.image_bucket(k, sr, ppp))));
        match tex {
            Some(t) => {
                painter.image(t.id(), sr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), fade(Color32::WHITE, n.opacity.fill));
            }
            None => {
                painter.rect_filled(sr, CornerRadius::same(4), Color32::from_gray(228));
                painter.rect_stroke(sr, CornerRadius::same(4), Stroke::new(1.0, Color32::from_gray(170)), StrokeKind::Inside);
                painter.text(sr.center(), egui::Align2::CENTER_CENTER, "Image manquante", FontId::proportional(13.0), Color32::from_gray(110));
            }
        }
    }

    /// Sous Linux sans portail ni zenity, aucun dialogue ne peut s'ouvrir :
    /// on le dit plutôt que de ne rien faire.
    fn dialogs_missing(&mut self) -> bool {
        if files::dialogs_available() {
            return false;
        }
        self.status = "Aucune boîte de dialogue disponible : installer le paquet « zenity » (ou xdg-desktop-portal).".into();
        true
    }

    fn import_dialog(&mut self) {
        if self.dialogs_missing() {
            return;
        }
        if let Some(p) = files::pick_image() {
            let at = self.cam.to_world(Pos2::ZERO, (self.canvas_size / 2.0).to_pos2());
            self.import_images(vec![p], at);
        }
    }

    /// Importe des images autour de `at` (monde). Une seule étape d'annulation.
    fn import_images(&mut self, paths: Vec<PathBuf>, at: Pos2) {
        self.import_images_sized(paths, at, IMAGE_MAX);
    }

    /// Importe des images autour de `at`, ramenées à `max` unités au plus.
    fn import_images_sized(&mut self, paths: Vec<PathBuf>, at: Pos2, max: f32) {
        self.stop_editing();
        let before = self.board.clone();
        let mut added = Vec::new();
        let mut errors = Vec::new();
        let mut center = at;
        for p in paths {
            if !images::has_image_extension(&p) {
                errors.push(format!("{} : seules les images PNG, JPEG et SVG sont acceptées", file_label(&p)));
                continue;
            }
            match images::import_file(&p) {
                Ok(im) => {
                    let key = self.board.add_asset(&im.bytes, im.mime);
                    self.broken_images.remove(&key);
                    let size = images::initial_size(im.size, max);
                    added.push(self.board.add_image(key, Rect::from_center_size(center, size)));
                    center += vec2(30.0, 30.0);
                }
                Err(e) => errors.push(format!("{} : {e}", file_label(&p))),
            }
        }
        if !added.is_empty() {
            self.history.push(before);
            self.changed();
            self.status = format!("{} image(s) importée(s)", added.len());
            self.selection = added;
            self.selected_edge = None;
            self.tool = Tool::Select;
        }
        if !errors.is_empty() {
            self.status = errors.join(" · ");
        }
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
            // Un embranchement n'a pas de pointe à son départ (le point de jonction).
            let heads = if e.heads == board::Heads::Both && e.from.edge_id().is_some() { board::Heads::End } else { e.heads };
            draw_link(painter, &pts, Stroke::new(width, c32(e.color)), 12.0 * z.max(0.5), CORNER * z, heads, e.dashed);
            // Point de jonction d'un embranchement.
            if e.from.edge_id().is_some() {
                painter.circle_filled(pts[0], (3.5 * z).max(2.5), c32(e.color));
            }
        }
        // Étiquettes par-dessus les lignes : un fond couleur canvas « coupe » la ligne.
        for e in &self.board.edges {
            let label = crate::fiche::edge_text(e);
            if label.is_empty() || self.editing_label == Some(e.id) {
                continue;
            }
            let Some(path) = self.routes.1.get(&e.id) else { continue };
            let at = self.cam.to_screen(origin, route::point_at(path, 0.5));
            let color = if is_dark(e.color) { c32(e.color) } else { darker(e.color) };
            let g = painter.layout_no_wrap(label, FontId::proportional(self.label_size()), color);
            let r = Rect::from_center_size(at, g.size());
            painter.rect_filled(r.expand2(vec2(6.0, 2.0) * z.max(0.5)), CornerRadius::same(3), CANVAS_BG);
            painter.galley(r.min, g, color);
        }
    }

    fn label_size(&self) -> f32 {
        ((export::LABEL_SIZE * self.cam.zoom * 2.0).round() / 2.0).clamp(1.0, 120.0)
    }

    fn draw_overlays(&self, painter: &egui::Painter, origin: Pos2, pointer: Option<Pos2>) {
        self.draw_guides(painter, origin);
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
                    && let Some((kind, size, ..)) = self.board.next_shape(*src, self.shape_color())
                {
                    // Aperçu de l'élément qui sera créé au lâcher.
                    let ghost = self.cam.rect_to_screen(origin, Rect::from_center_size(*cur, size));
                    draw_ghost(painter, ghost, kind);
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
                let mut r = self.cam.rect_to_screen(origin, n.rect).expand(PLUS_OFFSET + PLUS_RADIUS + 8.0);
                r.max.y += crate::fiche::lines_height(n) * self.cam.zoom;
                r.contains(sp)
            })
        });
        self.hover = keep;
    }

    fn plus_targets(&self, origin: Pos2) -> Vec<(Id, Side, Pos2)> {
        let Some(id) = self.hover else { return Vec::new() };
        let Some(n) = self.board.node(id) else { return Vec::new() };
        let sr = self.cam.rect_to_screen(origin, n.rect);
        // Le « + » du bas passe sous les lignes de la fiche.
        let below = crate::fiche::lines_height(n) * self.cam.zoom;
        Side::ALL
            .iter()
            .map(|s| {
                let extra = if *s == Side::Bottom { below } else { 0.0 };
                (id, *s, s.anchor(sr) + s.normal() * (PLUS_OFFSET + extra))
            })
            .collect()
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
        if let Some((new, _)) = self.board.spawn_next(id, side, SPAWN_GAP, DEFAULT_TEXT_COLOR, self.shape_color()) {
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

    /// Nouveau lien : mêmes pointes et pointillés que le dernier choisi, ou
    /// que sa flèche mère pour un embranchement (même signal).
    fn add_link(&mut self, from: End, to: End, color: [u8; 4]) -> Id {
        let (heads, dashed) = match from.edge_id().and_then(|p| self.board.edge(p)) {
            Some(parent) => (parent.heads, parent.dashed),
            None => (self.new_heads, self.new_dashed),
        };
        let id = self.board.add_edge(from, to, color, EdgeStyle::Elbow);
        if let Some(e) = self.board.edge_mut(id) {
            e.heads = heads;
            e.dashed = dashed;
        }
        id
    }

    /// Fin d'un glisser depuis un « + » : relie à l'élément visé,
    /// ou crée un élément là où on lâche.
    fn finish_plus_drag(&mut self, from: End, to: End, start: Pos2, cur: Pos2) {
        let End::Node(src) = from else { return };
        let before = self.board.clone();
        match to {
            End::Point(_) if (cur - start).length() < 30.0 => {}
            End::Node(_) | End::Pin { .. } | End::Edge { .. } => {
                let id = self.add_link(from, to, DEFAULT_TEXT_COLOR);
                self.history.push(before);
                self.changed();
                self.selection.clear();
                self.selected_edge = Some(id);
            }
            End::Point(_) => {
                let Some((kind, size, color, style)) = self.board.next_shape(src, self.shape_color()) else { return };
                let new = self.board.add_node(kind, Rect::from_center_size(cur, size), color);
                if let Some(n) = self.board.node_mut(new) {
                    n.style = style;
                }
                self.add_link(from, End::Node(new), DEFAULT_TEXT_COLOR);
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
    /// Couleur d'un rectangle créé depuis une image : la couleur choisie
    /// dans la barre, sauf le noir (texte illisible sur fond sombre).
    fn shape_color(&self) -> [u8; 4] {
        if is_dark(self.color) { PALETTE[0].1 } else { self.color }
    }

    fn occupied(&self) -> Vec<route::Occ> {
        route::occupancy(&self.routes.1, &self.board)
    }

    fn draw_pluses(&self, painter: &egui::Painter, origin: Pos2, pointer: Option<Pos2>) {
        for (id, side, c) in self.plus_targets(origin) {
            let hot = pointer.is_some_and(|p| (p - c).length() <= PLUS_RADIUS + 4.0);
            if hot
                && let Some((kind, size, ..)) = self.board.next_shape(id, self.shape_color())
                && let Some(slot) = self.board.next_slot(id, side, SPAWN_GAP, size)
            {
                // Aperçu : l'élément et la flèche qui seraient créés.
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
        let Some(n) = self.board.node(id).cloned() else {
            self.editing = None;
            return;
        };
        let z = self.cam.zoom;
        let eid = edit_id(id);
        let has_focus = ui.memory(|m| m.has_focus(eid));
        if has_focus && !self.focus_editor {
            self.list_keys(ui.ctx(), eid, id);
        }
        let Some(n) = self.board.node(id).cloned().or(Some(n)) else { return };
        let sr = self.cam.rect_to_screen(origin, n.rect);
        let inner = text::inner(&n, sr, z);
        // Même mise en page que l'affichage : rien ne bouge en entrant en édition.
        let g = ui.painter().layout_job(text::job(&n, &n.text, z, inner.width()));
        let pos = text::galley_pos(&n, inner, g.size());
        let rect = Rect::from_min_size(pos2(inner.min.x, pos.y), vec2(inner.width(), g.size().y.max(1.0)));
        let align = match n.align() {
            TextAlign::Left => egui::Align2::LEFT_TOP,
            TextAlign::Center => egui::Align2::CENTER_TOP,
            TextAlign::Right => egui::Align2::RIGHT_TOP,
        };
        let style_node = n.clone();
        let mut layouter = move |ui: &Ui, buf: &dyn egui::TextBuffer, wrap: f32| -> Arc<egui::Galley> {
            ui.fonts_mut(|f| f.layout_job(text::job(&style_node, buf.as_str(), z, wrap)))
        };
        let Some(node) = self.board.node_mut(id) else { return };
        let out = ui
            .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                TextEdit::multiline(&mut node.text)
                    .id(eid)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .background_color(Color32::TRANSPARENT)
                    .layouter(&mut layouter)
                    .align(align)
                    .desired_width(rect.width())
                    .desired_rows(1)
                    .lock_focus(true)
                    .show(ui)
            })
            .inner;
        let r = &out.response;
        if self.focus_editor {
            r.request_focus();
            self.focus_editor = false;
        } else if r.lost_focus() {
            let escape = ui.input(|i| i.key_pressed(Key::Escape));
            if !escape && ui.ctx().is_pointer_over_egui() {
                // Clic sur la barre de mise en forme ou un menu : on reste en édition.
                r.request_focus();
            } else {
                self.stop_editing();
                return;
            }
        }
        if r.changed() {
            self.changed();
            // « - » ou « * » en début de ligne deviennent une puce.
            if let Some(c) = out.cursor_range.map(|c| c.primary.index.0)
                && let Some(node) = self.board.node_mut(id)
                && let Some((t, c2)) = lists::autoformat(&node.text, c)
            {
                node.text = t;
                set_cursor(ui.ctx(), eid, c2, c2);
            }
        }
        // Un bloc de texte grandit pendant la frappe.
        if n.kind == Kind::Text
            && let Some(node) = self.board.node_mut(id)
        {
            let needed = out.galley.size().y / z + 2.0 * node.padding();
            if needed > node.rect.height() + 0.5 {
                node.rect.max.y = node.rect.min.y + needed;
            }
        }
    }

    /// Entrée et Tab dans l'éditeur : listes et indentation automatiques.
    fn list_keys(&mut self, ctx: &egui::Context, eid: egui::Id, node: Id) {
        let (enter, tab, untab) = ctx.input_mut(|i| {
            (i.consume_key(Modifiers::NONE, Key::Enter), i.consume_key(Modifiers::NONE, Key::Tab), i.consume_key(Modifiers::SHIFT, Key::Tab))
        });
        if !(enter || tab || untab) {
            return;
        }
        let sel = selection_of(ctx, eid);
        let Some(n) = self.board.node_mut(node) else { return };
        let (text, (a, b)) = if enter {
            let (t, c) = lists::enter(&n.text, sel);
            (t, (c, c))
        } else {
            lists::tab(&n.text, sel, untab)
        };
        n.text = text;
        set_cursor(ctx, eid, a, b);
        self.changed();
    }

    // ------------------------------------------------------------ Mise en forme

    /// Formes visées par la barre de mise en forme.
    fn format_targets(&self) -> Vec<Id> {
        if let Some(e) = self.editing.or(self.cell.map(|c| c.0)) {
            return vec![e];
        }
        self.selection.iter().copied().filter(|id| self.board.node(*id).is_some_and(|n| n.kind.has_text() || n.kind == Kind::Table)).collect()
    }

    fn apply_style(&mut self, targets: &[Id], op: StyleOp) {
        if targets.is_empty() {
            return;
        }
        // En édition, la modification rejoint l'étape d'annulation de l'édition.
        if self.editing.is_none() && self.cell.is_none() {
            self.checkpoint();
        } else {
            self.changed();
        }
        for id in targets {
            if let Some(n) = self.board.node_mut(*id) {
                op.apply(&mut n.style);
            }
        }
    }

    fn toggle_list(&mut self, targets: &[Id], kind: ListKind) {
        if let Some(id) = self.editing {
            let eid = edit_id(id);
            let sel = selection_of(&self.last_ctx, eid);
            if let Some(n) = self.board.node_mut(id) {
                let (t, (a, b)) = lists::toggle(&n.text, sel, kind);
                n.text = t;
                set_cursor(&self.last_ctx, eid, a, b);
                self.changed();
            }
            return;
        }
        self.checkpoint();
        let all = targets.iter().all(|id| self.board.node(*id).is_some_and(|n| lists::is_list(&n.text, (0, n.text.chars().count()), kind)));
        for id in targets {
            if let Some(n) = self.board.node_mut(*id) {
                let len = n.text.chars().count();
                if lists::is_list(&n.text, (0, len), kind) == all {
                    n.text = lists::toggle(&n.text, (0, len), kind).0;
                }
            }
        }
    }

    fn list_state(&self, targets: &[Id], kind: ListKind) -> bool {
        if let Some(id) = self.editing {
            let sel = selection_of(&self.last_ctx, edit_id(id));
            return self.board.node(id).is_some_and(|n| lists::is_list(&n.text, sel, kind));
        }
        !targets.is_empty()
            && targets.iter().all(|id| self.board.node(*id).is_some_and(|n| !n.text.is_empty() && lists::is_list(&n.text, (0, n.text.chars().count()), kind)))
    }

    // ------------------------------------------------------------ Alignement

    /// Blocs qui servent de repères : tous sauf ceux qu'on déplace, et
    /// seulement ceux à portée de vue (inutile de s'aligner sur un bloc à
    /// l'autre bout du tableau).
    fn others(&self, moving: &[Id], m: Rect) -> Vec<Rect> {
        let reach = (self.canvas_size.x.max(self.canvas_size.y) / self.cam.zoom).max(m.width().max(m.height()) * 2.0);
        let zone = m.expand(reach);
        self.board.nodes.iter().filter(|n| !moving.contains(&n.id) && n.rect.intersects(zone)).map(|n| n.rect).collect()
    }

    fn draw_guides(&self, painter: &egui::Painter, origin: Pos2) {
        let stroke = Stroke::new(1.0, GUIDE);
        for g in &self.guides {
            let (a, b) = layout::guide_points(g);
            let (a, b) = (self.cam.to_screen(origin, a), self.cam.to_screen(origin, b));
            match g {
                Guide::Line { .. } => {
                    painter.line_segment([a, b], stroke);
                    for p in [a, b] {
                        painter.line_segment([p - vec2(3.0, 3.0), p + vec2(3.0, 3.0)], stroke);
                        painter.line_segment([p - vec2(3.0, -3.0), p + vec2(3.0, -3.0)], stroke);
                    }
                }
                Guide::Gap { axis, a: lo, b: hi, .. } => {
                    painter.line_segment([a, b], stroke);
                    let tick = if *axis == Axis::X { vec2(0.0, 5.0) } else { vec2(5.0, 0.0) };
                    for p in [a, b] {
                        painter.line_segment([p - tick, p + tick], stroke);
                    }
                    // Valeur de l'écart, en unités du tableau.
                    let label = format!("{:.0}", (hi - lo).abs());
                    let g = painter.layout_no_wrap(label, FontId::proportional(11.0), Color32::WHITE);
                    let mid = a + (b - a) / 2.0;
                    let r = Rect::from_center_size(mid, g.size() + vec2(8.0, 2.0));
                    painter.rect_filled(r, CornerRadius::same(3), GUIDE);
                    painter.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
                }
            }
        }
    }

    fn selected_rects(&self) -> Vec<(Id, Rect)> {
        self.selection.iter().filter_map(|id| self.board.node(*id).map(|n| (*id, n.rect))).collect()
    }

    fn apply_rects(&mut self, moved: Vec<(Id, Rect)>) {
        if moved.iter().all(|(id, r)| self.board.node(*id).is_some_and(|n| n.rect == *r)) {
            return;
        }
        self.checkpoint();
        for (id, r) in moved {
            if let Some(n) = self.board.node_mut(id) {
                n.rect = r;
            }
        }
    }

    fn align_selection(&mut self, op: AlignOp) {
        let rects = self.selected_rects();
        if rects.len() >= 2 {
            self.apply_rects(layout::align(&rects, op));
        }
    }

    fn distribute_selection(&mut self, axis: Axis) {
        let rects = self.selected_rects();
        if rects.len() >= 3 {
            self.apply_rects(layout::distribute(&rects, axis));
        }
    }

    fn arrange_controls(&mut self, ui: &mut Ui) {
        let n = self.selection.len();
        for (op, tip) in [
            (AlignOp::Left, "Aligner à gauche"),
            (AlignOp::CenterX, "Centrer horizontalement"),
            (AlignOp::Right, "Aligner à droite"),
            (AlignOp::Top, "Aligner en haut"),
            (AlignOp::CenterY, "Centrer verticalement"),
            (AlignOp::Bottom, "Aligner en bas"),
        ] {
            if arrange_button(ui, Arrange::Align(op), true).on_hover_text(tip).clicked() {
                self.align_selection(op);
            }
        }
        ui.separator();
        for (axis, tip) in [(Axis::X, "Répartir horizontalement (écarts égaux)"), (Axis::Y, "Répartir verticalement (écarts égaux)")] {
            let r = arrange_button(ui, Arrange::Distribute(axis), n >= 3);
            let r = if n >= 3 { r.on_hover_text(tip) } else { r.on_disabled_hover_text("Il faut au moins 3 blocs") };
            if r.clicked() {
                self.distribute_selection(axis);
            }
        }
    }

    /// Barre flottante au-dessus de la sélection : texte ou flèche.
    fn format_bar(&mut self, ctx: &egui::Context, canvas: Rect) {
        if self.tool != Tool::Select || !matches!(self.drag, Drag::None) || self.pending.is_some() || self.export_open || self.fiche_edit.is_some() {
            return;
        }
        let targets = self.format_targets();
        let edge = if targets.is_empty() && self.selection.is_empty() { self.selected_edge } else { None };
        // Plusieurs blocs sélectionnés (hors édition) : boutons d'alignement.
        let multi = self.editing.is_none() && self.selection.len() >= 2;
        // Calques et opacité : pour tout bloc, image comprise.
        let layers = self.layer_targets();
        if targets.is_empty() && edge.is_none() && !multi && layers.is_empty() {
            return;
        }
        let framed: Vec<Id> = if multi || targets.is_empty() { self.selection.clone() } else { targets.clone() };
        let mut bbox = Rect::NOTHING;
        for id in &framed {
            if let Some(n) = self.board.node(*id) {
                bbox = bbox.union(self.cam.rect_to_screen(canvas.min, n.rect));
            }
        }
        if let Some(e) = edge
            && let Some(p) = self.routes.1.get(&e)
        {
            for q in p {
                bbox.extend_with(self.cam.to_screen(canvas.min, *q));
            }
        }
        if !bbox.is_finite() || !bbox.intersects(canvas) {
            return;
        }
        // Assez loin pour laisser visibles les « + » et les poignées.
        let gap = PLUS_OFFSET + PLUS_RADIUS + 10.0;
        let above = bbox.min.y - gap - 46.0 > canvas.min.y;
        let (pos, pivot) = if above {
            (pos2(bbox.center().x, bbox.min.y - gap), egui::Align2::CENTER_BOTTOM)
        } else {
            (pos2(bbox.center().x, (bbox.max.y + gap).min(canvas.max.y - 60.0)), egui::Align2::CENTER_TOP)
        };
        egui::Area::new(egui::Id::unique("barre-format"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .pivot(pivot)
            .constrain_to(canvas.shrink(4.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(e) = edge {
                            self.edge_controls(ui, e);
                            return;
                        }
                        if multi {
                            self.arrange_controls(ui);
                        }
                        if !targets.is_empty() {
                            if multi {
                                ui.separator();
                            }
                            self.text_controls(ui, &targets);
                        }
                        if !layers.is_empty() {
                            if multi || !targets.is_empty() {
                                ui.separator();
                            }
                            self.layer_controls(ui, &layers);
                        }
                        if let [id] = self.selection[..]
                            && self.editing.is_none()
                            && self.fiche_capable(id)
                        {
                            ui.separator();
                            let tip = if self.board.node(id).is_some_and(|n| n.kind == Kind::Image) { "Nom, modèle, réseau… (ou double-clic)" } else { "Nom, modèle, réseau…" };
                            if ui.button("Fiche…").on_hover_text(tip).clicked() {
                                self.open_fiche(fiche_ui::FicheTarget::Node(id));
                            }
                        }
                    });
                });
            });
    }

    fn text_controls(&mut self, ui: &mut Ui, targets: &[Id]) {
        let Some(first) = targets.first().and_then(|id| self.board.node(*id)).cloned() else { return };
        let st = first.style.clone();
        let size = first.font_size();
        let mut op = None;

        egui::ComboBox::from_id_salt("police")
            .width(128.0)
            .selected_text(egui::RichText::new(st.font.label()).family(st.font.family(false, false)))
            .show_ui(ui, |ui| {
                for f in FontChoice::ALL {
                    if ui.selectable_label(f == st.font, egui::RichText::new(f.label()).family(f.family(false, false))).clicked() {
                        op = Some(StyleOp::Font(f));
                    }
                }
            });
        let smaller = FONT_SIZES.iter().rev().find(|s| **s < size - 0.01).copied();
        let bigger = FONT_SIZES.iter().find(|s| **s > size + 0.01).copied();
        if ui.add_enabled(smaller.is_some(), egui::Button::new("−")).on_hover_text("Plus petit").clicked() {
            op = smaller.map(StyleOp::Size);
        }
        egui::ComboBox::from_id_salt("taille").width(44.0).selected_text(format!("{size:.0}")).show_ui(ui, |ui| {
            for s in FONT_SIZES {
                if ui.selectable_label((s - size).abs() < 0.01, format!("{s:.0}")).clicked() {
                    op = Some(StyleOp::Size(s));
                }
            }
        });
        if ui.add_enabled(bigger.is_some(), egui::Button::new("+")).on_hover_text("Plus grand").clicked() {
            op = bigger.map(StyleOp::Size);
        }
        ui.separator();
        let toggle = |ui: &mut Ui, on: bool, label: egui::RichText, tip: String| ui.selectable_label(on, label).on_hover_text(tip).clicked();
        if toggle(ui, st.bold, egui::RichText::new("B").family(FontChoice::Inter.family(true, false)), format!("Gras ({CMD}+B)")) {
            op = Some(StyleOp::Bold(!st.bold));
        }
        if toggle(ui, st.italic, egui::RichText::new("I").family(FontChoice::Inter.family(false, true)), format!("Italique ({CMD}+I)")) {
            op = Some(StyleOp::Italic(!st.italic));
        }
        if toggle(ui, st.underline, egui::RichText::new("U").underline(), format!("Souligné ({CMD}+U)")) {
            op = Some(StyleOp::Underline(!st.underline));
        }
        if toggle(ui, st.strike, egui::RichText::new("S").strikethrough(), "Barré".to_string()) {
            op = Some(StyleOp::Strike(!st.strike));
        }
        ui.separator();
        // Tableau sans choix : nombres à droite, texte à gauche (aucun bouton allumé).
        let align = if first.kind == Kind::Table { first.style.align } else { Some(first.align()) };
        for (a, tip) in [(TextAlign::Left, "Aligner à gauche"), (TextAlign::Center, "Centrer"), (TextAlign::Right, "Aligner à droite")] {
            if align_button(ui, a, align == Some(a)).on_hover_text(tip).clicked() {
                // Re-cliquer l'alignement choisi d'un tableau revient à l'automatique.
                let a2 = if first.kind == Kind::Table && align == Some(a) { None } else { Some(a) };
                op = Some(match a2 {
                    Some(a) => StyleOp::Align(a),
                    None => StyleOp::AutoAlign,
                });
            }
        }
        ui.separator();
        // Tableau : lignes et colonnes à la place des listes.
        if targets.iter().any(|id| self.board.node(*id).is_some_and(|n| n.kind == Kind::Table)) {
            if let Some(op) = op {
                self.apply_style(targets, op);
            }
            if let [id] = targets {
                self.table_controls(ui, *id);
            }
            return;
        }
        let bullets = self.list_state(targets, ListKind::Bullet);
        let numbers = self.list_state(targets, ListKind::Number);
        let mut list = None;
        if ui.selectable_label(bullets, "• Liste").on_hover_text("Liste à puces (taper « - » + espace marche aussi)").clicked() {
            list = Some(ListKind::Bullet);
        }
        if ui.selectable_label(numbers, "1. Liste").on_hover_text("Liste numérotée").clicked() {
            list = Some(ListKind::Number);
        }
        if let Some(op) = op {
            self.apply_style(targets, op);
        }
        if let Some(kind) = list {
            self.toggle_list(targets, kind);
        }
    }

    fn edge_controls(&mut self, ui: &mut Ui, eid: Id) {
        let Some(e) = self.board.edge(eid) else { return };
        let (style, manual) = (e.style, !e.points.is_empty());
        ui.label("Lien");
        for (st, label) in [(EdgeStyle::Elbow, "Coudé"), (EdgeStyle::Straight, "Droit")] {
            if ui.selectable_label(style == st, label).clicked() && style != st {
                self.checkpoint();
                if let Some(e) = self.board.edge_mut(eid) {
                    e.style = st;
                }
            }
        }
        if ui.add_enabled(manual, egui::Button::new("Route auto")).on_hover_text("Oublier les coudes posés à la main").clicked() {
            self.checkpoint();
            if let Some(e) = self.board.edge_mut(eid) {
                e.points.clear();
            }
        }
        ui.separator();
        let (heads, dashed, branch) = match self.board.edge(eid) {
            Some(e) => (e.heads, e.dashed, e.from.edge_id().is_some() || e.to.edge_id().is_some()),
            None => return,
        };
        for (h, label, tip) in [
            (board::Heads::End, "→", "Une pointe à l'arrivée : le signal va dans ce sens"),
            (board::Heads::Both, "↔", "Deux pointes : dans les deux sens"),
            (board::Heads::None, "—", "Sans pointe : lien sans sens (réseau, alimentation…)"),
        ] {
            if ui.selectable_label(heads == h, label).on_hover_text(tip).clicked() && heads != h {
                self.checkpoint();
                if let Some(e) = self.board.edge_mut(eid) {
                    e.heads = h;
                }
                self.new_heads = h;
            }
        }
        if ui.selectable_label(dashed, "Pointillé").on_hover_text("Pointillés (sans fil, secours…)").clicked() {
            self.checkpoint();
            if let Some(e) = self.board.edge_mut(eid) {
                e.dashed = !dashed;
            }
            self.new_dashed = !dashed;
        }
        let tip = if branch { "Un embranchement part toujours de sa flèche" } else { "Échanger le départ et l'arrivée (ports compris)" };
        if ui.add_enabled(!branch && heads != board::Heads::Both, egui::Button::new("Inverser")).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
            self.checkpoint();
            self.board.reverse_edge(eid);
        }
        ui.separator();
        if ui.button("Étiquette").on_hover_text("Écrire sur la flèche").clicked() {
            self.start_label_edit(eid);
        }
        if ui.button("Fiche…").on_hover_text("Ports, câble, longueur, repère (ou double-clic sur la flèche)").clicked() {
            self.open_fiche(fiche_ui::FicheTarget::Edge(eid));
        }
    }

    // ------------------------------------------------------------ Export

    fn export_dialog(&mut self, ctx: &egui::Context) {
        if !self.export_open {
            return;
        }
        let n_sel = self.selection.len();
        if n_sel == 0 {
            self.export_opts.only_selection = false;
        }
        let mut go = false;
        let mut close = false;
        let o = &mut self.export_opts;
        egui::Modal::new(egui::Id::unique("export-pdf")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading("Exporter en PDF");
            ui.add_space(8.0);
            ui.strong("Format");
            ui.horizontal(|ui| {
                ui.radio_value(&mut o.paper, Paper::Fit, "Ajusté au contenu");
                ui.radio_value(&mut o.paper, Paper::A4, "A4");
                ui.radio_value(&mut o.paper, Paper::A3, "A3");
            });
            ui.add_space(4.0);
            ui.add_enabled_ui(o.paper != Paper::Fit, |ui| {
                ui.strong("Orientation");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut o.orientation, Orientation::Auto, "Automatique");
                    ui.radio_value(&mut o.orientation, Orientation::Portrait, "Portrait");
                    ui.radio_value(&mut o.orientation, Orientation::Landscape, "Paysage");
                });
            });
            ui.add_space(4.0);
            ui.strong("Contenu");
            ui.radio_value(&mut o.only_selection, false, "Tout le tableau");
            ui.add_enabled_ui(n_sel > 0, |ui| {
                ui.radio_value(&mut o.only_selection, true, format!("Sélection seulement ({n_sel} élément(s) et leurs flèches)"));
            });
            ui.add_space(4.0);
            ui.strong("Pages en plus (d'après les fiches)");
            ui.checkbox(&mut o.bom, "Liste du matériel (quantités, prix)");
            ui.checkbox(&mut o.connections, "Tableau des connexions");
            ui.checkbox(&mut o.ip_plan, "Plan d'adressage IP");
            ui.add_enabled_ui(o.any_report(), |ui| {
                ui.checkbox(&mut o.csv, "Aussi en CSV pour Excel, à côté du PDF");
            });
            if o.ip_plan {
                ui.label(egui::RichText::new("Le plan d'adressage révèle le réseau : à ne transmettre qu'aux bonnes personnes.").small().weak());
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Exporter…").clicked() {
                    go = true;
                }
                if ui.button("Annuler").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    close = true;
                }
            });
        });
        if go {
            self.export_open = false;
            self.export_pdf(ctx);
        } else if close {
            self.export_open = false;
        }
    }

    fn export_pdf(&mut self, ctx: &egui::Context) {
        let layout = |job: LayoutJob| ctx.fonts_mut(|f| f.layout_job(job));
        let doc = self.file_name();
        let pdf = match export::to_pdf(&self.board, &self.selection, self.export_opts, &doc, &layout) {
            Ok(p) => p,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let name = format!("{}.pdf", self.file_name().trim_end_matches(".board"));
        let dir = self.path.as_ref().and_then(|p| p.parent()).map(|p| p.to_path_buf());
        if self.dialogs_missing() {
            return;
        }
        if let Some(path) = files::pick_save_pdf(&name, dir.as_deref()) {
            self.status = match files::write_bytes_atomic(&path, &pdf) {
                Ok(()) => format!("PDF exporté : {}", file_label(&path)),
                Err(e) => format!("Échec de l'export : {e}"),
            };
            let o = self.export_opts;
            if o.csv && o.any_report() {
                let mut written = 0;
                for (p, text) in export::csv_files(&path, &export::reports(&self.board, &self.selection, o)) {
                    match files::write_bytes_atomic(&p, text.as_bytes()) {
                        Ok(()) => written += 1,
                        Err(e) => self.status = format!("Échec de l'écriture de {} : {e}", file_label(&p)),
                    }
                }
                if written > 0 {
                    self.status.push_str(&format!(" + {written} fichier(s) CSV"));
                }
            }
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let t = format!("{}{} — SKEMZ", if self.dirty { "• " } else { "" }, self.file_name());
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

fn file_label(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

/// Sélection courante d'un éditeur de texte, en indices de caractères.
fn selection_of(ctx: &egui::Context, eid: egui::Id) -> (usize, usize) {
    TextEdit::load_state(ctx, eid)
        .and_then(|s| s.cursor.char_range())
        .map(|r| (r.secondary.index.0, r.primary.index.0))
        .unwrap_or((0, 0))
}

fn set_cursor(ctx: &egui::Context, eid: egui::Id, a: usize, b: usize) {
    let mut state = TextEdit::load_state(ctx, eid).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
    TextEdit::store_state(ctx, eid, state);
}

#[derive(Clone, Copy)]
enum Arrange {
    Align(AlignOp),
    Distribute(Axis),
}

/// Bouton d'alignement ou de répartition des blocs : petite icône dessinée
/// (deux rectangles et une ligne de référence).
fn arrange_button(ui: &mut Ui, what: Arrange, enabled: bool) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(24.0, 22.0), sense);
    let v = ui.style().interact(&resp);
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(4), v.weak_bg_fill);
    }
    let ink = if enabled { v.fg_stroke.color } else { ui.visuals().weak_text_color() };
    let p = ui.painter();
    let c = rect.center();
    let fill = |r: Rect| p.rect_filled(r, CornerRadius::same(1), ink);
    match what {
        Arrange::Align(op) => {
            let (long, short) = (13.0, 7.0);
            match op {
                AlignOp::Left | AlignOp::CenterX | AlignOp::Right => {
                    let x_line = match op {
                        AlignOp::Left => c.x - 7.0,
                        AlignOp::CenterX => c.x,
                        _ => c.x + 7.0,
                    };
                    p.line_segment([pos2(x_line, c.y - 8.0), pos2(x_line, c.y + 8.0)], Stroke::new(1.2, ink));
                    for (y, w) in [(c.y - 4.0, long), (c.y + 3.5, short)] {
                        let x0 = match op {
                            AlignOp::Left => x_line + 1.5,
                            AlignOp::CenterX => x_line - w / 2.0,
                            _ => x_line - 1.5 - w,
                        };
                        fill(Rect::from_min_size(pos2(x0, y - 2.0), vec2(w, 4.0)));
                    }
                }
                AlignOp::Top | AlignOp::CenterY | AlignOp::Bottom => {
                    let y_line = match op {
                        AlignOp::Top => c.y - 7.0,
                        AlignOp::CenterY => c.y,
                        _ => c.y + 7.0,
                    };
                    p.line_segment([pos2(c.x - 8.0, y_line), pos2(c.x + 8.0, y_line)], Stroke::new(1.2, ink));
                    for (x, h) in [(c.x - 4.0, long), (c.x + 3.5, short)] {
                        let y0 = match op {
                            AlignOp::Top => y_line + 1.5,
                            AlignOp::CenterY => y_line - h / 2.0,
                            _ => y_line - 1.5 - h,
                        };
                        fill(Rect::from_min_size(pos2(x - 2.0, y0), vec2(4.0, h)));
                    }
                }
            }
        }
        Arrange::Distribute(Axis::X) => {
            for x in [c.x - 8.0, c.x - 1.5, c.x + 5.0] {
                fill(Rect::from_min_size(pos2(x, c.y - 5.0), vec2(3.0, 10.0)));
            }
            p.line_segment([pos2(c.x - 9.0, c.y + 8.0), pos2(c.x + 9.0, c.y + 8.0)], Stroke::new(1.0, ink));
        }
        Arrange::Distribute(Axis::Y) => {
            for y in [c.y - 8.0, c.y - 1.5, c.y + 5.0] {
                fill(Rect::from_min_size(pos2(c.x - 5.0, y), vec2(10.0, 3.0)));
            }
            p.line_segment([pos2(c.x + 8.0, c.y - 9.0), pos2(c.x + 8.0, c.y + 9.0)], Stroke::new(1.0, ink));
        }
    }
    resp
}

/// Bouton d'alignement : trois lignes dessinées.
fn align_button(ui: &mut Ui, align: TextAlign, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(24.0, 22.0), Sense::click());
    let v = ui.style().interact_selectable(&resp, selected);
    if selected || resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(4), v.weak_bg_fill);
    }
    let inner = rect.shrink2(vec2(5.0, 6.0));
    for (i, w) in [1.0, 0.6, 0.85].iter().enumerate() {
        let y = inner.min.y + i as f32 * inner.height() / 2.0;
        let len = inner.width() * w;
        let x0 = match align {
            TextAlign::Left => inner.min.x,
            TextAlign::Center => inner.center().x - len / 2.0,
            TextAlign::Right => inner.max.x - len,
        };
        ui.painter().line_segment([pos2(x0, y), pos2(x0 + len, y)], Stroke::new(1.6, v.fg_stroke.color));
    }
    resp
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
    draw_link(painter, pts, stroke, head, radius, board::Heads::End, false);
}

/// Chevron ouvert posé en `b`, pointant de `a` vers `b`.
fn chevron(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke, head: f32) {
    let d = b - a;
    if d.length() < 0.5 {
        return;
    }
    let dir = d.normalized();
    let head = head.min(d.length() * 0.8).max(4.0);
    let rot = |v: Vec2, ang: f32| vec2(v.x * ang.cos() - v.y * ang.sin(), v.x * ang.sin() + v.y * ang.cos());
    let back = -dir * head;
    let (l, r) = (b + rot(back, 0.7), b + rot(back, -0.7));
    painter.add(Shape::line(vec![l, b, r], stroke));
    // Bouts arrondis du chevron.
    for p in [l, r, b] {
        painter.circle_filled(p, stroke.width / 2.0, stroke.color);
    }
}

/// Lien : trait plein ou pointillé, avec 0, 1 ou 2 pointes.
fn draw_link(painter: &egui::Painter, pts: &[Pos2], stroke: Stroke, head: f32, radius: f32, heads: board::Heads, dashed: bool) {
    if pts.len() < 2 {
        return;
    }
    let line = rounded(pts, radius);
    if dashed {
        let w = stroke.width;
        painter.extend(Shape::dashed_line(&line, stroke, 3.5 * w + 3.0, 2.5 * w + 3.0));
    } else {
        painter.add(Shape::line(line, stroke));
    }
    let n = pts.len();
    if heads != board::Heads::None {
        chevron(painter, pts[n - 2], pts[n - 1], stroke, head);
    }
    if heads == board::Heads::Both {
        chevron(painter, pts[1], pts[0], stroke, head);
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

impl eframe::App for SkemzApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.now = ctx.input(|i| i.time);
        // Fichier envoyé par le Finder : un seul schéma à la fois, le dernier.
        if let Some(p) = crate::ouverture::take().pop() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.request(Pending::OpenPath(p));
        }
        self.watch_disk(&ctx);
        self.shortcuts(&ctx);
        egui::Panel::top("outils").show(ui, |ui| {
            ui.add_space(4.0);
            self.toolbar(ui);
            ui.add_space(2.0);
        });
        egui::Panel::bottom("etat").show(ui, |ui| self.status_bar(ui));
        if self.lib.open {
            egui::Panel::right("bibliotheque").resizable(true).default_size(250.0).size_range(180.0..=520.0).show(ui, |ui| self.library_panel(ui));
        }
        self.last_ctx = ctx.clone();
        let canvas = egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            self.canvas(ui);
            ui.max_rect()
        });
        self.format_bar(&ctx, canvas.inner);
        self.export_dialog(&ctx);
        self.fiche_dialog(&ctx);
        self.library_dialogs(&ctx);
        self.confirm_dialog(&ctx);
        self.reload_dialog(&ctx);
        self.update_title(&ctx);
        self.autosave(&ctx);
    }

    /// Fermeture de l'app (y compris Cmd+Q) : on fige la session.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop_editing();
        self.write_session();
    }
}
