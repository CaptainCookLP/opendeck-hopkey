//! Tastenbild als SVG (144 x 144, OpenDeck rendert es selbst).

use crate::i18n::Lang;
use crate::settings::{Shortcut, Target};
use base64::Engine;

const BACKGROUND: &str = "#14161b";
const FOREGROUND: &str = "#f2f4f7";
const LABEL: &str = "#c3cad6";
const MUTED: &str = "#98a2b3";
const ACCENT: &str = "#84adff";
/// Linker und rechter Rand; Inhalt ist 120 breit.
const MARGIN: f32 = 12.0;

/// Liniensymbol im Raster 24 x 24: Leerraum links und Pfade.
struct Icon(f32, &'static str);

const OPEN: Icon = Icon(
    2.0,
    r#"<path d="M10 4H5.5A2.5 2.5 0 0 0 3 6.5v12A2.5 2.5 0 0 0 5.5 21h12a2.5 2.5 0 0 0 2.5-2.5V14M14 3h7v7M21 3l-9.500 9.500"/>"#,
);
const FOLDER: Icon = Icon(
    1.5,
    r#"<path d="M2.5 18V6a2 2 0 0 1 2-2H9l2.500 3h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z"/>"#,
);
const GLOBE: Icon = Icon(
    1.5,
    r#"<circle cx="12" cy="12" r="9.5"/><path d="M2.500 12h19M12 2.500c3.200 3 4 6 4 9.500s-.8 6.500-4 9.500c-3.200-3-4-6-4-9.500s.8-6.500 4-9.500z"/>"#,
);

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().filter(|c| !c.is_control()) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// Geschaetzte Breite bei Schriftgroesse 1. Die echte Schrift kennt nur OpenDeck, daher eher breit.
fn width(s: &str) -> f32 {
    s.chars()
        .map(|c| match c {
            'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' | ' ' => 0.32,
            'f' | 'r' | 't' | '(' | ')' | '-' | '/' => 0.42,
            'm' | 'w' | 'M' | 'W' | '%' | '@' | '…' => 0.95,
            // Hangul, Kana und CJK
            c if c as u32 >= 0x1100 => 1.0,
            c if c.is_uppercase() => 0.72,
            _ => 0.6,
        })
        .sum()
}

/// Verkleinert Text bis `min` und kuerzt ihn danach mit "…".
fn fit(s: &str, max_width: f32, size: f32, min: f32) -> (String, f32) {
    let s = s.trim();
    let needed = width(s);
    if needed * size <= max_width {
        return (s.to_string(), size);
    }
    let smaller = (max_width / needed).max(min);
    if needed * smaller <= max_width + 0.01 {
        return (s.to_string(), smaller);
    }
    let mut cut: Vec<char> = s.chars().collect();
    while !cut.is_empty() {
        cut.pop();
        let short: String = cut.iter().collect::<String>().trim_end().to_string() + "…";
        if width(&short) * min <= max_width {
            return (short, min);
        }
    }
    (String::new(), min)
}

struct Line {
    x: f32,
    y: f32,
    size: f32,
    min: f32,
    weight: u32,
}

fn text(l: Line, color: &str, s: &str) -> String {
    let (s, size) = fit(s, 144.0 - MARGIN - l.x, l.size, l.min);
    format!(
        r#"<text x="{}" y="{}" font-family="sans-serif" font-size="{size:.1}" font-weight="{}" fill="{color}">{}</text>"#,
        l.x,
        l.y,
        l.weight,
        escape(&s)
    )
}

fn icon(i: &Icon, y: f32, size: f32, color: &str) -> String {
    let scale = size / 24.0;
    let x = MARGIN - i.0 * scale;
    format!(
        r#"<g transform="translate({x:.2} {y}) scale({scale:.4})" fill="none" stroke="{color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{}</g>"#,
        i.1
    )
}

fn document(body: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" fill="{BACKGROUND}"/>{body}</svg>"##
    )
}

pub fn data_uri(svg: &str) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(svg);
    format!("data:image/svg+xml;base64,{b64}")
}

/// `image` ist das geladene Symbol als Data-URI, `loading` heisst: Es kommt gleich.
pub fn shortcut(s: &Shortcut, image: Option<&str>, loading: bool, lang: Lang) -> String {
    let symbol = match s.target {
        Target::None | Target::Web(_) => &GLOBE,
        Target::App(_) => &OPEN,
        Target::Path(_) => &FOLDER,
    };
    if s.target == Target::None && image.is_none() {
        let line = Line {
            x: MARGIN,
            y: 86.0,
            size: 18.0,
            min: 13.0,
            weight: 600,
        };
        return document(
            &(icon(symbol, 12.0, 34.0, MUTED) + &text(line, LABEL, lang.no_address())),
        );
    }
    let show_name = s.show_name && !s.name.is_empty();
    // Mit Name links oben wie bei den anderen Plugins, ohne Name gross in der Mitte
    let (x, y, size) = if show_name {
        (MARGIN, 14.0, 72.0)
    } else {
        (20.0, 20.0, 104.0)
    };
    let mut b = match image {
        Some(uri) => {
            format!(r#"<image href="{uri}" x="{x}" y="{y}" width="{size}" height="{size}"/>"#)
        }
        None => {
            let color = if loading { MUTED } else { ACCENT };
            let small = size * 0.85;
            let shift = if show_name { 0.0 } else { (size - small) / 2.0 };
            format!(
                r#"<g transform="translate({shift:.1} 0)">{}</g>"#,
                icon(symbol, y + (size - small) / 2.0, small, color)
            )
        }
    };
    if show_name {
        let line = Line {
            x: MARGIN,
            y: 119.0,
            size: 21.0,
            min: 14.0,
            weight: 700,
        };
        b += &text(line, FOREGROUND, &s.name);
    }
    document(&b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn draw(v: serde_json::Value, image: Option<&str>) -> String {
        shortcut(&Shortcut::from(&v), image, false, Lang::De)
    }

    #[test]
    fn empty_key_asks_for_an_address() {
        assert!(draw(json!({}), None).contains("Keine Adresse"));
    }

    #[test]
    fn name_is_optional_and_escaped() {
        let v = json!({"url": "a.de", "name": "<A & B>"});
        assert!(draw(v, None).contains("&lt;A &amp; B&gt;"));
        let v = json!({"url": "a.de", "name": "Test", "showName": false});
        let svg = draw(v, Some("data:x"));
        assert!(!svg.contains("Test") && svg.contains(r#"href="data:x""#));
    }

    #[test]
    fn long_names_are_shortened() {
        let v = json!({"url": "a.de", "name": "Ein wirklich sehr langer Name"});
        assert!(draw(v, None).contains('…'));
    }
}
