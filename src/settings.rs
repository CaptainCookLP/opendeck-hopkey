//! Einstellungen einer Taste (aus dem Property Inspector).

use serde_json::Value;
use std::net::IpAddr;
use url::{Host, Url};

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// Noch keine Adresse eingetragen
    None,
    Web(Url),
    /// Link, den ein Programm oeffnet, z. B. steam:// oder mailto:
    App(String),
    /// Datei oder Ordner
    Path(String),
}

/// Woher das Symbol kommt. Gleiche Quellen teilen sich Bild und Zwischenspeicher.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// Adresse der Seite
    Favicon(String),
    /// Name bei selfh.st/icons, z. B. "home-assistant-light"
    Library(String),
    /// Dateiname bei Twemoji, z. B. "1f600"
    Emoji(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut {
    pub target: Target,
    pub name: String,
    pub show_name: bool,
    /// `None` = Standardsymbol, z. B. weil Dateien kein Favicon haben
    pub source: Option<Source>,
}

/// Rechner im eigenen Netz: meist ohne https und nie ueber einen Proxy erreichbar.
pub fn is_local(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(d)) => {
            let d = d.trim_end_matches('.');
            !d.contains('.')
                || [".local", ".lan", ".home.arpa", ".internal", ".localhost"]
                    .iter()
                    .any(|end| d.ends_with(end))
        }
        Some(Host::Ipv4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Some(Host::Ipv6(ip)) => match IpAddr::from(ip).to_canonical() {
            IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
            // fc00::/7 und fe80::/10
            IpAddr::V6(ip) => {
                ip.is_loopback()
                    || ip.segments()[0] & 0xfe00 == 0xfc00
                    || ip.segments()[0] & 0xffc0 == 0xfe80
            }
        },
        None => false,
    }
}

/// `steam://...` oder `mailto:...`, aber weder `C:\...` noch `localhost:8123`.
fn has_scheme(s: &str) -> bool {
    let Some((scheme, rest)) = s.split_once(':') else {
        return false;
    };
    let valid = scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b));
    let port = rest.split(['/', '?', '#']).next().unwrap_or("");
    valid && (rest.starts_with("//") || port.parse::<u16>().is_err())
}

fn is_path(s: &str) -> bool {
    let b = s.as_bytes();
    let drive = b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && b"\\/".contains(&b[2]);
    drive || s.starts_with(['/', '~', '%']) || s.starts_with(r"\\")
}

impl Target {
    pub fn parse(input: &str) -> Self {
        // "Als Pfad kopieren" im Explorer setzt Anfuehrungszeichen
        let s = input.trim().trim_matches('"').trim();
        if s.is_empty() {
            return Target::None;
        }
        if is_path(s) {
            return Target::Path(s.to_string());
        }
        if has_scheme(s) {
            return match Url::parse(s) {
                Ok(u) if matches!(u.scheme(), "http" | "https") => Target::Web(u),
                _ => Target::App(s.to_string()),
            };
        }
        let web = |scheme: &str| Url::parse(&format!("{scheme}://{s}")).ok();
        match web("https") {
            Some(u) if is_local(&u) => web("http").map_or(Target::None, Target::Web),
            Some(u) => Target::Web(u),
            None => Target::None,
        }
    }

    /// Name, wenn in den Einstellungen keiner steht.
    fn default_name(&self) -> String {
        match self {
            Target::None => String::new(),
            Target::Web(u) => {
                let host = u.host_str().unwrap_or("");
                host.strip_prefix("www.").unwrap_or(host).to_string()
            }
            Target::App(s) => s.split(':').next().unwrap_or("").to_string(),
            Target::Path(p) => {
                let p = p.trim_end_matches(['\\', '/']);
                p.rsplit(['\\', '/']).next().unwrap_or("").to_string()
            }
        }
    }
}

/// Die Kennung wird Teil einer Adresse, daher nur harmlose Zeichen zulassen.
pub fn is_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 128
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Shortcut {
    pub fn from(v: &Value) -> Self {
        let text = |key: &str| v[key].as_str().unwrap_or("").trim().to_string();
        let target = Target::parse(&text("url"));
        let id = |key: &str| Some(text(key)).filter(|s| is_id(s));
        let source = match v["icon"].as_str() {
            Some("library") => id("library").map(Source::Library),
            Some("emoji") => id("emoji").map(Source::Emoji),
            _ => match &target {
                Target::Web(u) => {
                    // Parameter aendern das Favicon nicht und koennen Zugangsdaten enthalten
                    let mut u = u.clone();
                    u.set_query(None);
                    u.set_fragment(None);
                    Some(Source::Favicon(u.to_string()))
                }
                _ => None,
            },
        };
        let name = text("name");
        Shortcut {
            name: if name.is_empty() {
                target.default_name()
            } else {
                name
            },
            target,
            show_name: v["showName"].as_bool().unwrap_or(true),
            source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn web(s: &str) -> String {
        match Target::parse(s) {
            Target::Web(u) => u.to_string(),
            other => panic!("{s}: {other:?}"),
        }
    }

    #[test]
    fn websites_get_a_scheme() {
        for (input, url) in [
            ("github.com", "https://github.com/"),
            (" https://a.de/x?y=1#z ", "https://a.de/x?y=1#z"),
            ("localhost:8123/a", "http://localhost:8123/a"),
            ("192.168.1.5:8006", "http://192.168.1.5:8006/"),
            ("nas", "http://nas/"),
            ("ha.local", "http://ha.local/"),
            ("https://nas:5001", "https://nas:5001/"),
            ("example.org:8443/x", "https://example.org:8443/x"),
            ("[::1]:80/a", "http://[::1]/a"),
        ] {
            assert_eq!(web(input), url, "{input}");
        }
    }

    #[test]
    fn links_and_paths() {
        for s in [
            "steam://run/1",
            "mailto:a@b.de",
            "ms-settings:display",
            "spotify:track:1",
        ] {
            assert_eq!(Target::parse(s), Target::App(s.into()));
        }
        for s in [
            r"C:\Mein Ordner\",
            r"\\nas\daten",
            "/home/a/b.pdf",
            "~/x",
            r"%APPDATA%\x",
        ] {
            assert_eq!(Target::parse(s), Target::Path(s.into()));
        }
        assert_eq!(
            Target::parse(r#""D:\a.txt""#),
            Target::Path(r"D:\a.txt".into())
        );
        assert_eq!(Target::parse("  "), Target::None);
        assert_eq!(Target::parse("kein link"), Target::None);
    }

    #[test]
    fn names() {
        let name = |url: &str| Shortcut::from(&json!({ "url": url })).name;
        assert_eq!(name("https://www.github.com/x"), "github.com");
        assert_eq!(name(r"D:\Projekte\v1.0\"), "v1.0");
        assert_eq!(name("steam://run/1"), "steam");
        let s = Shortcut::from(&json!({"url": "a.de", "name": " A ", "showName": false}));
        assert_eq!((s.name.as_str(), s.show_name), ("A", false));
    }

    #[test]
    fn icon_sources() {
        let source = |v: Value| Shortcut::from(&v).source;
        assert_eq!(
            source(json!({"url": "https://a.de/x?token=1#y"})),
            Some(Source::Favicon("https://a.de/x".into()))
        );
        assert_eq!(source(json!({"url": "/home"})), None);
        assert_eq!(
            source(json!({"url": "/home", "icon": "library", "library": "github-light"})),
            Some(Source::Library("github-light".into()))
        );
        assert_eq!(
            source(json!({"icon": "emoji", "emoji": "1f600"})),
            Some(Source::Emoji("1f600".into()))
        );
        for bad in ["", "../x", "a/b", "a?b"] {
            assert_eq!(source(json!({"icon": "library", "library": bad})), None);
        }
    }
}
