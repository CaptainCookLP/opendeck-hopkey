//! Macht aus jedem Bildformat ein quadratisches PNG, das auf der dunklen Taste gut aussieht.
//! SVGs werden hier gerendert, damit das Ergebnis nicht vom Browser in OpenDeck abhaengt.

use base64::Engine;
use image::{imageops::FilterType, ImageFormat, ImageReader, Rgba, RgbaImage};
use resvg::{tiny_skia, usvg};
use std::io::Cursor;

/// Doppelte Anzeigegroesse, damit das Symbol auch auf hochaufloesenden Tasten scharf bleibt.
pub const SIZE: u32 = 208;
/// Ecken von Symbolen, die ihre Flaeche ganz ausfuellen
const RADIUS: f32 = SIZE as f32 * 0.2;
/// Groessere Bilder sind keine Symbole, sondern Speicherfresser.
const MAX_SIDE: u32 = 4096;

pub fn data_uri(png: &[u8]) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(png);
    format!("data:image/png;base64,{b64}")
}

fn svg(bytes: &[u8]) -> Option<RgbaImage> {
    let options = usvg::Options {
        // Verweise auf andere Dateien nicht laden, das SVG stammt aus dem Internet.
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_data(bytes, &options).ok()?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let side = SIZE as f32;
    let scale = side / w.max(h);
    let place = tiny_skia::Transform::from_scale(scale, scale)
        .post_translate((side - w * scale) / 2.0, (side - h * scale) / 2.0);
    let mut map = tiny_skia::Pixmap::new(SIZE, SIZE)?;
    resvg::render(&tree, place, &mut map.as_mut());
    let mut out = RgbaImage::new(SIZE, SIZE);
    for (to, from) in out.pixels_mut().zip(map.pixels()) {
        let c = from.demultiply();
        *to = Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Some(out)
}

fn raster(bytes: &[u8]) -> Option<RgbaImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    if img.width() < 8 || img.height() < 8 {
        return None; // Zaehlpixel statt Symbol
    }
    let img = img.resize(SIZE, SIZE, FilterType::CatmullRom).to_rgba8();
    let mut out = RgbaImage::new(SIZE, SIZE);
    let (x, y) = ((SIZE - img.width()) / 2, (SIZE - img.height()) / 2);
    image::imageops::replace(&mut out, &img, x.into(), y.into());
    Some(out)
}

/// Deckkraft eines Quadrats mit runden Ecken an dieser Stelle, 0 bis 1.
fn rounded(x: u32, y: u32) -> f32 {
    let half = SIZE as f32 / 2.0;
    let d = |v: u32| ((v as f32 + 0.5 - half).abs() - (half - RADIUS)).max(0.0);
    (RADIUS - d(x).hypot(d(y)) + 0.5).clamp(0.0, 1.0)
}

/// Anteil sichtbarer Pixel und deren mittlere Helligkeit, beides 0 bis 1.
fn measure(img: &RgbaImage) -> (f32, f32) {
    let (mut alpha, mut light) = (0.0, 0.0);
    for Rgba([r, g, b, a]) in img.pixels() {
        let a = f32::from(*a) / 255.0;
        alpha += a;
        light += a * (0.299 * f32::from(*r) + 0.587 * f32::from(*g) + 0.114 * f32::from(*b));
    }
    (alpha / (SIZE * SIZE) as f32, light / alpha.max(1.0) / 255.0)
}

/// Dunkle Symbole wie das von GitHub waeren auf der Taste unsichtbar: helle Flaeche dahinter.
fn on_plate(img: &RgbaImage) -> RgbaImage {
    let inner = SIZE * 3 / 4;
    let small = image::imageops::resize(img, inner, inner, FilterType::CatmullRom);
    let mut out = RgbaImage::from_fn(SIZE, SIZE, |x, y| {
        Rgba([242, 244, 247, (rounded(x, y) * 255.0) as u8])
    });
    let at = i64::from((SIZE - inner) / 2);
    image::imageops::overlay(&mut out, &small, at, at);
    out
}

/// PNG in Einheitsgroesse; `None`, wenn das kein brauchbares Bild ist.
pub fn normalize(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut img = raster(bytes).or_else(|| svg(bytes))?;
    let (coverage, light) = measure(&img);
    if coverage < 0.01 {
        return None;
    }
    let last = SIZE - 1;
    let filled = [(0, 0), (last, 0), (0, last), (last, last)]
        .iter()
        .all(|&(x, y)| img.get_pixel(x, y).0[3] > 200);
    if filled {
        for (x, y, p) in img.enumerate_pixels_mut() {
            p.0[3] = (f32::from(p.0[3]) * rounded(x, y)) as u8;
        }
    } else if light < 0.25 {
        img = on_plate(&img);
    }
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(png: Vec<u8>) -> RgbaImage {
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (SIZE, SIZE));
        img
    }

    fn encode(img: RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn full_icons_get_round_corners() {
        for format in [ImageFormat::Png, ImageFormat::Ico, ImageFormat::WebP] {
            let red = RgbaImage::from_pixel(32, 32, Rgba([200, 0, 0, 255]));
            let img = decode(normalize(&encode(red, format)).unwrap());
            assert_eq!(img.get_pixel(0, 0).0[3], 0);
            assert_eq!(img.get_pixel(SIZE / 2, SIZE / 2).0, [200, 0, 0, 255]);
        }
    }

    #[test]
    fn dark_icons_get_a_light_plate() {
        let circle = |color: &str| {
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="6" fill="{color}"/></svg>"##
            )
        };
        let edge = |color: &str| {
            let img = decode(normalize(circle(color).as_bytes()).unwrap());
            img.get_pixel(SIZE / 2, 5).0
        };
        assert_eq!(edge("#111"), [242, 244, 247, 255]);
        assert_eq!(edge("#fff")[3], 0);
    }

    #[test]
    fn wide_images_keep_their_shape() {
        let wide = RgbaImage::from_pixel(64, 32, Rgba([255, 255, 255, 255]));
        let img = decode(normalize(&encode(wide, ImageFormat::Png)).unwrap());
        assert_eq!(img.get_pixel(SIZE / 2, 10).0[3], 0);
        assert_eq!(img.get_pixel(SIZE / 2, SIZE / 2).0[3], 255);
    }

    #[test]
    fn rejects_everything_else() {
        assert_eq!(normalize(b"<!DOCTYPE html><html></html>"), None);
        assert_eq!(normalize(b""), None);
        let empty = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"/>"#;
        assert_eq!(normalize(empty), None);
        let pixel = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 0, 255]));
        assert_eq!(normalize(&encode(pixel, ImageFormat::Png)), None);
    }
}
