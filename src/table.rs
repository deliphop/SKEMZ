//! Tableaux : grille de cases, calculs simples, collage depuis un tableur.
//!
//! Une case contient le texte tapé. S'il commence par « = », c'est une
//! formule : les 4 opérations, les parenthèses, des références de cases
//! (`B2`, comme dans Excel : colonnes en lettres, lignes à partir de 1) et
//! quelques fonctions sur des plages (`SOMME(B2:B8)`, `MOYENNE`, `MIN`,
//! `MAX`, `NB`, ou leurs noms anglais).
//!
//! Aucune dépendance à l'interface : tout est testé en bas du fichier.

use egui::{Pos2, Rect, Vec2, vec2};
#[cfg(test)]
use egui::pos2;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Largeur minimale d'une colonne, en unités du tableau.
pub const MIN_COL: f32 = 36.0;
/// Marges intérieures d'une case.
pub const PAD_X: f32 = 8.0;
pub const PAD_Y: f32 = 6.0;

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Table {
    /// Texte tapé dans chaque case, ligne par ligne.
    pub cells: Vec<Vec<String>>,
    /// Largeur de chaque colonne.
    pub cols: Vec<f32>,
    /// Hauteur de chaque ligne (recalculée d'après le contenu).
    #[serde(default)]
    pub rows: Vec<f32>,
    /// Première ligne mise en valeur (titres de colonnes).
    #[serde(default = "yes")]
    pub header: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Row,
    Col,
}

impl Table {
    pub fn new(n_rows: usize, n_cols: usize, col_w: f32, row_h: f32) -> Self {
        let mut t = Table {
            cells: vec![vec![String::new(); n_cols.max(1)]; n_rows.max(1)],
            cols: vec![col_w.max(MIN_COL); n_cols.max(1)],
            rows: vec![row_h; n_rows.max(1)],
            header: true,
        };
        t.normalize(row_h);
        t
    }

    /// Tableau rempli avec `grid` (collage depuis un tableur).
    pub fn from_grid(grid: Vec<Vec<String>>, col_w: f32, row_h: f32) -> Self {
        let n_cols = grid.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
        let mut t = Table { cells: grid, cols: vec![col_w.max(MIN_COL); n_cols], rows: Vec::new(), header: true };
        t.normalize(row_h);
        t
    }

    pub fn n_rows(&self) -> usize {
        self.cells.len()
    }

    pub fn n_cols(&self) -> usize {
        self.cols.len()
    }

    /// Remet la grille d'aplomb : toutes les lignes ont autant de cases que
    /// de colonnes, une hauteur par ligne, au moins une case.
    pub fn normalize(&mut self, row_h: f32) {
        if self.cols.is_empty() {
            self.cols.push(120.0);
        }
        if self.cells.is_empty() {
            self.cells.push(Vec::new());
        }
        let n = self.cols.len();
        for r in &mut self.cells {
            r.resize(n, String::new());
        }
        self.rows.resize(self.cells.len(), row_h);
        for w in &mut self.cols {
            if !w.is_finite() || *w < MIN_COL {
                *w = MIN_COL;
            }
        }
    }

    pub fn size(&self) -> Vec2 {
        vec2(self.cols.iter().sum(), self.rows.iter().sum())
    }

    fn col_x(&self, c: usize) -> f32 {
        self.cols[..c.min(self.cols.len())].iter().sum()
    }

    fn row_y(&self, r: usize) -> f32 {
        self.rows[..r.min(self.rows.len())].iter().sum()
    }

    /// Case (r, c) pour un tableau dont le coin haut-gauche est `origin`.
    pub fn cell_rect(&self, origin: Pos2, r: usize, c: usize) -> Rect {
        let min = origin + vec2(self.col_x(c), self.row_y(r));
        Rect::from_min_size(min, vec2(self.cols[c], self.rows[r]))
    }

    pub fn cell_at(&self, origin: Pos2, p: Pos2) -> Option<(usize, usize)> {
        let d = p - origin;
        if d.x < 0.0 || d.y < 0.0 {
            return None;
        }
        let pick = |sizes: &[f32], v: f32| {
            let mut acc = 0.0;
            sizes.iter().position(|s| {
                acc += s;
                v < acc
            })
        };
        Some((pick(&self.rows, d.y)?, pick(&self.cols, d.x)?))
    }

    /// Bord droit de colonne proche de `p` (pour la redimensionner).
    pub fn col_border_at(&self, origin: Pos2, p: Pos2, tol: f32) -> Option<usize> {
        if p.y < origin.y - tol || p.y > origin.y + self.size().y + tol {
            return None;
        }
        (0..self.n_cols()).find(|&c| (origin.x + self.col_x(c + 1) - p.x).abs() <= tol)
    }

    /// Insère une ligne vide avant `at` (`at` = nombre de lignes : à la fin).
    pub fn insert_row(&mut self, at: usize, row_h: f32) {
        let at = at.min(self.n_rows());
        self.shift_all(Axis::Row, at, 1);
        self.cells.insert(at, vec![String::new(); self.n_cols()]);
        self.rows.insert(at, row_h);
    }

    pub fn insert_col(&mut self, at: usize, w: f32) {
        let at = at.min(self.n_cols());
        self.shift_all(Axis::Col, at, 1);
        for r in &mut self.cells {
            r.insert(at, String::new());
        }
        self.cols.insert(at, w.max(MIN_COL));
    }

    /// Supprime une ligne (jamais la dernière restante).
    pub fn delete_row(&mut self, at: usize) -> bool {
        if self.n_rows() <= 1 || at >= self.n_rows() {
            return false;
        }
        self.cells.remove(at);
        self.rows.remove(at);
        self.shift_all(Axis::Row, at, -1);
        true
    }

    pub fn delete_col(&mut self, at: usize) -> bool {
        if self.n_cols() <= 1 || at >= self.n_cols() {
            return false;
        }
        for r in &mut self.cells {
            r.remove(at);
        }
        self.cols.remove(at);
        self.shift_all(Axis::Col, at, -1);
        true
    }

    fn shift_all(&mut self, axis: Axis, at: usize, delta: i32) {
        for (r, row) in self.cells.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                if cell.starts_with('=') {
                    let pos = if axis == Axis::Row { r } else { c };
                    *cell = shift_refs_ext(cell, axis, at, delta, pos >= at);
                }
            }
        }
    }

    /// Colle une grille à partir de la case (r0, c0), en agrandissant le
    /// tableau si besoin.
    pub fn paste_at(&mut self, r0: usize, c0: usize, grid: &[Vec<String>], col_w: f32, row_h: f32) {
        let need_rows = r0 + grid.len();
        let need_cols = c0 + grid.iter().map(|r| r.len()).max().unwrap_or(0);
        while self.n_cols() < need_cols {
            self.insert_col(self.n_cols(), col_w);
        }
        while self.n_rows() < need_rows {
            self.insert_row(self.n_rows(), row_h);
        }
        for (i, row) in grid.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                self.cells[r0 + i][c0 + j] = v.clone();
            }
        }
    }

    /// Valeurs affichées, ligne par ligne.
    pub fn evaluate(&self) -> Vec<Vec<Shown>> {
        let mut ev = Eval { t: self, memo: HashMap::new(), visiting: Vec::new() };
        (0..self.n_rows())
            .map(|r| {
                (0..self.n_cols())
                    .map(|c| {
                        let raw = &self.cells[r][c];
                        let v = ev.cell(r, c);
                        Shown::from(raw, v)
                    })
                    .collect()
            })
            .collect()
    }

    /// Valeurs affichées au format texte tabulé (pour les autres apps).
    pub fn to_tsv(&self) -> String {
        let shown = self.evaluate();
        shown
            .iter()
            .map(|row| {
                row.iter()
                    .map(|s| {
                        let t = &s.text;
                        if t.contains(['\t', '\n', '"']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t.clone() }
                    })
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

// ---------------------------------------------------------------- Affichage

/// Ce qu'une case affiche.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub text: String,
    /// Nombre : aligné à droite par défaut.
    pub numeric: bool,
    pub error: bool,
}

impl Shown {
    fn from(raw: &str, v: Val) -> Self {
        let formula = raw.starts_with('=');
        match v {
            // Un nombre tapé garde son écriture ; un résultat est mis en forme.
            Val::Num(x) => Shown { text: if formula { format_num(x) } else { raw.trim().to_string() }, numeric: true, error: false },
            Val::Text(_) | Val::Empty if !formula => Shown { text: raw.to_string(), numeric: false, error: false },
            Val::Text(t) => Shown { text: t, numeric: false, error: false },
            Val::Empty => Shown { text: String::new(), numeric: false, error: false },
            Val::Err(e) => Shown { text: e.to_string(), numeric: false, error: true },
        }
    }
}

/// Nombre en écriture suisse : 1'234.50 ; entier sans décimales.
pub fn format_num(x: f64) -> String {
    if !x.is_finite() {
        return "#NOMBRE!".into();
    }
    let integer = (x - x.round()).abs() < 1e-9;
    let s = if integer { format!("{:.0}", x.round()) } else { format!("{x:.2}") };
    let (sign, s) = s.strip_prefix('-').map(|r| ("-", r)).unwrap_or(("", &s));
    let (int, frac) = s.split_once('.').map(|(a, b)| (a, Some(b))).unwrap_or((s, None));
    let mut grouped = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push('\'');
        }
        grouped.push(ch);
    }
    let sign = if grouped.chars().all(|c| c == '0' || c == '\'') && frac.is_none_or(|f| f.chars().all(|c| c == '0')) { "" } else { sign };
    match frac {
        Some(f) => format!("{sign}{grouped}.{f}"),
        None => format!("{sign}{grouped}"),
    }
}

/// Lit un nombre écrit comme on l'écrit en Suisse ou ailleurs :
/// « 1'234.50 », « 1 234,50 », « 12,5 % », « CHF 300.– », « -4 ».
pub fn parse_number(s: &str) -> Option<f64> {
    let mut t = s.trim().to_string();
    if t.is_empty() {
        return None;
    }
    let mut factor = 1.0;
    if let Some(r) = t.strip_suffix('%') {
        t = r.trim_end().to_string();
        factor = 0.01;
    }
    // Monnaies courantes, devant ou derrière.
    for cur in ["CHF", "Fr.", "EUR", "USD", "€", "$", "£"] {
        if let Some(r) = t.strip_prefix(cur) {
            t = r.trim_start().to_string();
        }
        if let Some(r) = t.strip_suffix(cur) {
            t = r.trim_end().to_string();
        }
    }
    for dash in [".–", ".-", ",–", ",-"] {
        if let Some(r) = t.strip_suffix(dash) {
            t = r.to_string();
        }
    }
    let t: String = t.chars().filter(|c| !matches!(c, '\'' | '’' | ' ' | '\u{a0}' | '\u{202f}')).collect();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+')) {
        return None;
    }
    let (dots, commas) = (t.matches('.').count(), t.matches(',').count());
    let normalized = match (dots, commas) {
        (0, 0) => t,
        // Les deux : le dernier est la virgule décimale.
        (_, _) if dots > 0 && commas > 0 => {
            if t.rfind('.') > t.rfind(',') { t.replace(',', "") } else { t.replace('.', "").replace(',', ".") }
        }
        (0, 1) => t.replace(',', "."),
        (0, _) => t.replace(',', ""),
        (1, 0) => t,
        _ => t.replace('.', ""),
    };
    let x: f64 = normalized.parse().ok()?;
    x.is_finite().then_some(x * factor)
}

// ---------------------------------------------------------------- Calcul

#[derive(Clone, Debug, PartialEq)]
enum Val {
    Num(f64),
    Text(String),
    Empty,
    Err(&'static str),
}

const E_REF: &str = "#REF!";
const E_CYCLE: &str = "#CYCLE!";
const E_DIV: &str = "#DIV/0!";
const E_SYNTAX: &str = "#ERREUR!";
const E_NAME: &str = "#NOM?";
const E_VALUE: &str = "#VALEUR!";

struct Eval<'a> {
    t: &'a Table,
    memo: HashMap<(usize, usize), Val>,
    visiting: Vec<(usize, usize)>,
}

impl Eval<'_> {
    fn cell(&mut self, r: usize, c: usize) -> Val {
        if r >= self.t.n_rows() || c >= self.t.n_cols() {
            return Val::Err(E_REF);
        }
        if let Some(v) = self.memo.get(&(r, c)) {
            return v.clone();
        }
        if self.visiting.contains(&(r, c)) {
            return Val::Err(E_CYCLE);
        }
        let raw = self.t.cells[r][c].clone();
        let v = match raw.strip_prefix('=') {
            Some(f) => {
                self.visiting.push((r, c));
                let v = match Parser::new(f).parse() {
                    Some(e) => self.expr(&e),
                    None => Val::Err(E_SYNTAX),
                };
                self.visiting.pop();
                v
            }
            None if raw.trim().is_empty() => Val::Empty,
            None => parse_number(&raw).map(Val::Num).unwrap_or(Val::Text(raw)),
        };
        // Une case dans un cycle est en erreur pour tout le monde.
        let v = if matches!(v, Val::Err(E_CYCLE)) { Val::Err(E_CYCLE) } else { v };
        self.memo.insert((r, c), v.clone());
        v
    }

    fn num(&mut self, e: &Expr) -> Result<f64, &'static str> {
        match self.expr(e) {
            Val::Num(x) => Ok(x),
            Val::Empty => Ok(0.0),
            Val::Text(t) => parse_number(&t).ok_or(E_VALUE),
            Val::Err(e) => Err(e),
        }
    }

    fn expr(&mut self, e: &Expr) -> Val {
        let r = match e {
            Expr::Num(x) => Ok(Val::Num(*x)),
            Expr::Ref(r, c) => Ok(self.cell(*r, *c)),
            Expr::Range(..) => Err(E_VALUE),
            Expr::Neg(a) => self.num(a).map(|x| Val::Num(-x)),
            Expr::Percent(a) => self.num(a).map(|x| Val::Num(x / 100.0)),
            Expr::Bin(op, a, b) => (|| {
                let (x, y) = (self.num(a)?, self.num(b)?);
                Ok(Val::Num(match op {
                    '+' => x + y,
                    '-' => x - y,
                    '*' => x * y,
                    _ if y == 0.0 => return Err(E_DIV),
                    _ => x / y,
                }))
            })(),
            Expr::Call(name, args) => self.call(name, args),
        };
        r.unwrap_or_else(Val::Err)
    }

    /// Nombres des arguments : dans une plage, le texte et le vide sont
    /// ignorés (comme dans Excel) ; un argument direct doit être un nombre.
    fn numbers(&mut self, args: &[Expr]) -> Result<Vec<f64>, &'static str> {
        let mut out = Vec::new();
        for a in args {
            match a {
                Expr::Range((r0, c0), (r1, c1)) => {
                    let (ra, rb) = (*r0.min(r1), *r0.max(r1));
                    let (ca, cb) = (*c0.min(c1), *c0.max(c1));
                    for r in ra..=rb {
                        for c in ca..=cb {
                            match self.cell(r, c) {
                                Val::Num(x) => out.push(x),
                                Val::Err(e) => return Err(e),
                                _ => {}
                            }
                        }
                    }
                }
                Expr::Ref(r, c) => match self.cell(*r, *c) {
                    Val::Num(x) => out.push(x),
                    Val::Err(e) => return Err(e),
                    _ => {}
                },
                e => out.push(self.num(e)?),
            }
        }
        Ok(out)
    }

    fn call(&mut self, name: &str, args: &[Expr]) -> Result<Val, &'static str> {
        let name = name.to_uppercase();
        let f = match name.as_str() {
            "SOMME" | "SUM" => "sum",
            "MOYENNE" | "AVERAGE" => "avg",
            "MIN" => "min",
            "MAX" => "max",
            "NB" | "COUNT" => "count",
            _ => return Err(E_NAME),
        };
        let v = self.numbers(args)?;
        Ok(Val::Num(match f {
            "sum" => v.iter().sum(),
            "avg" if v.is_empty() => return Err(E_DIV),
            "avg" => v.iter().sum::<f64>() / v.len() as f64,
            "min" => v.iter().copied().reduce(f64::min).unwrap_or(0.0),
            "max" => v.iter().copied().reduce(f64::max).unwrap_or(0.0),
            _ => v.len() as f64,
        }))
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Num(f64),
    Ref(usize, usize),
    Range((usize, usize), (usize, usize)),
    Neg(Box<Expr>),
    Percent(Box<Expr>),
    Bin(char, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

struct Parser {
    s: Vec<char>,
    i: usize,
}

impl Parser {
    fn new(s: &str) -> Self {
        Parser { s: s.chars().collect(), i: 0 }
    }

    fn parse(mut self) -> Option<Expr> {
        let e = self.sum()?;
        self.ws();
        (self.i == self.s.len()).then_some(e)
    }

    fn ws(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.ws();
        self.s.get(self.i).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn sum(&mut self) -> Option<Expr> {
        let mut a = self.product()?;
        while let Some(op) = self.peek().filter(|c| matches!(c, '+' | '-')) {
            self.i += 1;
            a = Expr::Bin(op, Box::new(a), Box::new(self.product()?));
        }
        Some(a)
    }

    fn product(&mut self) -> Option<Expr> {
        let mut a = self.unary()?;
        while let Some(op) = self.peek().filter(|c| matches!(c, '*' | '/' | '×' | '÷')) {
            self.i += 1;
            let op = if matches!(op, '*' | '×') { '*' } else { '/' };
            a = Expr::Bin(op, Box::new(a), Box::new(self.unary()?));
        }
        Some(a)
    }

    fn unary(&mut self) -> Option<Expr> {
        if self.eat('-') {
            return Some(Expr::Neg(Box::new(self.unary()?)));
        }
        if self.eat('+') {
            return self.unary();
        }
        let mut e = self.primary()?;
        while self.eat('%') {
            e = Expr::Percent(Box::new(e));
        }
        Some(e)
    }

    fn primary(&mut self) -> Option<Expr> {
        let c = self.peek()?;
        if c == '(' {
            self.i += 1;
            let e = self.sum()?;
            return self.eat(')').then_some(e);
        }
        if c.is_ascii_digit() || c == '.' {
            return self.number();
        }
        if c.is_alphabetic() || c == '$' {
            let start = self.i;
            if let Some((r, col)) = self.reference() {
                if self.eat(':') {
                    let (r2, c2) = self.reference()?;
                    return Some(Expr::Range((r, col), (r2, c2)));
                }
                return Some(Expr::Ref(r, col));
            }
            self.i = start;
            let name: String = self.take_while(|c| c.is_alphanumeric() || c == '_' || c == '.');
            if !self.eat('(') {
                return None;
            }
            let mut args = Vec::new();
            if !self.eat(')') {
                loop {
                    args.push(self.sum()?);
                    if self.eat(';') || self.eat(',') {
                        continue;
                    }
                    if self.eat(')') {
                        break;
                    }
                    return None;
                }
            }
            return Some(Expr::Call(name, args));
        }
        None
    }

    fn take_while(&mut self, f: impl Fn(char) -> bool) -> String {
        let start = self.i;
        while self.s.get(self.i).is_some_and(|c| f(*c)) {
            self.i += 1;
        }
        self.s[start..self.i].iter().collect()
    }

    /// Nombre littéral ; « 2,5 » est un décimal quand la virgule est suivie
    /// d'un chiffre (les arguments se séparent alors par « ; »).
    fn number(&mut self) -> Option<Expr> {
        let start = self.i;
        while let Some(&c) = self.s.get(self.i) {
            let next_digit = self.s.get(self.i + 1).is_some_and(|d| d.is_ascii_digit());
            if c.is_ascii_digit() || c == '.' || (c == ',' && next_digit && !self.s[start..self.i].contains(&',')) {
                self.i += 1;
            } else {
                break;
            }
        }
        let t: String = self.s[start..self.i].iter().collect::<String>().replace(',', ".");
        t.parse().ok().map(Expr::Num)
    }

    /// Référence de case (`B2`, `$B$2`), sans lire au-delà si ce n'en est pas une.
    fn reference(&mut self) -> Option<(usize, usize)> {
        self.ws();
        let start = self.i;
        let r = parse_ref(&self.s, &mut self.i);
        // « SOMME » ou « LOG10( » : pas des références.
        if r.is_none() || self.s.get(self.i).is_some_and(|c| c.is_alphanumeric() || *c == '(' || *c == '_') {
            self.i = start;
            return None;
        }
        r
    }
}

/// Lit `$?LETTRES$?CHIFFRES` à partir de `i` ; renvoie (ligne, colonne) 0-based.
fn parse_ref(s: &[char], i: &mut usize) -> Option<(usize, usize)> {
    let mut j = *i;
    if s.get(j) == Some(&'$') {
        j += 1;
    }
    let ls = j;
    while s.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
        j += 1;
    }
    if j == ls || j - ls > 3 {
        return None;
    }
    let letters: String = s[ls..j].iter().collect();
    if s.get(j) == Some(&'$') {
        j += 1;
    }
    let ds = j;
    while s.get(j).is_some_and(|c| c.is_ascii_digit()) {
        j += 1;
    }
    if j == ds {
        return None;
    }
    let row: usize = s[ds..j].iter().collect::<String>().parse().ok()?;
    if row == 0 {
        return None;
    }
    let col = letters.to_ascii_uppercase().bytes().fold(0usize, |acc, b| acc * 26 + (b - b'A' + 1) as usize) - 1;
    *i = j;
    Some((row - 1, col))
}

/// Nom d'une colonne : 0 → A, 25 → Z, 26 → AA.
pub fn col_name(mut c: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push((b'A' + (c % 26) as u8) as char);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    s.iter().rev().collect()
}

fn ref_text(r: usize, c: usize) -> String {
    format!("{}{}", col_name(c), r + 1)
}

/// Réécrit les références d'une formule après l'insertion (`delta` = 1) ou
/// la suppression (`delta` = -1) de la ligne ou colonne `at`.
/// Une référence vers une case supprimée devient `#REF!` ; une plage qui
/// contenait la ligne supprimée rétrécit.
#[cfg(test)]
pub fn shift_refs(formula: &str, axis: Axis, at: usize, delta: i32) -> String {
    shift_refs_ext(formula, axis, at, delta, false)
}

/// Comme `shift_refs`. `after` : la formule se trouve au-delà de la ligne
/// insérée (un total sous une colonne de chiffres). Une plage qui finit
/// juste avant l'insertion s'agrandit alors pour l'inclure : ajouter une
/// ligne sous la dernière ligne d'une somme la fait entrer dans la somme.
pub fn shift_refs_ext(formula: &str, axis: Axis, at: usize, delta: i32, after: bool) -> String {
    let s: Vec<char> = formula.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let idx = |rc: (usize, usize)| if axis == Axis::Row { rc.0 } else { rc.1 };
    let with = |rc: (usize, usize), v: usize| if axis == Axis::Row { (v, rc.1) } else { (rc.0, v) };
    while i < s.len() {
        let prev_ok = i == 0 || !(s[i - 1].is_alphanumeric() || s[i - 1] == '_');
        let mut j = i;
        let first = if prev_ok { parse_ref(&s, &mut j) } else { None };
        let next_ok = |k: usize| !s.get(k).is_some_and(|c| c.is_alphanumeric() || *c == '(' || *c == '_');
        let Some(a) = first.filter(|_| next_ok(j)) else {
            out.push(s[i]);
            i += 1;
            continue;
        };
        // Plage ?
        let mut k = j;
        let second = if s.get(k) == Some(&':') {
            k += 1;
            parse_ref(&s, &mut k).filter(|_| next_ok(k))
        } else {
            None
        };
        match second {
            Some(b) => {
                let (lo, hi) = (idx(a).min(idx(b)), idx(a).max(idx(b)));
                let (lo, hi) = if delta > 0 {
                    let grow = after && hi + 1 == at && hi > lo;
                    (if lo >= at { lo + 1 } else { lo }, if hi >= at || grow { hi + 1 } else { hi })
                } else {
                    let lo2 = if lo > at { lo - 1 } else { lo };
                    let hi2 = if hi >= at && hi > 0 && (hi > at || hi > lo) { hi - 1 } else { hi };
                    if lo == at && hi == at {
                        out.push_str(E_REF);
                        i = k;
                        continue;
                    }
                    (lo2, hi2.max(lo2))
                };
                let (a2, b2) = if idx(a) <= idx(b) { (with(a, lo), with(b, hi)) } else { (with(a, hi), with(b, lo)) };
                out.push_str(&format!("{}:{}", ref_text(a2.0, a2.1), ref_text(b2.0, b2.1)));
                i = k;
            }
            None => {
                let v = idx(a);
                if delta > 0 {
                    let a2 = if v >= at { with(a, v + 1) } else { a };
                    out.push_str(&ref_text(a2.0, a2.1));
                } else if v == at {
                    out.push_str(E_REF);
                } else {
                    let a2 = if v > at { with(a, v - 1) } else { a };
                    out.push_str(&ref_text(a2.0, a2.1));
                }
                i = j;
            }
        }
    }
    out
}

// ---------------------------------------------------------------- Collage

/// Texte tabulé (Excel, Numbers, Google Sheets) → grille. Gère les cases
/// entre guillemets qui contiennent des retours à la ligne.
pub fn parse_tsv(text: &str) -> Vec<Vec<String>> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut chars = text.chars().peekable();
    let mut at_cell_start = true;
    while let Some(c) = chars.next() {
        match c {
            '"' if at_cell_start => {
                // Case entre guillemets : jusqu'au guillemet fermant.
                loop {
                    match chars.next() {
                        Some('"') if chars.peek() == Some(&'"') => {
                            chars.next();
                            cell.push('"');
                        }
                        Some('"') | None => break,
                        Some(x) => cell.push(x),
                    }
                }
                at_cell_start = false;
            }
            '\t' => {
                row.push(std::mem::take(&mut cell));
                at_cell_start = true;
            }
            '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                at_cell_start = true;
            }
            x => {
                cell.push(x);
                at_cell_start = false;
            }
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    let n = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    for r in &mut rows {
        r.resize(n, String::new());
    }
    rows
}

/// Ce texte collé ressemble-t-il à des cases de tableur ?
pub fn looks_tabular(text: &str) -> bool {
    text.contains('\t')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(grid: &[&[&str]]) -> Table {
        Table::from_grid(grid.iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect(), 100.0, 30.0)
    }

    fn shown(t: &Table, r: usize, c: usize) -> String {
        t.evaluate()[r][c].text.clone()
    }

    #[test]
    fn numbers_in_local_formats() {
        assert_eq!(parse_number("1'234.50"), Some(1234.5));
        assert_eq!(parse_number("1 234,50"), Some(1234.5));
        assert_eq!(parse_number("1.234,50"), Some(1234.5));
        assert_eq!(parse_number("1,234.50"), Some(1234.5));
        assert_eq!(parse_number("12,5"), Some(12.5));
        assert_eq!(parse_number("CHF 300.–"), Some(300.0));
        assert_eq!(parse_number("25 %"), Some(0.25));
        assert_eq!(parse_number("-4"), Some(-4.0));
        assert_eq!(parse_number("4K"), None);
        assert_eq!(parse_number("HDMI 2.0"), None);
        assert_eq!(parse_number(""), None);
    }

    #[test]
    fn formatting() {
        assert_eq!(format_num(1234.5), "1'234.50");
        assert_eq!(format_num(1_000_000.0), "1'000'000");
        assert_eq!(format_num(-12.0), "-12");
        assert_eq!(format_num(0.333333), "0.33");
        assert_eq!(format_num(-0.0001), "0.00");
    }

    #[test]
    fn arithmetic_and_refs() {
        let tb = t(&[&["Qté", "Prix", "Total"], &["2", "1'200.00", "=A2*B2"], &["3", "10", "=A3*B3"], &["", "", "=SOMME(C2:C3)"]]);
        assert_eq!(shown(&tb, 1, 2), "2'400");
        assert_eq!(shown(&tb, 3, 2), "2'430");
        // Le nombre tapé garde son écriture.
        assert_eq!(shown(&tb, 1, 1), "1'200.00");
        assert!(tb.evaluate()[1][1].numeric);
        assert!(!tb.evaluate()[0][0].numeric);
    }

    #[test]
    fn functions_and_priorities() {
        let tb = t(&[&["1", "2", "3", "texte"], &["=moyenne(A1:D1)", "=MAX(A1:C1)-min(A1:C1)", "=NB(A1:D1)", "=(1+2)*3-4/2"]]);
        assert_eq!(shown(&tb, 1, 0), "2");
        assert_eq!(shown(&tb, 1, 1), "2");
        assert_eq!(shown(&tb, 1, 2), "3");
        assert_eq!(shown(&tb, 1, 3), "7");
        let tb = t(&[&["=SUM(1;2,5;A2)", "=2,5*2", "=50%*10", "=-A2"], &["4", "", "", ""]]);
        assert_eq!(shown(&tb, 0, 0), "7.50");
        assert_eq!(shown(&tb, 0, 1), "5");
        assert_eq!(shown(&tb, 0, 2), "5");
        assert_eq!(shown(&tb, 0, 3), "-4");
    }

    #[test]
    fn errors() {
        let tb = t(&[&["=1/0", "=B1", "=Z99", "=FOO(1)", "=1+", "=A2+1"], &["abc", "", "", "", "", ""]]);
        let e = tb.evaluate();
        assert_eq!(e[0][0].text, E_DIV);
        assert_eq!(e[0][1].text, E_CYCLE);
        assert_eq!(e[0][2].text, E_REF);
        assert_eq!(e[0][3].text, E_NAME);
        assert_eq!(e[0][4].text, E_SYNTAX);
        assert_eq!(e[0][5].text, E_VALUE);
        assert!(e[0][0].error);
        // Cycle à deux cases.
        let tb = t(&[&["=B1", "=A1", "=A1+1"]]);
        let e = tb.evaluate();
        assert_eq!(e[0][0].text, E_CYCLE);
        assert_eq!(e[0][1].text, E_CYCLE);
        assert_eq!(e[0][2].text, E_CYCLE);
    }

    #[test]
    fn insert_and_delete_rows_rewrite_formulas() {
        assert_eq!(shift_refs("=SOMME(B2:B5)+B6", Axis::Row, 3, 1), "=SOMME(B2:B6)+B7");
        assert_eq!(shift_refs("=SOMME(B2:B5)", Axis::Row, 1, 1), "=SOMME(B3:B6)");
        assert_eq!(shift_refs("=SOMME(B2:B5)", Axis::Row, 5, 1), "=SOMME(B2:B5)");
        assert_eq!(shift_refs("=SOMME(B2:B5)+B3", Axis::Row, 2, -1), "=SOMME(B2:B4)+#REF!");
        assert_eq!(shift_refs("=A1*$C$1", Axis::Col, 1, 1), "=A1*D1");
        assert_eq!(shift_refs("=SOMME(B2:B2)", Axis::Row, 1, -1), "=SOMME(#REF!)");
        // Noms de fonctions intacts.
        assert_eq!(shift_refs("=LOG10(A1)+MAX(A1:A3)", Axis::Row, 0, 1), "=LOG10(A2)+MAX(A2:A4)");

        let mut tb = t(&[&["1", ""], &["2", ""], &["=SOMME(A1:A2)", ""]]);
        // Ligne ajoutée juste au-dessus du total : elle entre dans la somme.
        tb.insert_row(2, 30.0);
        tb.cells[2][0] = "4".into();
        assert_eq!(tb.cells[3][0], "=SOMME(A1:A3)");
        assert_eq!(shown(&tb, 3, 0), "7");
        // Formule au-dessus : rien ne change pour elle.
        assert_eq!(shift_refs_ext("=SOMME(A1:A2)", Axis::Row, 2, 1, false), "=SOMME(A1:A2)");
        tb.delete_row(2);
        assert_eq!(tb.cells[2][0], "=SOMME(A1:A2)");
        tb.insert_row(1, 30.0);
        assert_eq!(tb.cells[3][0], "=SOMME(A1:A3)");
        assert!(tb.delete_row(0));
        assert_eq!(tb.cells[2][0], "=SOMME(A1:A2)");
        assert!(tb.delete_col(1));
        assert!(!tb.delete_col(0), "la dernière colonne reste");
        assert_eq!(tb.cols.len(), 1);
    }

    #[test]
    fn tsv_from_spreadsheets() {
        let g = parse_tsv("Appareil\tQté\r\nCaméra\t3\r\n\"Note\nsur deux lignes\"\t\"dit \"\"oui\"\"\"\r\n");
        assert_eq!(g, vec![vec!["Appareil", "Qté"], vec!["Caméra", "3"], vec!["Note\nsur deux lignes", "dit \"oui\""]]);
        let g = parse_tsv("a\tb\tc\nd");
        assert_eq!(g[1], vec!["d", "", ""]);
        assert!(looks_tabular("a\tb"));
        assert!(!looks_tabular("une phrase\nune autre"));
        let tb = Table::from_grid(g, 100.0, 30.0);
        assert_eq!(tb.to_tsv(), "a\tb\tc\nd\t\t");
    }

    #[test]
    fn geometry() {
        let mut tb = Table::new(2, 3, 100.0, 30.0);
        tb.cols[1] = 50.0;
        let o = pos2(10.0, 20.0);
        assert_eq!(tb.size(), vec2(250.0, 60.0));
        assert_eq!(tb.cell_rect(o, 1, 2), Rect::from_min_size(pos2(160.0, 50.0), vec2(100.0, 30.0)));
        assert_eq!(tb.cell_at(o, pos2(165.0, 55.0)), Some((1, 2)));
        assert_eq!(tb.cell_at(o, pos2(300.0, 55.0)), None);
        assert_eq!(tb.col_border_at(o, pos2(161.0, 30.0), 3.0), Some(1));
        tb.paste_at(1, 2, &[vec!["x".into(), "y".into()], vec!["z".into(), "w".into()]], 80.0, 30.0);
        assert_eq!((tb.n_rows(), tb.n_cols()), (3, 4));
        assert_eq!(tb.cells[2][3], "w");
        assert_eq!(col_name(0), "A");
        assert_eq!(col_name(27), "AB");
    }
}
