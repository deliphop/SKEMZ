//! Images importées : lecture (PNG, JPEG, SVG) et préparation pour l'écran.
//!
//! Les octets d'origine sont gardés tels quels dans le fichier .board : un
//! logo SVG reste vectoriel jusque dans le PDF. Seules les très grandes
//! images matricielles sont réduites, pour que le fichier reste léger.

use crate::board::Asset;
use base64::Engine;
use egui::{ColorImage, Vec2, vec2};
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// Plus grand côté conservé pour une image matricielle importée.
const MAX_IMPORT_PX: u32 = 3000;
/// Plus grande texture envoyée à la carte graphique.
pub const MAX_TEXTURE_PX: u32 = 4096;

pub const EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "svg"];

#[derive(Debug)]
pub struct Imported {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    /// Taille naturelle, en pixels (ou unités SVG).
    pub size: Vec2,
}

fn svg_options() -> usvg::Options<'static> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    // Les textes d'un logo SVG utilisent nos polices, jamais une ressource réseau.
    safe_svg_options(DB.get_or_init(|| Arc::new(crate::fonts::database())).clone())
}

/// Options SVG sûres : seules les images incluses dans le fichier lui-même
/// (`data:`) sont lues. Par défaut, usvg ouvrirait aussi un chemin du disque
/// (`<image href="/Users/…/photo.jpg">`) : un .board piégé pourrait alors
/// afficher, puis glisser dans un PDF exporté, une image de l'ordinateur.
pub fn safe_svg_options(fontdb: Arc<usvg::fontdb::Database>) -> usvg::Options<'static> {
    let mut opt = usvg::Options { fontdb, ..Default::default() };
    opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
    opt
}

fn is_svg(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_ascii_lowercase();
    head.contains("<svg") || (head.trim_start().starts_with("<?xml") && head.contains("svg"))
}

/// Lit une image depuis des octets (extension ignorée : on regarde le contenu).
pub fn import_bytes(bytes: Vec<u8>) -> Result<Imported, String> {
    if is_svg(&bytes) {
        let tree = usvg::Tree::from_data(&bytes, &svg_options()).map_err(|e| format!("SVG illisible : {e}"))?;
        let s = tree.size();
        return Ok(Imported { bytes, mime: "image/svg+xml", size: vec2(s.width(), s.height()) });
    }
    let format = image::guess_format(&bytes).map_err(|_| "Format d'image non reconnu (PNG, JPEG ou SVG).".to_string())?;
    let mime = match format {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        _ => return Err("Format d'image non pris en charge (PNG, JPEG ou SVG).".into()),
    };
    let img = image::load_from_memory_with_format(&bytes, format).map_err(|e| format!("Image illisible : {e}"))?;
    let (w, h) = (img.width(), img.height());
    if w.max(h) <= MAX_IMPORT_PX {
        return Ok(Imported { bytes, mime, size: vec2(w as f32, h as f32) });
    }
    // Trop grande : on la réduit, dans le même format.
    let small = img.resize(MAX_IMPORT_PX, MAX_IMPORT_PX, image::imageops::FilterType::Lanczos3);
    let mut out = std::io::Cursor::new(Vec::new());
    small.write_to(&mut out, format).map_err(|e| format!("Réduction impossible : {e}"))?;
    Ok(Imported { bytes: out.into_inner(), mime, size: vec2(small.width() as f32, small.height() as f32) })
}

pub fn import_file(path: &Path) -> Result<Imported, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Impossible de lire {} : {e}", path.display()))?;
    import_bytes(bytes)
}

pub fn has_image_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

pub fn asset_bytes(asset: &Asset) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD.decode(asset.data.as_bytes()).map_err(|e| format!("Image corrompue : {e}"))
}

pub fn is_vector(asset: &Asset) -> bool {
    asset.mime == "image/svg+xml"
}

/// Image prête pour l'écran. Les SVG sont rendus à `px` pixels sur leur plus
/// grand côté ; les images matricielles gardent leur taille (bornée).
pub fn rasterize(asset: &Asset, px: u32) -> Result<ColorImage, String> {
    rasterize_bytes(&asset_bytes(asset)?, is_vector(asset), px)
}

/// Comme `rasterize`, depuis les octets d'un fichier (vignettes de la bibliothèque).
pub fn rasterize_bytes(bytes: &[u8], svg: bool, px: u32) -> Result<ColorImage, String> {
    if svg {
        let tree = usvg::Tree::from_data(bytes, &svg_options()).map_err(|e| format!("SVG illisible : {e}"))?;
        let s = tree.size();
        let scale = px.clamp(16, MAX_TEXTURE_PX) as f32 / s.width().max(s.height()).max(1.0);
        let (w, h) = ((s.width() * scale).ceil().max(1.0) as u32, (s.height() * scale).ceil().max(1.0) as u32);
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).ok_or("SVG vide")?;
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
        return Ok(ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixmap.data()));
    }
    let mut img = image::load_from_memory(bytes).map_err(|e| format!("Image illisible : {e}"))?;
    let limit = px.clamp(16, MAX_TEXTURE_PX);
    if img.width().max(img.height()) > limit {
        img = img.resize(limit, limit, image::imageops::FilterType::Triangle);
    }
    let rgba = img.to_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// Taille d'affichage initiale : taille naturelle, ramenée à `max` au plus.
pub fn initial_size(natural: Vec2, max: f32) -> Vec2 {
    let n = vec2(natural.x.max(1.0), natural.y.max(1.0));
    let k = (max / n.x.max(n.y)).min(1.0);
    n * k
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn png_bytes(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    pub const LOGO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40" viewBox="0 0 120 40">
        <rect width="120" height="40" rx="6" fill="#1e1e1e"/>
        <circle cx="20" cy="20" r="10" fill="#f5a623"/>
        <text x="38" y="27" font-family="Inter" font-weight="700" font-size="18" fill="#ffffff">LOGO</text>
    </svg>"##;

    #[test]
    fn png_keeps_its_bytes_and_size() {
        let bytes = png_bytes(64, 32);
        let im = import_bytes(bytes.clone()).unwrap();
        assert_eq!(im.mime, "image/png");
        assert_eq!(im.size, vec2(64., 32.));
        assert_eq!(im.bytes, bytes);
    }

    #[test]
    fn huge_images_are_downscaled() {
        let im = import_bytes(png_bytes(3600, 1200)).unwrap();
        assert_eq!(im.size, vec2(3000., 1000.));
    }

    #[test]
    fn svg_is_detected_and_rasterized() {
        let im = import_bytes(LOGO_SVG.as_bytes().to_vec()).unwrap();
        assert_eq!(im.mime, "image/svg+xml");
        assert_eq!(im.size, vec2(120., 40.));
        let asset = Asset { mime: im.mime.into(), data: base64::engine::general_purpose::STANDARD.encode(&im.bytes).into() };
        let img = rasterize(&asset, 480).unwrap();
        assert_eq!(img.size, [480, 160]);
        // Le cercle orange est bien dessiné (pas une image vide).
        let px = img.pixels[(80 * 480 + 80) as usize];
        assert!(px.r() > 200 && px.g() > 120 && px.b() < 80, "{px:?}");
    }

    #[test]
    fn garbage_is_rejected_with_a_message() {
        assert!(import_bytes(b"pas une image".to_vec()).unwrap_err().contains("non reconnu"));
    }

    #[test]
    fn initial_size_never_upscales() {
        assert_eq!(initial_size(vec2(100., 50.), 400.), vec2(100., 50.));
        assert_eq!(initial_size(vec2(1000., 500.), 400.), vec2(400., 200.));
    }

    #[test]
    fn svg_never_reads_files_from_disk() {
        let dir = std::env::temp_dir().join(format!("skemz-href-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let secret = dir.join("secret.png");
        let mut img = image::RgbaImage::new(4, 4);
        for p in img.pixels_mut() {
            *p = image::Rgba([255, 0, 0, 255]);
        }
        img.save(&secret).unwrap();
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4" height="4"><image width="4" height="4" xlink:href="{}"/></svg>"#, secret.display());
        let out = rasterize_bytes(svg.as_bytes(), true, 4).unwrap();
        assert!(out.pixels.iter().all(|c| c.a() == 0), "l'image du disque ne doit pas apparaître");
    }
}
