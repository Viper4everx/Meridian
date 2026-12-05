//! Opening links and files in another app (your answer after the
//! third-party app tests). When an app in a sandbox opens a web link or a
//! file, xdg-desktop-portal asks which app to use. Meridian has no
//! "Open with" window in the blueprint, so the answer is the usual app,
//! the same one Nexus and shortcuts use:
//!
//! 1. web links: Brave, Meridian's browser;
//! 2. the app the person chose last time for this kind of file;
//! 3. this computer's usual app for the kind of file (`xdg-mime`);
//! 4. otherwise the first app offered.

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
        if let Some(brave) = choices.iter().find(|c| c.to_lowercase().contains("brave")) {
            return Some(brave.clone());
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
        let choice = pick(
            &choices,
            content_type.as_deref(),
            text(&options, "last_choice").as_deref(),
            usual.as_deref(),
        );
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

    /// The list of apps changed while choosing: nothing is shown, so
    /// there is nothing to update.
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
    fn web_links_open_in_brave() {
        let choices = list(&["org.kde.kate", "com.brave.Browser", "firefox"]);
        assert_eq!(
            pick(
                &choices,
                Some("x-scheme-handler/https"),
                Some("firefox"),
                None
            )
            .as_deref(),
            Some("com.brave.Browser")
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
