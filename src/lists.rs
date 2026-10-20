//! Listes à puces et numérotées dans le texte des formes.
//!
//! Le texte reste du texte brut : une puce est le caractère « • » (puis « ◦ »
//! et « ▪ » aux niveaux suivants), un numéro est « 1. ». Un niveau
//! d'indentation vaut 4 espaces. Ce qu'on voit en édition est donc
//! exactement ce qui s'affiche et ce qui part dans le PDF.
//!
//! Toutes les positions sont des indices de caractères (pas d'octets),
//! comme les curseurs d'egui.

pub const INDENT: &str = "    ";
const INDENT_W: usize = 4;
pub const MAX_LEVEL: usize = 4;
const BULLETS: [char; 3] = ['•', '◦', '▪'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    Bullet,
    Number,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marker {
    Bullet,
    Number(usize),
}

/// Découpage d'une ligne : espaces, marqueur éventuel, contenu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Line {
    spaces: usize,
    marker: Option<Marker>,
    /// Indice (dans la ligne) du premier caractère du contenu.
    content: usize,
}

impl Line {
    fn level(&self) -> usize {
        self.spaces / INDENT_W
    }
}

fn bullet_for(level: usize) -> char {
    BULLETS[level % BULLETS.len()]
}

fn parse(line: &str) -> Line {
    let chars: Vec<char> = line.chars().collect();
    let spaces = chars.iter().take_while(|c| **c == ' ').count();
    let rest = &chars[spaces..];
    if rest.len() >= 2 && BULLETS.contains(&rest[0]) && rest[1] == ' ' {
        return Line { spaces, marker: Some(Marker::Bullet), content: spaces + 2 };
    }
    let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
    if (1..=4).contains(&digits) && rest.get(digits) == Some(&'.') && rest.get(digits + 1) == Some(&' ') {
        let n: usize = rest[..digits].iter().collect::<String>().parse().unwrap_or(1);
        return Line { spaces, marker: Some(Marker::Number(n)), content: spaces + digits + 2 };
    }
    Line { spaces, marker: None, content: spaces }
}

fn prefix(level: usize, marker: Option<Marker>) -> String {
    let mut s = INDENT.repeat(level);
    match marker {
        Some(Marker::Bullet) => {
            s.push(bullet_for(level));
            s.push(' ');
        }
        Some(Marker::Number(n)) => s.push_str(&format!("{n}. ")),
        None => {}
    }
    s
}

/// Texte découpé en lignes, avec conversion position <-> (ligne, colonne).
struct Doc {
    lines: Vec<String>,
}

impl Doc {
    fn new(text: &str) -> Self {
        Doc { lines: text.split('\n').map(str::to_owned).collect() }
    }

    fn text(&self) -> String {
        self.lines.join("\n")
    }

    fn len(&self, i: usize) -> usize {
        self.lines[i].chars().count()
    }

    fn line_start(&self, i: usize) -> usize {
        (0..i).map(|k| self.len(k) + 1).sum()
    }

    fn locate(&self, pos: usize) -> (usize, usize) {
        let mut start = 0;
        for i in 0..self.lines.len() {
            let len = self.len(i);
            if pos <= start + len {
                return (i, pos - start);
            }
            start += len + 1;
        }
        let last = self.lines.len() - 1;
        (last, self.len(last))
    }

    /// Remplace les `old` premiers caractères de la ligne `i` par `new`.
    /// Renvoie la variation de longueur.
    fn replace_prefix(&mut self, i: usize, old: usize, new: &str) -> isize {
        let rest: String = self.lines[i].chars().skip(old).collect();
        self.lines[i] = format!("{new}{rest}");
        new.chars().count() as isize - old as isize
    }
}

fn shift(pos: usize, delta: isize) -> usize {
    (pos as isize + delta).max(0) as usize
}

/// Supprime la sélection [a, b) et renvoie la position du curseur.
fn delete_range(text: &str, a: usize, b: usize) -> (String, usize) {
    let (a, b) = (a.min(b), a.max(b));
    let s: String = text.chars().take(a).chain(text.chars().skip(b)).collect();
    (s, a)
}

fn insert_at(text: &str, pos: usize, ins: &str) -> String {
    text.chars().take(pos).chain(ins.chars()).chain(text.chars().skip(pos)).collect()
}

/// Touche Entrée. Prolonge la liste, ou en sort sur un élément vide.
pub fn enter(text: &str, sel: (usize, usize)) -> (String, usize) {
    let (text, cursor) = delete_range(text, sel.0, sel.1);
    let doc = Doc::new(&text);
    let (i, col) = doc.locate(cursor);
    let line = parse(&doc.lines[i]);
    let empty_item = line.marker.is_some() && line.content >= doc.len(i);

    if empty_item {
        let mut doc = doc;
        let start = doc.line_start(i);
        if line.level() > 0 {
            // Élément vide en retrait : on remonte d'un niveau.
            let marker = match line.marker {
                Some(Marker::Bullet) => Some(Marker::Bullet),
                _ => Some(Marker::Number(1)),
            };
            doc.replace_prefix(i, line.content, &prefix(line.level() - 1, marker));
        } else {
            // Élément vide au premier niveau : on sort de la liste.
            doc.replace_prefix(i, line.content, "");
        }
        let end = start + doc.len(i);
        return renumber(&doc.text(), end);
    }

    let continuation = match line.marker {
        Some(m) if col >= line.content => {
            let next = match m {
                Marker::Bullet => Marker::Bullet,
                Marker::Number(n) => Marker::Number(n + 1),
            };
            prefix(line.level(), Some(next))
        }
        // Curseur dans le marqueur : simple saut de ligne avant l'élément.
        Some(_) => String::new(),
        None => " ".repeat(line.spaces.min(col)),
    };
    let ins = format!("\n{continuation}");
    let new = insert_at(&text, cursor, &ins);
    renumber(&new, cursor + ins.chars().count())
}

/// Tab (ou Maj+Tab si `outdent`) sur toutes les lignes touchées par la sélection.
pub fn tab(text: &str, sel: (usize, usize), outdent: bool) -> (String, (usize, usize)) {
    let mut doc = Doc::new(text);
    let (a, b) = (sel.0.min(sel.1), sel.0.max(sel.1));
    let (first, _) = doc.locate(a);
    let (last, _) = doc.locate(b);
    let mut deltas = vec![0isize; doc.lines.len()];
    for (i, delta) in deltas.iter_mut().enumerate().take(last + 1).skip(first) {
        let line = parse(&doc.lines[i]);
        let level = line.level();
        let new_level = if outdent { level.saturating_sub(1) } else { (level + 1).min(MAX_LEVEL) };
        if new_level == level && line.spaces == level * INDENT_W {
            continue;
        }
        let marker = match line.marker {
            Some(Marker::Number(_)) => Some(Marker::Number(1)),
            m => m,
        };
        *delta = doc.replace_prefix(i, line.content, &prefix(new_level, marker));
    }
    let map = |p: usize| {
        let (i, col) = doc_locate_old(text, p);
        let before: isize = deltas[..i].iter().sum();
        let start = shift(Doc::new(text).line_start(i), before);
        start + shift(col, deltas[i])
    };
    let (na, nb) = (map(sel.0), map(sel.1));
    let new_text = doc.text();
    let (renumbered, na2) = renumber(&new_text, na);
    let (_, nb2) = renumber(&new_text, nb);
    (renumbered, (na2, nb2))
}

fn doc_locate_old(text: &str, p: usize) -> (usize, usize) {
    Doc::new(text).locate(p)
}

/// À appeler après une frappe : « - » ou « * » suivis d'une espace en début
/// de ligne deviennent une puce ; « 1. » devient une liste numérotée.
pub fn autoformat(text: &str, cursor: usize) -> Option<(String, usize)> {
    let mut doc = Doc::new(text);
    let (i, col) = doc.locate(cursor);
    let chars: Vec<char> = doc.lines[i].chars().collect();
    let spaces = chars.iter().take_while(|c| **c == ' ').count();
    if col != spaces + 2 || chars.len() < spaces + 2 {
        return None;
    }
    if !matches!(chars[spaces], '-' | '*') || chars[spaces + 1] != ' ' {
        return None;
    }
    let level = spaces / INDENT_W;
    let delta = doc.replace_prefix(i, spaces + 2, &prefix(level, Some(Marker::Bullet)));
    Some((doc.text(), shift(cursor, delta)))
}

/// Bouton de la barre : met en liste (ou retire la liste) les lignes de la sélection.
pub fn toggle(text: &str, sel: (usize, usize), kind: ListKind) -> (String, (usize, usize)) {
    let mut doc = Doc::new(text);
    let (a, b) = (sel.0.min(sel.1), sel.0.max(sel.1));
    let (first, _) = doc.locate(a);
    let (last, _) = doc.locate(b);
    let is_kind = |l: &Line| {
        matches!((l.marker, kind), (Some(Marker::Bullet), ListKind::Bullet) | (Some(Marker::Number(_)), ListKind::Number))
    };
    let all = (first..=last).all(|i| is_kind(&parse(&doc.lines[i])));
    for i in first..=last {
        let line = parse(&doc.lines[i]);
        let marker = match (all, kind) {
            (true, _) => None,
            (false, ListKind::Bullet) => Some(Marker::Bullet),
            (false, ListKind::Number) => Some(Marker::Number(1)),
        };
        doc.replace_prefix(i, line.content, &prefix(line.level(), marker));
    }
    let new = doc.text();
    // La sélection couvre les lignes entières touchées.
    let start = doc.line_start(first);
    let end = doc.line_start(last) + doc.len(last);
    let (renumbered, end2) = renumber(&new, end);
    (renumbered, (start, end2))
}

/// Les lignes de la sélection sont-elles toutes une liste de ce type ?
pub fn is_list(text: &str, sel: (usize, usize), kind: ListKind) -> bool {
    let doc = Doc::new(text);
    let (first, _) = doc.locate(sel.0.min(sel.1));
    let (last, _) = doc.locate(sel.0.max(sel.1));
    (first..=last).all(|i| {
        matches!(
            (parse(&doc.lines[i]).marker, kind),
            (Some(Marker::Bullet), ListKind::Bullet) | (Some(Marker::Number(_)), ListKind::Number)
        )
    })
}

/// Renumérote les listes numérotées et ajuste les puces au niveau.
/// Renvoie le texte et la nouvelle position de `cursor`.
pub fn renumber(text: &str, cursor: usize) -> (String, usize) {
    let mut doc = Doc::new(text);
    let (ci, ccol) = doc.locate(cursor);
    let mut counters = [0usize; MAX_LEVEL + 1];
    let mut cursor_delta: isize = 0;
    for i in 0..doc.lines.len() {
        let line = parse(&doc.lines[i]);
        let level = line.level().min(MAX_LEVEL);
        let wanted = match line.marker {
            None => {
                if line.spaces == 0 || doc.lines[i].trim().is_empty() {
                    counters = [0; MAX_LEVEL + 1];
                }
                continue;
            }
            Some(Marker::Bullet) => {
                counters[level] = 0;
                Marker::Bullet
            }
            Some(Marker::Number(_)) => {
                counters[level] += 1;
                Marker::Number(counters[level])
            }
        };
        for c in counters.iter_mut().skip(level + 1) {
            *c = 0;
        }
        let p = prefix(level, Some(wanted));
        let old: String = doc.lines[i].chars().take(line.content).collect();
        if p != old {
            let d = doc.replace_prefix(i, line.content, &p);
            if i < ci || (i == ci && ccol >= line.content) {
                cursor_delta += d;
            }
        }
    }
    (doc.text(), shift(cursor, cursor_delta))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// « | » marque le curseur dans les chaînes de test.
    fn split(s: &str) -> (String, usize) {
        let pos = s.chars().position(|c| c == '|').expect("curseur manquant");
        (s.replace('|', ""), pos)
    }

    fn join(text: &str, cursor: usize) -> String {
        insert_at(text, cursor, "|")
    }

    fn press_enter(s: &str) -> String {
        let (t, c) = split(s);
        let (t2, c2) = enter(&t, (c, c));
        join(&t2, c2)
    }

    #[test]
    fn enter_continues_bullets() {
        assert_eq!(press_enter("• café|"), "• café\n• |");
    }

    #[test]
    fn enter_continues_numbers_and_renumbers_below() {
        assert_eq!(press_enter("1. un|\n2. deux"), "1. un\n2. |\n3. deux");
    }

    #[test]
    fn enter_on_empty_item_leaves_the_list() {
        assert_eq!(press_enter("• a\n• |"), "• a\n|");
    }

    #[test]
    fn enter_on_empty_nested_item_outdents() {
        assert_eq!(press_enter("• a\n    ◦ |"), "• a\n• |");
    }

    #[test]
    fn enter_keeps_plain_indentation() {
        assert_eq!(press_enter("    texte|"), "    texte\n    |");
        assert_eq!(press_enter("texte|"), "texte\n|");
    }

    #[test]
    fn enter_splits_an_item() {
        assert_eq!(press_enter("• avant|après"), "• avant\n• |après");
    }

    #[test]
    fn enter_replaces_the_selection() {
        let (t, c2) = enter("• abcdef", (4, 7));
        assert_eq!(join(&t, c2), "• ab\n• |f");
    }

    #[test]
    fn tab_nests_and_changes_bullet() {
        let (t, sel) = tab("• a\n• b", (6, 6), false);
        assert_eq!(t, "• a\n    ◦ b");
        assert_eq!(sel, (10, 10), "le curseur reste après le « b »");
        let (t, _) = tab(&t, (10, 10), true);
        assert_eq!(t, "• a\n• b");
    }

    #[test]
    fn tab_on_numbers_restarts_at_one_in_the_sublevel() {
        let (t, _) = tab("1. a\n2. b\n3. c", (8, 8), false);
        assert_eq!(t, "1. a\n    1. b\n2. c");
    }

    #[test]
    fn tab_on_a_multi_line_selection() {
        let (t, _) = tab("• a\n• b\n• c", (0, 9), false);
        assert_eq!(t, "    ◦ a\n    ◦ b\n    ◦ c");
    }

    #[test]
    fn tab_is_capped() {
        let deep = format!("{}• x", INDENT.repeat(MAX_LEVEL));
        let (t, _) = tab(&deep, (0, 0), false);
        assert_eq!(parse(&t).level(), MAX_LEVEL);
    }

    #[test]
    fn dash_becomes_a_bullet() {
        let (t, c) = autoformat("- ", 2).unwrap();
        assert_eq!(join(&t, c), "• |");
        let (t, c) = autoformat("x\n    * ", 8).unwrap();
        assert_eq!(join(&t, c), "x\n    ◦ |");
        assert!(autoformat("a - ", 4).is_none(), "seulement en début de ligne");
        assert!(autoformat("- x", 3).is_none(), "seulement juste après le tiret");
    }

    #[test]
    fn toggle_lists_on_and_off() {
        let (t, _) = toggle("a\nb", (0, 3), ListKind::Number);
        assert_eq!(t, "1. a\n2. b");
        assert!(is_list(&t, (0, 0), ListKind::Number));
        let (t, _) = toggle(&t, (0, 9), ListKind::Number);
        assert_eq!(t, "a\nb");
        let (t, _) = toggle("1. a\n2. b", (0, 9), ListKind::Bullet);
        assert_eq!(t, "• a\n• b");
    }

    #[test]
    fn renumber_fixes_gaps_and_tracks_the_cursor() {
        let text = "1. a\n5. b\n9. c";
        let (t, c) = renumber(text, 14);
        assert_eq!(t, "1. a\n2. b\n3. c");
        assert_eq!(c, 14);
        let long: String = (1..=11).map(|i| format!("1. x{i}")).collect::<Vec<_>>().join("\n");
        let end = long.chars().count();
        let (t, c) = renumber(&long, end);
        assert!(t.ends_with("11. x11"));
        assert_eq!(c, t.chars().count(), "le curseur suit le « 10. » et « 11. » plus longs");
    }

    #[test]
    fn plain_line_breaks_numbering() {
        let (t, _) = renumber("1. a\n2. b\ntexte\n7. c", 0);
        assert_eq!(t, "1. a\n2. b\ntexte\n1. c");
    }

    #[test]
    fn unicode_positions_are_chars_not_bytes() {
        assert_eq!(press_enter("• éèàç|"), "• éèàç\n• |");
    }
}
