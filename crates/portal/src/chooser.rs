//! Opening links and files in another app (your answer after the
//! third-party app tests, and D74 "let them pick"). When an app in a
//! sandbox opens a web link or a file, xdg-desktop-portal asks which app
//! to use:
//!
//! 1. web links: Waterfox, Meridian's browser;
//! 2. only one app can open it: that app;
//! 3. the person chose "Always use this app" for this kind of file: it;
//! 4. otherwise the "Open with" window (`meridian-shell open-with`) asks,
//!    with the last or usual app picked to start with. If the window
//!    can't open, the last or usual app is used, as before D74.

use std::collections::HashMap;

use zbus::zvariant::{ObjectPath, OwnedValue, Value};

use crate::{CANCELLED, SUCCESS};

fn text(options: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    match options.get(key).map(|v| &**v) {
        Some(Value::Str(s)) => Some(s.to_string()),
        _ => None,
    }
}

/// Which of the offered apps (launcher names without ".desktop") opens it.
pub fn pick(
    choices: &[String],
    content_type: Option<&str>,
    last_choice: Option<&str>,
    usual: Option<&str>,
) -> Option<String> {
    let offered = |id: &str| choices.iter().find(|c| c.as_str() == id).cloned();
    let web = content_type.is_some_and(|t| {
        matches!(
            t,
            "x-scheme-handler/http" | "x-scheme-handler/https" | "text/html"
        )
    });
    if web {
        if let Some(browser) = choices
            .iter()
            .find(|c| c.to_lowercase().contains("waterfox"))
        {
            return Some(browser.clone());
        }
    }
    last_choice
        .and_then(offered)
        .or_else(|| {
            usual
                .map(|u| u.trim_end_matches(".desktop"))
                .and_then(offered)
        })
        .or_else(|| choices.first().cloned())
}

fn is_web(content_type: Option<&str>) -> bool {
    content_type.is_some_and(|t| {
        matches!(
            t,
            "x-scheme-handler/http" | "x-scheme-handler/https" | "text/html"
        )
    })
}

/// The app chosen without asking, if there is no choice to make: web
/// links (Waterfox), a single app, or the person's "Always use this app".
pub fn no_question(
    choices: &[String],
    content_type: Option<&str>,
    always: Option<&str>,
) -> Option<String> {
    if is_web(content_type) {
        if let Some(browser) = choices
            .iter()
            .find(|c| c.to_lowercase().contains("waterfox"))
        {
            return Some(browser.clone());
        }
    }
    if let [only] = choices {
        return Some(only.clone());
    }
    always.and_then(|a| choices.iter().find(|c| c.as_str() == a).cloned())
}

/// The person's "Always use this app" choice, from the text of
/// `~/.config/mimeapps.list` (not the computer's own usual app).
pub fn saved_in(text: &str, mime: &str) -> Option<String> {
    let mut in_group = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == "[Default Applications]";
            continue;
        }
        if let Some((key, value)) = line.split_once('=').filter(|_| in_group) {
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

fn config_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
}

fn saved_choice(mime: &str) -> Option<String> {
    saved_in(
        &std::fs::read_to_string(config_dir()?.join("mimeapps.list")).ok()?,
        mime,
    )
}

/// An app's name from its launcher ("org.kde.okular" → "Okular").
fn app_name(id: &str) -> String {
    let home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share"))
        });
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let dirs = home
        .into_iter()
        .chain(system.split(':').map(std::path::PathBuf::from));
    for dir in dirs {
        let file = dir.join("applications").join(format!("{id}.desktop"));
        if let Ok(text) = std::fs::read_to_string(file) {
            if let Some(name) = name_in(&text) {
                return name;
            }
        }
    }
    id.to_string()
}

/// `Name=` in the `[Desktop Entry]` group.
pub fn name_in(text: &str) -> Option<String> {
    let mut in_group = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
        } else if let Some(name) = line.strip_prefix("Name=").filter(|_| in_group) {
            return Some(name.trim().to_string()).filter(|n| !n.is_empty());
        }
    }
    None
}

/// What the window said: picked (id, always), cancelled, or it couldn't
/// open.
enum Asked {
    Picked(String, bool),
    Cancelled,
    NoWindow,
}

async fn ask(choices: &[String], selected: Option<&str>) -> Asked {
    let mut args = vec!["open-with".to_string()];
    if let Some(s) = selected {
        args.extend(["--selected".into(), s.to_string()]);
    }
    for c in choices {
        args.extend(["--app".into(), c.clone(), app_name(c)]);
    }
    let Ok(out) = tokio::process::Command::new("meridian-shell")
        .args(&args)
        .output()
        .await
    else {
        return Asked::NoWindow;
    };
    match out.status.code() {
        Some(0) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut lines = text.lines();
            match lines.next().map(str::trim).filter(|l| !l.is_empty()) {
                Some(id) => Asked::Picked(id.to_string(), lines.any(|l| l.trim() == "always")),
                None => Asked::Cancelled,
            }
        }
        Some(1) => Asked::Cancelled,
        _ => Asked::NoWindow,
    }
}

/// This computer's usual app for a kind of file.
async fn usual_app(content_type: &str) -> Option<String> {
    let out = tokio::process::Command::new("xdg-mime")
        .args(["query", "default", content_type])
        .output()
        .await
        .ok()?;
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!name.is_empty()).then_some(name)
}

pub struct AppChooser;

#[zbus::interface(name = "org.freedesktop.impl.portal.AppChooser")]
impl AppChooser {
    async fn choose_application(
        &self,
        _handle: ObjectPath<'_>,
        app_id: String,
        _parent_window: String,
        choices: Vec<String>,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let content_type = text(&options, "content_type");
        let usual = match &content_type {
            Some(t) => usual_app(t).await,
            None => None,
        };
        let last = text(&options, "last_choice");
        let fallback = pick(
            &choices,
            content_type.as_deref(),
            last.as_deref(),
            usual.as_deref(),
        );
        let always = content_type.as_deref().and_then(saved_choice);
        let choice = match no_question(&choices, content_type.as_deref(), always.as_deref()) {
            Some(c) => Some(c),
            None => match ask(&choices, fallback.as_deref()).await {
                Asked::Picked(id, keep) => {
                    if keep {
                        if let Some(t) = &content_type {
                            let _ = tokio::process::Command::new("xdg-mime")
                                .args(["default", &format!("{id}.desktop"), t])
                                .status()
                                .await;
                        }
                    }
                    choices.iter().find(|c| **c == id).cloned()
                }
                Asked::Cancelled => None,
                Asked::NoWindow => fallback,
            },
        };
        tracing::info!(app = %app_id, ?content_type, ?choice, "an app opened a link or file");
        let mut results = HashMap::new();
        match choice.map(|c| OwnedValue::try_from(Value::from(c))) {
            Some(Ok(v)) => {
                results.insert("choice".to_string(), v);
                (SUCCESS, results)
            }
            _ => (CANCELLED, results),
        }
    }

    /// The list of apps changed while choosing: the window keeps the list
    /// it was opened with.
    fn update_choices(&self, _handle: ObjectPath<'_>, _choices: Vec<String>) {}

    #[zbus(property)]
    fn version(&self) -> u32 {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn asks_only_when_there_is_a_choice() {
        let two = list(&["org.kde.okular", "net.waterfox.waterfox"]);
        assert_eq!(
            no_question(&two, Some("x-scheme-handler/https"), None).as_deref(),
            Some("net.waterfox.waterfox")
        );
        assert_eq!(no_question(&two, Some("application/pdf"), None), None);
        assert_eq!(
            no_question(&two, Some("application/pdf"), Some("org.kde.okular")).as_deref(),
            Some("org.kde.okular")
        );
        assert_eq!(
            no_question(&list(&["vlc"]), Some("video/mp4"), None).as_deref(),
            Some("vlc")
        );
        let text = "[Default Applications]\napplication/pdf=org.kde.okular.desktop;\n";
        assert_eq!(
            saved_in(text, "application/pdf").as_deref(),
            Some("org.kde.okular")
        );
        assert_eq!(
            name_in("[Desktop Entry]\nName=Okular\n[Desktop Action x]\nName=No\n").as_deref(),
            Some("Okular")
        );
    }

    #[test]
    fn web_links_open_in_waterfox() {
        let choices = list(&["org.kde.kate", "net.waterfox.waterfox", "firefox"]);
        assert_eq!(
            pick(
                &choices,
                Some("x-scheme-handler/https"),
                Some("firefox"),
                None
            )
            .as_deref(),
            Some("net.waterfox.waterfox")
        );
    }

    #[test]
    fn files_open_in_the_last_or_usual_app() {
        let choices = list(&["org.kde.kate", "org.gnome.TextEditor"]);
        assert_eq!(
            pick(
                &choices,
                Some("text/plain"),
                Some("org.gnome.TextEditor"),
                Some("org.kde.kate.desktop")
            )
            .as_deref(),
            Some("org.gnome.TextEditor")
        );
        assert_eq!(
            pick(
                &choices,
                Some("text/plain"),
                None,
                Some("org.kde.kate.desktop")
            )
            .as_deref(),
            Some("org.kde.kate")
        );
        // An app that isn't offered is skipped.
        assert_eq!(
            pick(
                &choices,
                Some("text/plain"),
                Some("gone"),
                Some("other.desktop")
            )
            .as_deref(),
            Some("org.kde.kate")
        );
        assert_eq!(pick(&[], Some("text/plain"), None, None), None);
    }
}
