//! Suche in den Symbol-Bibliotheken: selfh.st/icons und Emojis (Twemoji).

use crate::i18n::Lang;
use crate::settings::{is_id, Target};
use crate::web;
use serde_json::{json, Value};
use std::collections::HashSet;

const MAX_RESULTS: usize = 60;

struct Entry {
    id: String,
    /// "", "light" oder "dark"
    variant: &'static str,
    name: String,
    /// Weitere Suchbegriffe in Kleinbuchstaben
    tags: String,
    /// Emoji als Zeichen, damit auch eingefuegte gefunden werden
    emoji: String,
    preview: String,
}

/// Die Listen werden erst bei der ersten Suche geladen und dann behalten.
#[derive(Default)]
pub struct Libraries {
    icons: Vec<Entry>,
    emojis: Vec<Entry>,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn icon_entries(index: &Value) -> Vec<Entry> {
    let mut out = Vec::new();
    for v in index.as_array().into_iter().flatten() {
        let reference = text(&v["Reference"]);
        if !is_id(&reference) {
            continue;
        }
        let has = |key: &str| v[key] == "Yes" || v[key] == "Y";
        let folder = if has("SVG") { "svg" } else { "png" };
        for (variant, exists) in [("", true), ("light", has("Light")), ("dark", has("Dark"))] {
            if !exists {
                continue;
            }
            let id = if variant.is_empty() {
                reference.clone()
            } else {
                format!("{reference}-{variant}")
            };
            out.push(Entry {
                preview: web::cdn(&format!("{}/{folder}/{id}.{folder}", web::LIBRARY)),
                id,
                variant,
                name: text(&v["Name"]),
                tags: format!("{reference} {}", text(&v["Tags"])).to_lowercase(),
                emoji: String::new(),
            });
        }
    }
    out
}

/// Dateiname bei Twemoji: ohne fuehrende Nullen, FE0F nur in zusammengesetzten Emojis.
fn emoji_file(hexcode: &str) -> String {
    let code = hexcode.to_lowercase();
    let code = if code.contains("200d") {
        code
    } else {
        code.replace("-fe0f", "")
    };
    code.trim_start_matches('0').to_string()
}

fn emoji_entries(data: &Value) -> Vec<Entry> {
    /// Hautfarben und andere Bausteine, keine eigenen Emojis
    const COMPONENTS: u64 = 2;
    /// Gibt es bei Twemoji nicht unter diesem Namen
    const MISSING: &str = "1F441-FE0F-200D-1F5E8-FE0F";
    let mut list: Vec<&Value> = data
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["group"].as_u64().is_some_and(|g| g != COMPONENTS))
        .filter(|v| v["hexcode"] != MISSING)
        .collect();
    list.sort_by_key(|v| v["order"].as_u64());
    list.into_iter()
        .map(|v| {
            let id = emoji_file(v["hexcode"].as_str().unwrap_or(""));
            let tags: Vec<_> = v["tags"]
                .as_array()
                .into_iter()
                .flatten()
                .map(text)
                .collect();
            Entry {
                preview: web::cdn(&format!("{}/{id}.svg", web::EMOJI_IMAGES)),
                id,
                variant: "",
                name: text(&v["label"]),
                tags: tags.join(" ").to_lowercase(),
                emoji: text(&v["unicode"]).replace('\u{fe0f}', ""),
            }
        })
        .collect()
}

/// Je kleiner, desto besser; `None` = passt nicht.
fn rank(e: &Entry, query: &str) -> Option<u32> {
    let name = e.name.to_lowercase();
    if name == query || (!e.emoji.is_empty() && e.emoji == query) {
        return Some(0);
    }
    if name.starts_with(query) {
        return Some(1);
    }
    let words = |s: &str, w: &str| s.split([' ', '-', ',']).any(|part| part.starts_with(w));
    let mut worst = 2;
    for w in query.split_whitespace() {
        worst = worst.max(match () {
            () if words(&name, w) => 2,
            () if words(&e.tags, w) => 3,
            () if name.contains(w) || e.tags.contains(w) => 4,
            () => return None,
        });
    }
    Some(worst)
}

fn search<'a>(all: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let query = query.trim().to_lowercase().replace('\u{fe0f}', "");
    let mut hits: Vec<_> = all
        .iter()
        .filter_map(|e| Some((rank(e, &query)?, e)))
        .collect();
    hits.sort_by_key(|(rank, _)| *rank);
    hits.into_iter().map(|(_, e)| e).collect()
}

/// Ohne Suchbegriff zuerst Symbole, die zu Adresse und Name der Taste passen.
fn suggest<'a>(all: &'a [Entry], url: &str, name: &str) -> Vec<&'a Entry> {
    let mut words: Vec<String> = Vec::new();
    if let Target::Web(u) = Target::parse(url) {
        // Ohne Endung: "jellyfin.example.org" -> jellyfin, example
        let domain = u.domain().unwrap_or("");
        let labels: Vec<_> = domain.split('.').collect();
        let count = labels.len().saturating_sub(1).max(1);
        words.extend(labels[..count].iter().map(|s| s.to_string()));
    }
    words.push(name.trim().to_lowercase());
    let mut seen = HashSet::new();
    words
        .iter()
        .filter(|w| w.chars().count() > 2 && *w != "www")
        .flat_map(|w| search(all, w).into_iter().filter(|e| rank(e, w) < Some(3)))
        .chain(all)
        .filter(|e| seen.insert(&e.id))
        .take(MAX_RESULTS)
        .collect()
}

impl Libraries {
    fn entries(&mut self, emoji: bool, lang: Lang) -> Option<&[Entry]> {
        let (list, path) = if emoji {
            let path = format!("{}/{}/compact.json", web::EMOJI_DATA, lang.emoji_data());
            (&mut self.emojis, path)
        } else {
            (&mut self.icons, format!("{}/index.json", web::LIBRARY))
        };
        if list.is_empty() {
            let data = web::json(&web::cdn(&path))?;
            *list = if emoji {
                emoji_entries(&data)
            } else {
                icon_entries(&data)
            };
        }
        Some(list).filter(|l| !l.is_empty()).map(|l| l.as_slice())
    }

    /// Antwort auf eine Suche des Property Inspectors; er erkennt sie an `search` wieder.
    pub fn answer(&mut self, question: &Value, lang: Lang) -> Value {
        let get = |key: &str| question[key].as_str().unwrap_or("");
        let emoji = get("icon") == "emoji";
        let search_id = question["search"].clone();
        let Some(all) = self.entries(emoji, lang) else {
            return json!({"search": search_id, "error": true});
        };
        let query = get("query");
        let hits = if query.trim().is_empty() {
            let url = if emoji { "" } else { get("url") };
            let name = if emoji { "" } else { get("name") };
            suggest(all, url, name)
        } else {
            search(all, query)
        };
        let results: Vec<_> = hits
            .iter()
            .take(MAX_RESULTS)
            .map(
                |e| json!({"id": e.id, "name": e.name, "variant": e.variant, "preview": e.preview}),
            )
            .collect();
        json!({"search": search_id, "results": results})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icons() -> Vec<Entry> {
        icon_entries(&json!([
            {"Name": "2FAuth", "Reference": "2fauth", "SVG": "Yes", "Light": "No", "Dark": "No", "Tags": ""},
            {"Name": "Ampache", "Reference": "ampache", "SVG": "No", "Light": "No", "Dark": "No", "Tags": "Music"},
            {"Name": "GitHub", "Reference": "github", "SVG": "Yes", "Light": "Yes", "Dark": "No", "Tags": "Code"},
            {"Name": "Home Assistant", "Reference": "home-assistant", "SVG": "Yes", "Light": "No", "Dark": "No", "Tags": ""},
            {"Name": "Böse", "Reference": "../x"},
        ]))
    }

    fn ids(list: Vec<&Entry>) -> Vec<&str> {
        list.iter().map(|e| e.id.as_str()).collect()
    }

    #[test]
    fn finds_icons() {
        let all = icons();
        assert_eq!(ids(search(&all, "git")), ["github", "github-light"]);
        assert_eq!(ids(search(&all, "Assist home")), ["home-assistant"]);
        assert_eq!(ids(search(&all, "music")), ["ampache"]);
        assert!(all[1].preview.ends_with("/png/ampache.png"));
        assert!(all[2].preview.ends_with("/svg/github.svg"));
        assert!(search(&all, "gibt es nicht").is_empty());
    }

    #[test]
    fn suggests_by_address() {
        let all = icons();
        assert_eq!(
            ids(suggest(&all, "https://gist.github.com/x", ""))[..2],
            ["github", "github-light"]
        );
        assert_eq!(
            ids(suggest(&all, "192.168.1.5:8123", "Home Assistant"))[0],
            "home-assistant"
        );
        assert_eq!(suggest(&all, "", "").len(), 5);
    }

    #[test]
    fn finds_emojis() {
        let all = emoji_entries(&json!([
            {"hexcode": "1F1E6", "label": "Indikator A", "unicode": "🇦"},
            {"hexcode": "1F3FB", "label": "Hautfarbe", "group": 2, "order": 1, "unicode": "🏻"},
            {"hexcode": "2764-FE0F", "label": "rotes Herz", "group": 0, "order": 9, "unicode": "❤️", "tags": ["Liebe"]},
            {"hexcode": "0023-FE0F-20E3", "label": "Taste: #", "group": 8, "order": 3, "unicode": "#️⃣"},
            {"hexcode": "1F3F3-FE0F-200D-1F308", "label": "Regenbogenflagge", "group": 9, "order": 20, "unicode": "🏳️‍🌈"},
        ]));
        let list = ["23-20e3", "2764", "1f3f3-fe0f-200d-1f308"];
        assert_eq!(ids(all.iter().collect()), list);
        assert_eq!(ids(search(&all, "liebe")), ["2764"]);
        assert_eq!(ids(search(&all, "❤️")), ["2764"]);
        assert_eq!(ids(search(&all, "❤")), ["2764"]);
    }
}
