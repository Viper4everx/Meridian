//! "Open with" (your answer, D74: "let them pick"): which apps can open a
//! kind of file, the person's saved choice, and starting the chosen app.
//!
//! - Nexus: right-click a file, **Open with…**.
//! - Apps in a sandbox (Flatpak) that open a file: when more than one app
//!   can open it and the person hasn't picked one for good, they choose
//!   (`meridian-portal`). Web links still open in Brave.
//!
//! The window is `meridian-shell open-with`; it only prints the choice.
//! "Always use this app" saves it the standard way (`xdg-mime default`,
//! into `~/.config/mimeapps.list`), so every app follows it.

use std::path::{Path, PathBuf};

use crate::apps::{entries_in, entry_dirs, parse_entry, parse_exec};

/// One app that can open the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// Desktop-file id without ".desktop" ("org.kde.okular").
    pub id: String,
    pub name: String,
    pub exec: String,
}

/// Apps that say they open `mime`, by name. The person's own entries win
/// over the system's.
pub fn apps_for(mime: &str) -> Vec<Choice> {
    let mut files = Vec::new();
    for dir in entry_dirs() {
        entries_in(&dir, "", &mut files);
    }
    choices_from(
        files
            .into_iter()
            .filter_map(|(id, path)| Some((id, std::fs::read_to_string(path).ok()?))),
        mime,
    )
}

/// [`apps_for`] from (desktop-file id, file text) pairs.
pub fn choices_from(files: impl IntoIterator<Item = (String, String)>, mime: &str) -> Vec<Choice> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (id, text) in files {
        if !seen.insert(id.clone()) {
            continue;
        }
        let e = parse_entry(&text);
        // Hidden launchers (`NoDisplay`) are copies or helpers: not listed.
        if !e.is_application
            || e.hidden
            || e.no_display
            || e.name.is_empty()
            || e.exec.is_empty()
            || !e.mime_types.iter().any(|m| m == mime)
        {
            continue;
        }
        out.push(Choice {
            id: id.trim_end_matches(".desktop").to_string(),
            name: e.name,
            exec: e.exec,
        });
    }
    out.sort_by_key(|c| c.name.to_lowercase());
    out
}

/// The command that opens `target` in an app: the file goes where the app
/// asks for it (`%f`, `%F`, `%u`, `%U`), else at the end.
pub fn exec_with(exec: &str, target: &str) -> Vec<String> {
    let codes = ["%f", "%F", "%u", "%U"];
    // `parse_exec` drops field codes; mark the spot first.
    const SPOT: &str = "@@MERIDIAN-FILE@@";
    let marked = exec
        .split_whitespace()
        .map(|w| if codes.contains(&w) { SPOT } else { w })
        .collect::<Vec<_>>()
        .join(" ");
    let mut args = parse_exec(&marked);
    if let Some(i) = args.iter().position(|a| a == SPOT) {
        args[i] = target.to_string();
        args.retain(|a| a != SPOT);
    } else {
        args.push(target.to_string());
    }
    args
}

fn mimeapps() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|d| d.join("mimeapps.list"))
}

/// The app the person chose with "Always use this app" (`None`: not
/// chosen; the computer's own usual app doesn't count).
pub fn saved_choice(mime: &str) -> Option<String> {
    saved_in(&std::fs::read_to_string(mimeapps()?).ok()?, mime)
}

/// [`saved_choice`] from the text of `mimeapps.list`.
pub fn saved_in(text: &str, mime: &str) -> Option<String> {
    let mut in_group = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == "[Default Applications]";
            continue;
        }
        if !in_group {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if key.trim() == mime {
                return value
                    .split(';')
                    .map(str::trim)
                    .find(|v| !v.is_empty())
                    .map(|v| v.trim_end_matches(".desktop").to_string());
            }
        }
    }
    None
}

/// Saves "Always use this app" for a kind of file.
pub fn save_choice(mime: &str, id: &str) {
    let _ = std::process::Command::new("xdg-mime")
        .args(["default", &format!("{id}.desktop"), mime])
        .status();
}

/// The kind of a file ("application/pdf"), from this computer's list.
pub fn mime_of(path: &Path) -> Option<String> {
    let out = std::process::Command::new("xdg-mime")
        .arg("query")
        .arg("filetype")
        .arg(path)
        .output()
        .ok()?;
    let mime = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!mime.is_empty()).then_some(mime)
}

/// What the person picked in the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picked {
    pub id: String,
    pub always: bool,
}

/// The window's arguments.
pub fn window_args(file: Option<&str>, choices: &[Choice], selected: Option<&str>) -> Vec<String> {
    let mut args = vec!["open-with".to_string()];
    if let Some(f) = file {
        args.extend(["--file".into(), f.to_string()]);
    }
    if let Some(s) = selected {
        args.extend(["--selected".into(), s.to_string()]);
    }
    for c in choices {
        args.extend(["--app".into(), c.id.clone(), c.name.clone()]);
    }
    args
}

/// Reads the window's answer (its output).
pub fn read_answer(out: &str) -> Option<Picked> {
    let mut lines = out.lines();
    let id = lines.next()?.trim().to_string();
    if id.is_empty() {
        return None;
    }
    Some(Picked {
        id,
        always: lines.any(|l| l.trim() == "always"),
    })
}

/// Shows the window and waits; `None` when cancelled.
pub fn ask(file: Option<&str>, choices: &[Choice], selected: Option<&str>) -> Option<Picked> {
    let out = std::process::Command::new("meridian-shell")
        .args(window_args(file, choices, selected))
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    read_answer(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, exec: &str, mime: &str) -> String {
        format!("[Desktop Entry]\nType=Application\nName={name}\nExec={exec}\nMimeType={mime};\n")
    }

    #[test]
    fn lists_the_apps_for_a_kind_of_file() {
        let files = vec![
            (
                "org.kde.okular.desktop".to_string(),
                entry("Okular", "okular %U", "application/pdf"),
            ),
            (
                "brave.desktop".to_string(),
                entry("Brave", "brave %U", "text/html;application/pdf"),
            ),
            (
                "vlc.desktop".to_string(),
                entry("VLC", "vlc %U", "video/mp4"),
            ),
            (
                "com.brave.Browser.desktop".to_string(),
                entry("Brave", "brave %U", "application/pdf") + "NoDisplay=true\n",
            ),
            // The system's copy of the same id is skipped.
            (
                "brave.desktop".to_string(),
                entry("Old Brave", "x", "application/pdf"),
            ),
        ];
        let c = choices_from(files, "application/pdf");
        assert_eq!(
            c.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["Brave", "Okular"]
        );
        assert_eq!(c[1].id, "org.kde.okular");
    }

    #[test]
    fn the_file_goes_where_the_app_wants_it() {
        assert_eq!(
            exec_with("okular %U", "/h/a b.pdf"),
            ["okular", "/h/a b.pdf"]
        );
        assert_eq!(
            exec_with("flatpak run --file-forwarding org.x.Y @@ %f @@", "/h/x"),
            [
                "flatpak",
                "run",
                "--file-forwarding",
                "org.x.Y",
                "@@",
                "/h/x",
                "@@"
            ]
        );
        assert_eq!(exec_with("mousepad", "/h/t.txt"), ["mousepad", "/h/t.txt"]);
    }

    #[test]
    fn saved_choice_is_only_the_persons_own() {
        let text = "[Added Associations]\napplication/pdf=x.desktop;\n\
                    [Default Applications]\napplication/pdf=org.kde.okular.desktop;brave.desktop;\n";
        assert_eq!(
            saved_in(text, "application/pdf").as_deref(),
            Some("org.kde.okular")
        );
        assert_eq!(saved_in(text, "text/plain"), None);
    }

    #[test]
    fn the_window_answers() {
        assert_eq!(
            read_answer("vlc\nalways\n"),
            Some(Picked {
                id: "vlc".into(),
                always: true
            })
        );
        assert_eq!(
            read_answer("vlc\n"),
            Some(Picked {
                id: "vlc".into(),
                always: false
            })
        );
        assert_eq!(read_answer(""), None);
        let c = [Choice {
            id: "vlc".into(),
            name: "VLC".into(),
            exec: "vlc".into(),
        }];
        assert_eq!(
            window_args(Some("a.mp4"), &c, Some("vlc")),
            [
                "open-with",
                "--file",
                "a.mp4",
                "--selected",
                "vlc",
                "--app",
                "vlc",
                "VLC"
            ]
        );
    }
}
