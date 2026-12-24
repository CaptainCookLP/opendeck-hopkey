//! End-to-End-Test: startet das echte Plugin gegen einen Fake-OpenDeck-WebSocket-Server. Ein
//! kleiner Webserver spielt die Webseite und die Bibliotheken.

use base64::Engine;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tungstenite::{accept, Message, WebSocket};

const ACTION: &str = "io.github.captaincooklp.hopkey.shortcut";
const RED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><rect width="9" height="9" fill="#f00"/></svg>"##;

/// Antwortet mit dem Text zum Pfad, sonst 404. Zaehlt die Anfragen.
fn web(pages: &'static [(&'static str, &'static str)]) -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", l.local_addr().unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let counter = count.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            let mut lines = BufReader::new(s.try_clone().unwrap()).lines();
            let Some(Ok(first)) = lines.next() else {
                continue;
            };
            for line in lines {
                if line.map_or(true, |l| l.is_empty()) {
                    break;
                }
            }
            counter.fetch_add(1, Ordering::SeqCst);
            let path = first.split(' ').nth(1).unwrap_or("");
            let (status, body) = match pages.iter().find(|(p, _)| *p == path) {
                Some((_, body)) => ("200 OK", *body),
                None => ("404 Not Found", "<html>nicht da</html>"),
            };
            let _ = write!(
                s,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (address, count)
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("shortcuts_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Plugin {
    ws: WebSocket<TcpStream>,
    child: Child,
}

impl Drop for Plugin {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Plugin {
    /// `dir` dient als Zwischenspeicher und als Ordner fuer Programme (PATH).
    fn start(dir: &PathBuf, cdn: &str) -> Self {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port().to_string();
        let mut command = Command::new(env!("CARGO_BIN_EXE_shortcuts"));
        if cfg!(not(windows)) {
            command.env("PATH", format!("{}:/usr/bin:/bin", dir.display()));
        }
        let child = command
            .args(["-port", &port, "-pluginUUID", "UUID1"])
            .args(["-registerEvent", "registerPlugin", "-info"])
            .arg(r#"{"application":{"language":"de"}}"#)
            .env("LOCALAPPDATA", dir)
            .env("XDG_CACHE_HOME", dir)
            .env("SHORTCUTS_CDN", cdn)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let (s, _) = l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        let mut p = Plugin {
            ws: accept(s).unwrap(),
            child,
        };
        let reg = p.next("Anmeldung");
        assert_eq!(reg, json!({"event": "registerPlugin", "uuid": "UUID1"}));
        p
    }

    fn next(&mut self, wanted: &str) -> Value {
        loop {
            match self.ws.read() {
                Ok(Message::Text(t)) => return serde_json::from_str(t.as_str()).unwrap(),
                Ok(_) => {}
                Err(e) => panic!("warte auf {wanted}: {e}"),
            }
        }
    }

    fn send(&mut self, event: &str, payload: Value) {
        let msg = json!({"event": event, "context": "K1", "device": "D", "action": ACTION, "payload": payload});
        self.ws.send(Message::text(msg.to_string())).unwrap();
    }

    fn appear(&mut self, settings: Value) {
        self.send(
            "willAppear",
            json!({"settings": settings, "controller": "Keypad"}),
        );
    }

    /// Wartet auf ein Tastenbild, das `text` enthaelt.
    fn image(&mut self, text: &str) -> String {
        loop {
            let m = self.next(text);
            if m["event"] == "setImage" {
                let uri = m["payload"]["image"].as_str().unwrap();
                let b64 = uri.strip_prefix("data:image/svg+xml;base64,").unwrap();
                let svg = base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .unwrap();
                let svg = String::from_utf8(svg).unwrap();
                if svg.contains(text) {
                    return svg;
                }
            }
        }
    }

    /// Wartet auf eine Antwort an die Einstellungen mit diesem Zustand.
    fn state(&mut self, state: &str) -> Value {
        loop {
            let m = self.next(state);
            if m["event"] == "sendToPropertyInspector" && m["payload"]["state"] == state {
                assert_eq!(
                    (&m["context"], &m["action"]),
                    (&json!("K1"), &json!(ACTION))
                );
                return m["payload"].clone();
            }
        }
    }

    fn search(&mut self, question: Value) -> Value {
        self.send("sendToPlugin", question);
        loop {
            let m = self.next("Suche");
            if m["event"] == "sendToPropertyInspector" && !m["payload"]["search"].is_null() {
                return m["payload"].clone();
            }
        }
    }
}

const PNG: &str = "data:image/png;base64,";

#[test]
fn favicon_is_loaded_and_cached() {
    let (site, count) = web(&[
        (
            "/seite",
            r#"<html><link rel="icon" href="/kaputt.png" sizes="192x192"><link rel="icon" href="gut.svg"></html>"#,
        ),
        ("/gut.svg", RED),
        ("/kaputt.png", "kein Bild"),
    ]);
    let dir = temp("favicon");
    let settings = json!({"url": format!("{site}/seite?token=geheim"), "name": "Test"});
    let mut p = Plugin::start(&dir, "http://127.0.0.1:9");
    p.appear(json!({}));
    p.image("Keine Adresse");
    p.appear(settings.clone());
    assert!(p.image(PNG).contains(">Test<"));
    drop(p);

    // Neustart ohne Netz: das Symbol kommt aus dem Zwischenspeicher
    let before = count.load(Ordering::SeqCst);
    let mut p = Plugin::start(&dir, "http://127.0.0.1:9");
    p.appear(settings.clone());
    p.image(PNG);
    assert_eq!(count.load(Ordering::SeqCst), before);

    // Von Hand neu laden
    let mut question = settings;
    question["cmd"] = json!("refresh");
    p.send("sendToPlugin", question);
    p.state("loading");
    assert!(p.state("ready")["image"].as_str().unwrap().starts_with(PNG));
    assert!(count.load(Ordering::SeqCst) > before);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn settings_explain_missing_favicons() {
    let (site, _) = web(&[("/", "<html></html>")]);
    let dir = temp("fehlt");
    let mut p = Plugin::start(&dir, "http://127.0.0.1:9");
    p.send("sendToPlugin", json!({"cmd": "info", "url": site}));
    p.state("not_found");
    p.send(
        "sendToPlugin",
        json!({"cmd": "info", "url": "http://127.0.0.1:9/"}),
    );
    p.state("unreachable");
    p.send(
        "sendToPlugin",
        json!({"cmd": "info", "url": "steam://run/1"}),
    );
    p.state("none");
    let r = p.search(json!({"cmd": "search", "search": 1, "icon": "library", "query": "x"}));
    assert_eq!(r, json!({"search": 1, "error": true}));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn icons_from_the_libraries() {
    let (cdn, _) = web(&[
        (
            "/gh/selfhst/icons@main/index.json",
            r#"[{"Name":"GitHub","Reference":"github","SVG":"Yes","PNG":"Yes","Light":"Yes","Dark":"No","Tags":""}]"#,
        ),
        ("/gh/selfhst/icons@main/png/github-light.png", RED),
        (
            "/npm/emojibase-data@15.0.0/de/compact.json",
            r#"[{"hexcode":"1F680","label":"Rakete","unicode":"🚀","group":5,"order":1,"tags":["Start"]}]"#,
        ),
        ("/npm/@twemoji/svg@15.0.0/1f680.svg", RED),
    ]);
    let dir = temp("bibliothek");
    let mut p = Plugin::start(&dir, &cdn);
    let r = p.search(json!({"cmd": "search", "search": 1, "icon": "library", "query": "git"}));
    assert_eq!(r["results"][1]["id"], "github-light");
    assert_eq!(r["results"][1]["variant"], "light");
    p.appear(json!({"url": "github.com", "icon": "library", "library": "github-light"}));
    assert!(p.image(PNG).contains(">github.com<"));

    let r = p.search(json!({"cmd": "search", "search": 2, "icon": "emoji", "query": "start"}));
    assert_eq!(r["search"], 2);
    assert_eq!(r["results"][0]["name"], "Rakete");
    p.appear(json!({"url": "github.com", "icon": "emoji", "emoji": "1f680", "name": "Los"}));
    assert!(p.image(PNG).contains(">Los<"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn empty_key_warns_when_pressed() {
    let dir = temp("leer");
    let mut p = Plugin::start(&dir, "http://127.0.0.1:9");
    p.appear(json!({}));
    p.send("keyDown", json!({}));
    while p.next("Warnung")["event"] != "showAlert" {}
    let _ = std::fs::remove_dir_all(dir);
}

/// Unter Windows wuerde das wirklich einen Browser oeffnen, hier steht ein Skript an der Stelle.
#[cfg(not(windows))]
#[test]
fn press_opens_the_target() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp("oeffnen");
    let script = dir.join("xdg-open");
    let log = dir.join("log");
    let code = format!(
        "#!/bin/sh\necho \"$1\" >> '{}'\ncase \"$1\" in *fehler*) exit 4;; esac\n",
        log.display()
    );
    std::fs::write(&script, code).unwrap();
    std::fs::set_permissions(&script, PermissionsExt::from_mode(0o755)).unwrap();
    let mut p = Plugin::start(&dir, "http://127.0.0.1:9");
    for url in [
        "127.0.0.1:9/a?b=1&c=$(x)",
        "steam://run/1",
        "/tmp/ein ordner",
        "app://fehler",
    ] {
        p.appear(json!({"url": url, "icon": "emoji"}));
        p.send("keyDown", json!({}));
        p.send("keyUp", json!({}));
        std::thread::sleep(Duration::from_millis(300));
    }
    while p.next("Warnung")["event"] != "showAlert" {}
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        "http://127.0.0.1:9/a?b=1&c=$(x)\nsteam://run/1\n/tmp/ein ordner\napp://fehler\n"
    );
    let _ = std::fs::remove_dir_all(dir);
}
