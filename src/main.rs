//! HopKey: OpenDeck-Plugin, das Webseiten und andere Ziele per Taste oeffnet. Das Symbol kommt
//! von der Seite selbst (Favicon), von selfh.st/icons oder ist ein Emoji.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod i18n;
mod icon;
mod library;
mod open;
mod render;
mod settings;
mod web;

use i18n::Lang;
use serde_json::{json, Value};
use settings::{Shortcut, Source};
use std::collections::{HashMap, HashSet};
use std::net::TcpStream;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};
use web::Failure;

const ACTION: &str = "io.github.captaincooklp.hopkey.shortcut";

/// Ohne Verbindung wird das Symbol erneut versucht, in immer groesseren Abstaenden.
const RETRY_FIRST: Duration = Duration::from_secs(20);
const RETRY_MAX: Duration = Duration::from_secs(60 * 60);

struct Button {
    shortcut: Shortcut,
    last: String,
}

enum Icon {
    Loading,
    Ready(String),
    Failed(Failure, Instant),
}

enum Event {
    Icon(Source, Result<String, Failure>),
    /// Antwort an den Property Inspector: Kontext, Inhalt
    Reply(String, Value),
    /// Oeffnen fehlgeschlagen: Kontext der Taste
    Alert(String),
}

struct App {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    lang: Lang,
    buttons: HashMap<String, Button>, // context -> Taste
    /// Offene Einstellungen und das Symbol, das sie zeigen
    inspectors: HashMap<String, Option<Source>>,
    icons: HashMap<Source, Icon>,
    /// Wartezeit bis zum naechsten Versuch
    waits: HashMap<Source, Duration>,
    events: Sender<Event>,
    searches: Sender<(String, Value)>,
}

/// Suchen laufen nacheinander. Beim Tippen zaehlt je Taste nur die neueste.
fn searches(events: Sender<Event>, lang: Lang) -> Sender<(String, Value)> {
    let (tx, rx) = channel::<(String, Value)>();
    std::thread::spawn(move || {
        let mut libraries = library::Libraries::default();
        while let Ok((ctx, question)) = rx.recv() {
            let mut waiting = HashMap::from([(ctx, question)]);
            waiting.extend(rx.try_iter());
            for (ctx, question) in waiting {
                let answer = libraries.answer(&question, lang);
                if events.send(Event::Reply(ctx, answer)).is_err() {
                    return;
                }
            }
        }
    });
    tx
}

impl App {
    fn send(&mut self, v: Value) {
        let _ = self.ws.send(Message::text(v.to_string()));
    }

    fn reply(&mut self, ctx: &str, payload: Value) {
        self.send(json!({"event": "sendToPropertyInspector", "action": ACTION,
                         "context": ctx, "payload": payload}));
    }

    fn load(&mut self, source: &Source, refresh: bool) {
        // Beim Neuladen bleibt das alte Symbol, bis das neue da ist.
        if !matches!(self.icons.get(source), Some(Icon::Ready(_))) {
            self.icons.insert(source.clone(), Icon::Loading);
        }
        let (events, source) = (self.events.clone(), source.clone());
        std::thread::spawn(move || {
            // Bilder aus dem Internet: Auch ein Absturz im Decoder darf nur "kein Symbol" heissen.
            let result = std::panic::catch_unwind(|| web::load(&source, refresh))
                .unwrap_or(Err(Failure::NotFound));
            let _ = events.send(Event::Icon(source, result));
        });
    }

    fn ensure(&mut self, source: Option<&Source>) {
        if let Some(s) = source.filter(|s| !self.icons.contains_key(s)) {
            self.load(s, false);
        }
    }

    /// Zeichnet eine Taste neu und sendet das Bild nur, wenn es sich geaendert hat.
    fn show(&mut self, ctx: &str) {
        let Some(b) = self.buttons.get_mut(ctx) else {
            return;
        };
        let icon = b.shortcut.source.as_ref().and_then(|s| self.icons.get(s));
        let (image, loading) = match icon {
            Some(Icon::Ready(uri)) => (Some(uri.as_str()), false),
            Some(Icon::Loading) => (None, true),
            _ => (None, false),
        };
        let image = render::data_uri(&render::shortcut(&b.shortcut, image, loading, self.lang));
        if b.last != image {
            b.last = image.clone();
            self.send(json!({"event": "setImage", "context": ctx,
                             "payload": {"image": image, "target": 0}}));
        }
    }

    /// Stand des Symbols fuer die Einstellungen.
    fn icon_state(&self, source: Option<&Source>) -> Value {
        match source.and_then(|s| self.icons.get(s)) {
            None => json!({"state": "none"}),
            Some(Icon::Loading) => json!({"state": "loading"}),
            Some(Icon::Ready(uri)) => json!({"state": "ready", "image": uri}),
            Some(Icon::Failed(why, _)) => json!({"state": why.code()}),
        }
    }

    fn loaded(&mut self, source: Source, result: Result<String, Failure>) {
        let kept = matches!(self.icons.get(&source), Some(Icon::Ready(_)));
        let failure = result.as_ref().err().copied();
        match result {
            Ok(uri) => {
                self.waits.remove(&source);
                self.icons.insert(source.clone(), Icon::Ready(uri));
            }
            // Neuladen fehlgeschlagen: das alte Symbol behalten
            Err(_) if kept => {}
            Err(why) => {
                let wait = self.waits.entry(source.clone()).or_insert(RETRY_FIRST / 2);
                *wait = (*wait * 2).min(RETRY_MAX);
                let next = Instant::now() + *wait;
                self.icons.insert(source.clone(), Icon::Failed(why, next));
            }
        }
        let uses = |s: &Option<Source>| s.as_ref() == Some(&source);
        let buttons: Vec<String> = self
            .buttons
            .iter()
            .filter(|(_, b)| uses(&b.shortcut.source))
            .map(|(c, _)| c.clone())
            .collect();
        for ctx in buttons {
            self.show(&ctx);
        }
        let mut state = self.icon_state(Some(&source));
        if let Some(why) = failure {
            state["state"] = json!(why.code());
        }
        let inspectors: Vec<String> = self
            .inspectors
            .iter()
            .filter(|(_, s)| uses(s))
            .map(|(c, _)| c.clone())
            .collect();
        for ctx in inspectors {
            self.reply(&ctx, state.clone());
        }
    }

    fn press(&mut self, ctx: &str) {
        if let Some(b) = self.buttons.get(ctx) {
            let (events, ctx, target) = (
                self.events.clone(),
                ctx.to_string(),
                b.shortcut.target.clone(),
            );
            std::thread::spawn(move || {
                if !open::open(&target) {
                    let _ = events.send(Event::Alert(ctx));
                }
            });
        }
    }

    /// Fragen des Property Inspectors; er schickt seine Einstellungen immer mit.
    fn question(&mut self, ctx: String, payload: &Value) {
        match payload["cmd"].as_str() {
            Some("search") => {
                let _ = self.searches.send((ctx, payload.clone()));
            }
            Some(cmd @ ("info" | "refresh")) => {
                let source = Shortcut::from(payload).source;
                self.inspectors.insert(ctx.clone(), source.clone());
                self.ensure(source.as_ref());
                let mut state = self.icon_state(source.as_ref());
                if let Some(s) = source.filter(|_| cmd == "refresh") {
                    if state["state"] != "loading" {
                        self.load(&s, true);
                        state["state"] = json!("loading");
                    }
                }
                self.reply(&ctx, state);
            }
            _ => {}
        }
    }

    fn handle(&mut self, msg: &str) {
        let Ok(v) = serde_json::from_str::<Value>(msg) else {
            return;
        };
        let ctx = v["context"].as_str().unwrap_or("").to_string();
        let ours = v["action"] == ACTION;
        let payload = &v["payload"];
        match v["event"].as_str().unwrap_or("") {
            "willAppear" | "didReceiveSettings" if ours => {
                let shortcut = Shortcut::from(&payload["settings"]);
                self.ensure(shortcut.source.as_ref());
                let last = String::new();
                self.buttons.insert(ctx.clone(), Button { shortcut, last });
                self.show(&ctx);
            }
            "willDisappear" => {
                self.buttons.remove(&ctx);
                self.inspectors.remove(&ctx);
            }
            "propertyInspectorDidDisappear" => {
                self.inspectors.remove(&ctx);
            }
            "keyDown" => self.press(&ctx),
            "sendToPlugin" if ours => self.question(ctx, payload),
            _ => {}
        }
    }

    fn event(&mut self, e: Event) {
        match e {
            Event::Icon(source, result) => self.loaded(source, result),
            Event::Reply(ctx, payload) => self.reply(&ctx, payload),
            Event::Alert(ctx) => self.send(json!({"event": "showAlert", "context": ctx})),
        }
    }

    /// Symbole sichtbarer Tasten, die mangels Verbindung fehlen, noch einmal laden.
    fn retry(&mut self) {
        let now = Instant::now();
        let due = |s: &Source| matches!(self.icons.get(s), Some(Icon::Failed(Failure::Unreachable, at)) if *at <= now);
        let sources: HashSet<Source> = self
            .buttons
            .values()
            .filter_map(|b| b.shortcut.source.clone())
            .filter(due)
            .collect();
        for s in sources {
            self.load(&s, false);
        }
    }

    fn run(&mut self, events: Receiver<Event>) {
        loop {
            match self.ws.read() {
                Ok(Message::Text(t)) => self.handle(t.as_str()),
                Ok(Message::Close(_)) => break,
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => break,
            }
            while let Ok(e) = events.try_recv() {
                self.event(e);
            }
            self.retry();
        }
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(port), Some(uuid), Some(reg)) = (
        arg(&args, "-port"),
        arg(&args, "-pluginUUID"),
        arg(&args, "-registerEvent"),
    ) else {
        eprintln!(
            "Aufruf durch OpenDeck: shortcuts -port N -pluginUUID U -registerEvent E -info J"
        );
        std::process::exit(1);
    };

    let (mut ws, _) = tungstenite::connect(format!("ws://127.0.0.1:{port}"))
        .expect("WebSocket-Verbindung fehlgeschlagen");
    if let MaybeTlsStream::Plain(s) = ws.get_mut() {
        let _ = s.set_read_timeout(Some(Duration::from_millis(50)));
    }
    let _ = ws.send(Message::text(
        json!({"event": reg, "uuid": uuid}).to_string(),
    ));

    let lang = Lang::from_info(&arg(&args, "-info").unwrap_or_default());
    let (events, rx) = channel();
    App {
        ws,
        lang,
        buttons: HashMap::new(),
        inspectors: HashMap::new(),
        icons: HashMap::new(),
        waits: HashMap::new(),
        searches: searches(events.clone(), lang),
        events,
    }
    .run(rx);
}
