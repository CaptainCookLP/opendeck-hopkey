//! Abrufe aus dem Internet: Favicon einer Seite und Bilder aus den Bibliotheken.

use crate::icon;
use crate::settings::{is_local, Source};
use base64::Engine;
use serde_json::Value;
use std::cmp::Reverse;
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, ResponseExt};
use url::Url;

/// Emojis und Suchbegriffe auf feste Versionen gesetzt, damit beide zueinander passen.
pub const EMOJI_IMAGES: &str = "npm/@twemoji/svg@15.0.0";
pub const EMOJI_DATA: &str = "npm/emojibase-data@15.0.0";
/// https://selfh.st/icons/
pub const LIBRARY: &str = "gh/selfhst/icons@main";

const MAX_PAGE: u64 = 4 * 1024 * 1024;
const MAX_ICON: u64 = 4 * 1024 * 1024;
const MAX_INDEX: u64 = 32 * 1024 * 1024;
/// So viele der Symbole, die eine Seite nennt, werden hoechstens probiert.
const MAX_NAMED: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Keine Verbindung, spaeter noch einmal versuchen
    Unreachable,
    /// Die Seite hat kein brauchbares Favicon
    NotFound,
}

impl Failure {
    /// Der Property Inspector uebersetzt anhand dieser Codes.
    pub fn code(self) -> &'static str {
        match self {
            Failure::Unreachable => "unreachable",
            Failure::NotFound => "not_found",
        }
    }
}

/// Adresse beim CDN; die Tests setzen einen eigenen Server ein.
pub fn cdn(path: &str) -> String {
    let base = std::env::var("SHORTCUTS_CDN").ok();
    let base = base.as_deref().unwrap_or("https://cdn.jsdelivr.net");
    format!("{base}/{path}")
}

fn agent(url: &Url) -> Agent {
    let mut config = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        // Manche Seiten schicken nur Browsern die richtige Seite
        .user_agent("Mozilla/5.0 (compatible; OpenDeck HopKey)")
        // Auch Fehlerseiten nennen meist das Favicon
        .http_status_as_error(false)
        // Zertifikatsspeicher des Systems, damit auch eine eigene CA funktioniert
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        );
    if is_local(url) {
        config = config.proxy(None);
    }
    config.build().new_agent()
}

struct Page {
    /// Adresse nach allen Weiterleitungen
    url: Url,
    ok: bool,
    body: Vec<u8>,
}

fn get(url: &Url, limit: u64) -> Option<Page> {
    let mut r = agent(url).get(url.as_str()).call().ok()?;
    // Zu Langes wird abgeschnitten: Bei Seiten steht das Wichtige vorn, Bilder fallen spaeter auf.
    let mut body = Vec::new();
    r.body_mut()
        .as_reader()
        .take(limit)
        .read_to_end(&mut body)
        .ok()?;
    Some(Page {
        url: Url::parse(&r.get_uri().to_string()).unwrap_or_else(|_| url.clone()),
        ok: r.status().is_success(),
        body,
    })
}

pub fn json(url: &str) -> Option<Value> {
    let page = get(&Url::parse(url).ok()?, MAX_INDEX)?;
    serde_json::from_slice(&page.body).ok().filter(|_| page.ok)
}

/// Bild hinter einer Adresse, auch `data:`, fertig fuer die Taste.
fn image(url: &Url) -> Option<Vec<u8>> {
    if url.scheme() == "data" {
        let (head, data) = url.path().split_once(',')?;
        let raw = percent_decode(data);
        return if head.ends_with(";base64") {
            let b64 = base64::engine::general_purpose::STANDARD;
            icon::normalize(&b64.decode(raw).ok()?)
        } else {
            icon::normalize(&raw)
        };
    }
    let page = get(url, MAX_ICON)?;
    page.ok.then(|| icon::normalize(&page.body)).flatten()
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    out
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x2F;", "/")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Attribute eines Tags; `s` beginnt hinter dem Tag-Namen. Namen in Kleinbuchstaben.
fn attributes(mut s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    loop {
        s = s.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if s.is_empty() || s.starts_with('>') {
            return out;
        }
        let end = s
            .find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/'))
            .unwrap_or(s.len());
        let name = s[..end].to_ascii_lowercase();
        s = s[end..].trim_start();
        let mut value = "";
        if let Some(rest) = s.strip_prefix('=') {
            let rest = rest.trim_start();
            (value, s) = match rest.chars().next() {
                Some(q @ ('"' | '\'')) => rest[1..].split_once(q).unwrap_or((&rest[1..], "")),
                _ => rest.split_at(
                    rest.find(|c: char| c.is_whitespace() || c == '>')
                        .unwrap_or(rest.len()),
                ),
            };
        } else if end == 0 {
            // Verirrtes Zeichen ueberspringen, sonst ginge es hier nie weiter
            let first = s.chars().next().map_or(0, char::len_utf8);
            s = &s[first..];
        }
        out.push((name, unescape(value)));
    }
}

/// Alle Tags dieses Namens mit ihren Attributen.
fn tags(html: &str, name: &str) -> Vec<Vec<(String, String)>> {
    html.split('<')
        .filter_map(|s| {
            let head = s.get(..name.len())?;
            let rest = &s[name.len()..];
            (head.eq_ignore_ascii_case(name) && rest.starts_with(|c: char| c.is_whitespace()))
                .then(|| attributes(rest))
        })
        .collect()
}

fn attribute<'a>(tag: &'a [(String, String)], name: &str) -> &'a str {
    tag.iter()
        .find(|(n, _)| n == name)
        .map_or("", |(_, v)| v.as_str())
}

/// Groesste Kantenlaenge aus "16x16 32x32"
fn size(sizes: &str) -> Option<u32> {
    sizes
        .to_ascii_lowercase()
        .split_whitespace()
        .filter_map(|s| s.split_once('x')?.0.parse().ok())
        .max()
}

/// Bild und voraussichtliche Groesse. Mehr als `SIZE` bringt nichts, SVGs sind immer scharf.
type Candidate = (u32, Url);

fn candidate(base: &Url, href: &str, sizes: &str, mime: &str, default: u32) -> Option<Candidate> {
    let url = base.join(href.trim()).ok()?;
    let is_svg = mime.starts_with("image/svg")
        || url.path().to_ascii_lowercase().ends_with(".svg")
        || href.trim_start().starts_with("data:image/svg");
    let size = if is_svg {
        icon::SIZE + 1
    } else {
        size(sizes).unwrap_or(default).min(icon::SIZE)
    };
    Some((size, url))
}

/// Symbole aus den `<link>`-Tags der Seite und die Adresse des Web-App-Manifests.
fn links(html: &str, page: &Url) -> (Vec<Candidate>, Option<Url>) {
    let base = tags(html, "base")
        .iter()
        .find_map(|t| page.join(attribute(t, "href")).ok())
        .unwrap_or_else(|| page.clone());
    let (mut icons, mut manifest) = (Vec::new(), None);
    for tag in tags(html, "link") {
        let href = attribute(&tag, "href");
        if href.is_empty() {
            continue;
        }
        let rel = attribute(&tag, "rel").to_ascii_lowercase();
        for rel in rel.split_whitespace() {
            let default = match rel {
                "icon" => 48,
                "apple-touch-icon" | "apple-touch-icon-precomposed" => 180,
                "manifest" => {
                    manifest = base.join(href).ok();
                    continue;
                }
                _ => continue,
            };
            let (sizes, mime) = (attribute(&tag, "sizes"), attribute(&tag, "type"));
            icons.extend(candidate(&base, href, sizes, mime, default));
        }
    }
    (icons, manifest)
}

fn manifest_icons(url: &Url) -> Vec<Candidate> {
    let Some(v) = json(url.as_str()) else {
        return Vec::new();
    };
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    v["icons"]
        .as_array()
        .into_iter()
        .flatten()
        // "maskable" hat viel Rand, "monochrome" ist nur eine Schablone
        .filter(|i| {
            let purpose = text(&i["purpose"]);
            purpose.is_empty() || purpose.split_whitespace().any(|p| p == "any")
        })
        .filter_map(|i| {
            candidate(
                url,
                i["src"].as_str()?,
                &text(&i["sizes"]),
                &text(&i["type"]),
                48,
            )
        })
        .collect()
}

fn favicon(page: &str) -> Result<Vec<u8>, Failure> {
    let page = Url::parse(page).map_err(|_| Failure::NotFound)?;
    let page = get(&page, MAX_PAGE).ok_or(Failure::Unreachable)?;
    let (mut icons, manifest) = links(&String::from_utf8_lossy(&page.body), &page.url);
    if let Some(url) = manifest {
        if icons.iter().all(|(size, _)| *size < 128) {
            icons.extend(manifest_icons(&url));
        }
    }
    let best_first = |icons: &mut Vec<Candidate>| icons.sort_by_key(|(size, _)| Reverse(*size));
    best_first(&mut icons);
    icons.truncate(MAX_NAMED);
    // Uebliche Orte, falls die Seite nichts oder nur Winziges nennt
    icons.extend(candidate(&page.url, "/apple-touch-icon.png", "", "", 100));
    icons.extend(candidate(&page.url, "/favicon.ico", "", "", 40));
    best_first(&mut icons);
    icons
        .iter()
        .find_map(|(_, url)| image(url))
        .ok_or(Failure::NotFound)
}

/// FNV-1a: bleibt anders als der Hasher der Standardbibliothek ueber Rust-Versionen gleich.
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Zwischenspeicher auf der Platte, damit die Symbole auch ohne Netz sofort da sind.
/// Er liegt ausserhalb des Plugin-Ordners und uebersteht so Updates.
fn cache_file(source: &Source) -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let dir = if cfg!(windows) {
        PathBuf::from(var("LOCALAPPDATA")?)
    } else {
        match var("XDG_CACHE_HOME") {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(var("HOME")?).join(".cache"),
        }
    };
    let name = match source {
        Source::Favicon(url) => format!("favicon-{:016x}", hash(url)),
        Source::Library(id) => format!("selfhst-{id}"),
        Source::Emoji(id) => format!("emoji-{id}"),
    };
    let dir = dir.join("io.github.captaincooklp.hopkey");
    Some(dir.join(name + ".png"))
}

fn from_cdn(path: &str) -> Result<Vec<u8>, Failure> {
    let url = Url::parse(&cdn(path)).ok();
    url.and_then(|u| image(&u)).ok_or(Failure::Unreachable)
}

/// Symbol als Data-URI. `refresh` holt es neu, auch wenn es schon gespeichert ist.
pub fn load(source: &Source, refresh: bool) -> Result<String, Failure> {
    let file = cache_file(source);
    if let Some(png) = file
        .as_ref()
        .filter(|_| !refresh)
        .and_then(|f| std::fs::read(f).ok())
    {
        if png.starts_with(b"\x89PNG") {
            return Ok(icon::data_uri(&png));
        }
    }
    let png = match source {
        Source::Favicon(page) => favicon(page)?,
        Source::Library(id) => from_cdn(&format!("{LIBRARY}/png/{id}.png"))?,
        Source::Emoji(id) => from_cdn(&format!("{EMOJI_IMAGES}/{id}.svg"))?,
    };
    if let Some(file) = file {
        // Ohne Zwischenspeicher geht es auch, dann wird beim naechsten Start neu geladen.
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&file, &png);
    }
    Ok(icon::data_uri(&png))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(html: &str) -> (Vec<(u32, String)>, Option<String>) {
        let (icons, manifest) = links(html, &Url::parse("https://a.de/x/y").unwrap());
        let icons = icons.into_iter().map(|(s, u)| (s, u.into())).collect();
        (icons, manifest.map(Into::into))
    }

    #[test]
    fn finds_icons_in_html() {
        let html = r#"<head><LINK REL="shortcut icon" href=/f.ico>
            <link rel='icon' sizes="16x16 32x32" href='i.png?a=1&amp;b=2'/>
            <link href="//cdn.de/t.png" rel="apple-touch-icon">
            <link rel="icon" type="image/svg+xml" href="data:image/svg+xml,%3Csvg/%3E">
            <link rel="mask-icon" href="m.svg"><link rel="stylesheet" href="s.css">
            <linkx rel="icon" href="nein"><link rel="manifest" href="/m.json">"#;
        let (icons, manifest) = found(html);
        let svg = icon::SIZE + 1;
        assert_eq!(
            icons,
            [
                (48, "https://a.de/f.ico".to_string()),
                (32, "https://a.de/x/i.png?a=1&b=2".into()),
                (180, "https://cdn.de/t.png".into()),
                (svg, "data:image/svg+xml,%3Csvg/%3E".into()),
            ]
        );
        assert_eq!(manifest.unwrap(), "https://a.de/m.json");
    }

    #[test]
    fn respects_base_and_survives_broken_html() {
        let (icons, _) = found(r#"<base href="/b/"><link rel=icon href=c.png>"#);
        assert_eq!(icons, [(48, "https://a.de/b/c.png".to_string())]);
        for html in [
            "<link",
            "<link ",
            "<link rel",
            "<link rel=\"icon",
            "<link = \" ü",
            "<link \"\" ==ä>",
        ] {
            assert_eq!(found(html).0, [], "{html}");
        }
    }

    #[test]
    fn decodes_data_uris() {
        let svg = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 9 9'%3E%3Crect width='9' height='9' fill='%23f00'/%3E%3C/svg%3E";
        assert!(image(&Url::parse(svg).unwrap()).is_some());
        assert_eq!(percent_decode("a%20b%zz%"), b"a b%zz%");
    }

    #[test]
    fn hash_is_stable() {
        assert_eq!(hash("a"), 0xaf63_dc4c_8601_ec8c);
    }

    /// Braucht Internet, daher nur auf Wunsch: cargo test -- --ignored
    #[test]
    #[ignore]
    fn online_sources_still_work() {
        for page in ["https://github.com/", "https://www.wikipedia.org/"] {
            assert!(favicon(page).is_ok(), "{page}");
        }
        for path in [
            format!("{LIBRARY}/png/github.png"),
            format!("{LIBRARY}/png/github-light.png"),
            format!("{LIBRARY}/svg/github.svg"),
            format!("{EMOJI_IMAGES}/1f600.svg"),
        ] {
            assert!(from_cdn(&path).is_ok(), "{path}");
        }
        for path in [
            format!("{LIBRARY}/index.json"),
            format!("{EMOJI_DATA}/de/compact.json"),
        ] {
            let list = json(&cdn(&path)).unwrap();
            assert!(list.as_array().unwrap().len() > 1000, "{path}");
        }
    }
}
