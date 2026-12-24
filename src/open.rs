//! Oeffnet Adressen, Dateien und Ordner mit dem Programm, das im System dafuer eingestellt ist.

use crate::settings::Target;

/// `false`, wenn es nicht geklappt hat. Kann kurz dauern, daher nicht im Haupt-Thread aufrufen.
pub fn open(target: &Target) -> bool {
    match target {
        Target::None => false,
        Target::Web(u) => launch(u.as_str()),
        Target::App(s) => launch(s),
        Target::Path(p) => launch(&expand(p)),
    }
}

/// Ersetzt %NAME% durch Umgebungsvariablen; Unbekanntes bleibt stehen.
#[cfg(windows)]
fn expand(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after.split_once('%') {
            Some((name, tail)) if std::env::var(name).is_ok() => {
                out.push_str(&std::env::var(name).unwrap_or_default());
                rest = tail;
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

/// "~" am Anfang ist der eigene Ordner.
#[cfg(not(windows))]
fn expand(path: &str) -> String {
    match (path.strip_prefix('~'), std::env::var("HOME")) {
        (Some(rest), Ok(home)) if rest.is_empty() || rest.starts_with('/') => home + rest,
        _ => path.to_string(),
    }
}

#[cfg(windows)]
fn launch(target: &str) -> bool {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let target = HSTRING::from(target);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Der Thread hat keine Nachrichtenschleife. Ohne NOASYNC wuerde Windows den Start
        // manchmal an ihn zurueckgeben und er bliebe haengen.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(target.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        ShellExecuteExW(&mut info).is_ok()
    }
}

#[cfg(not(windows))]
fn launch(target: &str) -> bool {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let child = Command::new("xdg-open")
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    // xdg-open kann laufen, bis das Programm beendet wird. Nur ein schneller Fehler zaehlt.
    let start = Instant::now();
    match child.wait() {
        Ok(status) => status.success() || start.elapsed() > Duration::from_secs(5),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_to_open() {
        assert!(!open(&Target::None));
    }

    #[test]
    fn expands_home() {
        #[cfg(windows)]
        let (path, var) = (r"%USERPROFILE%\x", "USERPROFILE");
        #[cfg(not(windows))]
        let (path, var) = ("~/x", "HOME");
        let home = std::env::var(var).unwrap();
        assert_eq!(expand(path)[..home.len()], home);
        assert_eq!(expand("/a/%b~"), "/a/%b~");
    }
}
