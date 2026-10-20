//! Polices embarquées (licence SIL OFL, voir assets/fonts/*-LICENSE*).
//!
//! Les mêmes fichiers servent à l'écran (egui) et à l'export PDF (fontdb),
//! pour que le PDF ressemble exactement à ce qu'on voit.

use egui::{FontData, FontDefinitions, FontFamily};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FontChoice {
    #[default]
    Inter,
    Poppins,
    Serif,
    Mono,
}

macro_rules! font {
    ($f:literal) => {
        include_bytes!(concat!("../assets/fonts/", $f))
    };
}

/// [normal, gras, italique, gras italique]
type Faces = [&'static [u8]; 4];

const INTER: Faces = [font!("Inter-Regular.ttf"), font!("Inter-Bold.ttf"), font!("Inter-Italic.ttf"), font!("Inter-BoldItalic.ttf")];
const POPPINS: Faces =
    [font!("Poppins-Regular.ttf"), font!("Poppins-Bold.ttf"), font!("Poppins-Italic.ttf"), font!("Poppins-BoldItalic.ttf")];
const SERIF: Faces = [
    font!("SourceSerif4-Regular.ttf"),
    font!("SourceSerif4-Bold.ttf"),
    font!("SourceSerif4-Italic.ttf"),
    font!("SourceSerif4-BoldItalic.ttf"),
];
const MONO: Faces = [
    font!("JetBrainsMono-Regular.ttf"),
    font!("JetBrainsMono-Bold.ttf"),
    font!("JetBrainsMono-Italic.ttf"),
    font!("JetBrainsMono-BoldItalic.ttf"),
];

fn face_index(bold: bool, italic: bool) -> usize {
    usize::from(bold) + 2 * usize::from(italic)
}

impl FontChoice {
    pub const ALL: [FontChoice; 4] = [FontChoice::Inter, FontChoice::Poppins, FontChoice::Serif, FontChoice::Mono];

    pub fn label(self) -> &'static str {
        match self {
            FontChoice::Inter => "Inter",
            FontChoice::Poppins => "Poppins",
            FontChoice::Serif => "Source Serif",
            FontChoice::Mono => "JetBrains Mono",
        }
    }

    /// Nom de famille inscrit dans les fichiers (utilisé par le PDF).
    pub fn family_name(self) -> &'static str {
        match self {
            FontChoice::Inter => "Inter",
            FontChoice::Poppins => "Poppins",
            FontChoice::Serif => "Source Serif 4",
            FontChoice::Mono => "JetBrains Mono",
        }
    }

    fn faces(self) -> &'static Faces {
        match self {
            FontChoice::Inter => &INTER,
            FontChoice::Poppins => &POPPINS,
            FontChoice::Serif => &SERIF,
            FontChoice::Mono => &MONO,
        }
    }

    fn key(self, bold: bool, italic: bool) -> String {
        const SUFFIX: [&str; 4] = ["r", "b", "i", "bi"];
        format!("{}-{}", self.label(), SUFFIX[face_index(bold, italic)])
    }

    /// Famille egui correspondant à cette police et ce style.
    pub fn family(self, bold: bool, italic: bool) -> FontFamily {
        FontFamily::Name(self.key(bold, italic).into())
    }
}

/// La police (dans ce style) a-t-elle un dessin pour `c` ?
pub fn has_glyph(choice: FontChoice, bold: bool, italic: bool, c: char) -> bool {
    use std::sync::OnceLock;
    static FACES: OnceLock<Vec<ttf_parser::Face<'static>>> = OnceLock::new();
    let faces = FACES.get_or_init(|| {
        FontChoice::ALL
            .iter()
            .flat_map(|f| f.faces().iter())
            .map(|data| ttf_parser::Face::parse(data, 0).expect("police embarquée valide"))
            .collect()
    });
    let i = FontChoice::ALL.iter().position(|f| *f == choice).unwrap_or(0) * 4 + face_index(bold, italic);
    faces[i].glyph_index(c).is_some()
}

/// Installe les polices dans egui. Inter devient aussi la police de l'interface.
pub fn install(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    // Polices de secours d'egui (symboles, émojis), utilisées si un caractère manque.
    let fallback = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for choice in FontChoice::ALL {
        for (i, data) in choice.faces().iter().enumerate() {
            let (bold, italic) = (i % 2 == 1, i >= 2);
            let key = choice.key(bold, italic);
            defs.font_data.insert(key.clone(), Arc::new(FontData::from_static(data)));
            // Poppins ne couvre ni le grec ni le cyrillique : Inter prend le relais.
            let mut chain = vec![key];
            if choice != FontChoice::Inter {
                chain.push(FontChoice::Inter.key(bold, italic));
            }
            chain.extend(fallback.iter().cloned());
            defs.families.insert(choice.family(bold, italic), chain);
        }
    }
    let ui_chain = defs.families.get(&FontChoice::Inter.family(false, false)).cloned().unwrap_or_default();
    defs.families.insert(FontFamily::Proportional, ui_chain);
    ctx.set_fonts(defs);
}

/// Base de polices pour l'export (aucune police système : rendu identique partout).
pub fn database() -> usvg::fontdb::Database {
    let mut db = usvg::fontdb::Database::new();
    for choice in FontChoice::ALL {
        for data in choice.faces() {
            db.load_font_data(data.to_vec());
        }
    }
    db.set_sans_serif_family(FontChoice::Inter.family_name());
    db.set_serif_family(FontChoice::Serif.family_name());
    db.set_monospace_family(FontChoice::Mono.family_name());
    db
}

#[cfg(test)]
mod tests {
    use super::*;
    use usvg::fontdb::{Family, Query, Stretch, Style, Weight};

    /// Chaque combinaison police × gras × italique doit retrouver, par son nom,
    /// exactement le fichier attendu. Sinon le PDF afficherait une autre police.
    #[test]
    fn coverage_matches_reality() {
        assert!(has_glyph(FontChoice::Serif, true, false, 'a'));
        assert!(!has_glyph(FontChoice::Serif, true, false, '◦'), "Source Serif n'a pas de puce creuse");
        assert!(has_glyph(FontChoice::Inter, true, false, '◦'));
    }

    #[test]
    fn export_finds_each_exact_face_by_name() {
        let db = database();
        for choice in FontChoice::ALL {
            for bold in [false, true] {
                for italic in [false, true] {
                    let q = Query {
                        families: &[Family::Name(choice.family_name())],
                        weight: if bold { Weight::BOLD } else { Weight::NORMAL },
                        stretch: Stretch::Normal,
                        style: if italic { Style::Italic } else { Style::Normal },
                    };
                    let id = db.query(&q).unwrap_or_else(|| panic!("{} introuvable", choice.family_name()));
                    let expected = choice.faces()[face_index(bold, italic)];
                    let same = db.with_face_data(id, |data, _| data == expected).unwrap();
                    assert!(same, "{} gras={bold} italique={italic} : mauvais fichier", choice.label());
                }
            }
        }
    }
}
