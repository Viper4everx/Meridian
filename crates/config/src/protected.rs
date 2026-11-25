//! Protected apps (blueprint 7.2 and 7.3, Milestone 10): IT decides, per
//! app, whether Terminal and Appearance Studio open directly, ask for the
//! administrator password first, or are hidden. Appearance Studio can
//! never be hidden, only password-protected (your answer, D43).
//!
//! The settings, in `security.toml` (defaults) and IT's policy files:
//!
//! ```toml
//! [protected_apps]     # ask for the administrator password
//! terminal = true
//! appearance_studio = true
//!
//! [hidden_apps]        # not shown, and refused when started
//! terminal = false
//! ```
//!
//! Only on organization computers: personal computers always open both
//! directly. Only the defaults and IT's policy count, never a person's own
//! settings (the system service reads them without the user layer).

use std::collections::BTreeMap;

use crate::settings::Layers;
use crate::Purpose;

/// The apps IT can protect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectedApp {
    Terminal,
    AppearanceStudio,
}

impl ProtectedApp {
    /// Whether IT may hide the app altogether. Appearance Studio is too
    /// important to hide (D43): IT can only ask for the password.
    pub fn can_be_hidden(self) -> bool {
        self != ProtectedApp::AppearanceStudio
    }

    pub const ALL: [ProtectedApp; 2] = [ProtectedApp::Terminal, ProtectedApp::AppearanceStudio];

    /// The key in `[protected_apps]` and `[hidden_apps]`.
    pub fn key(self) -> &'static str {
        match self {
            ProtectedApp::Terminal => "terminal",
            ProtectedApp::AppearanceStudio => "appearance_studio",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.key() == key)
    }

    /// The polkit action asked for when the app is protected.
    pub fn polkit_action(self) -> &'static str {
        match self {
            ProtectedApp::Terminal => "org.meridian.terminal.open",
            ProtectedApp::AppearanceStudio => "org.meridian.appearance.unlock",
        }
    }
}

/// How an app may be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Open,
    /// The administrator password first.
    Password,
    /// Not shown anywhere, and refused.
    Hidden,
}

impl Access {
    pub fn as_str(self) -> &'static str {
        match self {
            Access::Open => "open",
            Access::Password => "password",
            Access::Hidden => "hidden",
        }
    }
}

/// The rule itself: hidden wins over password; personal computers always
/// open.
pub fn decide(purpose: Purpose, protected: bool, hidden: bool) -> Access {
    if !purpose.is_organization() {
        Access::Open
    } else if hidden {
        Access::Hidden
    } else if protected {
        Access::Password
    } else {
        Access::Open
    }
}

fn flag(layers: &Layers, table: &str, app: ProtectedApp) -> bool {
    layers
        .get("security", &format!("{table}.{}", app.key()))
        .and_then(|e| e.value.as_bool())
        .unwrap_or(false)
}

/// How `app` may be opened on this computer.
pub fn access(layers: &Layers, purpose: Purpose, app: ProtectedApp) -> Access {
    decide(
        purpose,
        flag(layers, "protected_apps", app),
        app.can_be_hidden() && flag(layers, "hidden_apps", app),
    )
}

/// Every app's access, by key, for noticing policy changes.
pub fn snapshot(layers: &Layers, purpose: Purpose) -> BTreeMap<String, String> {
    ProtectedApp::ALL
        .into_iter()
        .map(|app| {
            (
                app.key().to_string(),
                access(layers, purpose, app).as_str().to_string(),
            )
        })
        .collect()
}

/// What changed between two snapshots: (app, from, to). An app missing
/// from the old snapshot (first start) counts as no change.
pub fn changes(
    old: &BTreeMap<String, String>,
    new: &BTreeMap<String, String>,
) -> Vec<(String, String, String)> {
    new.iter()
        .filter_map(|(app, to)| {
            let from = old.get(app)?;
            (from != to).then(|| (app.clone(), from.clone(), to.clone()))
        })
        .collect()
}

/// The snapshot as a small file (one `app = "access"` line each).
pub fn snapshot_text(snapshot: &BTreeMap<String, String>) -> String {
    snapshot
        .iter()
        .map(|(k, v)| format!("{k} = \"{v}\"\n"))
        .collect()
}

pub fn parse_snapshot(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let (k, v) = line.split_once('=')?;
            Some((k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        })
        .filter(|(k, _)| ProtectedApp::parse(k).is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_computers_always_open() {
        assert_eq!(decide(Purpose::Personal, true, true), Access::Open);
    }

    #[test]
    fn hidden_wins_over_password() {
        assert_eq!(decide(Purpose::Organization, true, true), Access::Hidden);
        assert_eq!(decide(Purpose::Organization, true, false), Access::Password);
        assert_eq!(decide(Purpose::Organization, false, false), Access::Open);
    }

    #[test]
    fn appearance_studio_can_only_be_password_protected() {
        assert!(!ProtectedApp::AppearanceStudio.can_be_hidden());
        assert!(ProtectedApp::Terminal.can_be_hidden());
    }

    #[test]
    fn policy_changes_are_found() {
        let old: BTreeMap<String, String> = [
            ("terminal".to_string(), "password".to_string()),
            ("appearance_studio".to_string(), "open".to_string()),
        ]
        .into();
        let mut new = old.clone();
        assert!(changes(&old, &new).is_empty());
        new.insert("terminal".into(), "open".into());
        assert_eq!(
            changes(&old, &new),
            vec![(
                "terminal".to_string(),
                "password".to_string(),
                "open".to_string()
            )]
        );
        // Nothing seen before: nothing to report.
        assert!(changes(&BTreeMap::new(), &new).is_empty());
        assert_eq!(parse_snapshot(&snapshot_text(&new)), new);
    }

    #[test]
    fn keys_and_actions() {
        assert_eq!(
            ProtectedApp::parse("appearance_studio"),
            Some(ProtectedApp::AppearanceStudio)
        );
        assert_eq!(ProtectedApp::parse("brave"), None);
        assert_eq!(
            ProtectedApp::Terminal.polkit_action(),
            "org.meridian.terminal.open"
        );
    }
}
