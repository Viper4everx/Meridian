//! Keyboard shortcuts: which key combination means which action.
//!
//! The defaults come from blueprint 7.1. The Shortcuts app (Milestone 8) will
//! let people change them; this table is what it changes.

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

/// Which modifier keys are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The Super key (the Windows-logo key).
    pub logo: bool,
}

/// A key plus modifiers, for example Ctrl+Alt+Right.
///
/// `key` is the lowercase xkb key name ("right", "l", "space", "f4"). Using
/// key *names* rather than positions means a shortcut follows the letter
/// printed on the key, also on French or German keyboards.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyCombo {
    pub mods: Mods,
    pub key: String,
}

/// Everything a system shortcut can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    // Available from Milestone 2.
    NextDesktop,
    PreviousDesktop,
    Lock,
    SnapLeft,
    SnapRight,
    Maximize,
    Restore,
    CloseWindow,
    // Their screens arrive in later milestones.
    Search,
    AllApps,
    WindowSwitcher,
    Messages,
    Clipboard,
    Screenshot,
}

impl Action {
    /// True for actions the compositor can carry out in this milestone.
    /// Until an action is available its keys are left to the app, so nothing
    /// is taken away from people for no visible benefit.
    pub fn available(self) -> bool {
        matches!(
            self,
            Action::NextDesktop
                | Action::PreviousDesktop
                | Action::Lock
                | Action::SnapLeft
                | Action::SnapRight
                | Action::Maximize
                | Action::Restore
                | Action::CloseWindow
                | Action::AllApps
                | Action::Clipboard
                | Action::WindowSwitcher
        )
    }
}

/// Problems reading a key combination written as text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ComboError {
    #[error("\"{0}\" has no key, only modifiers")]
    NoKey(String),
    #[error("\"{0}\" names more than one key")]
    TwoKeys(String),
    #[error("\"{0}\" is empty")]
    Empty(String),
}

impl FromStr for KeyCombo {
    type Err = ComboError;

    /// Reads text like "Ctrl+Alt+Right" or "Super+L". Case does not matter.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.trim().is_empty() {
            return Err(ComboError::Empty(text.to_owned()));
        }
        let mut mods = Mods::default();
        let mut key: Option<String> = None;
        for part in text.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => mods.ctrl = true,
                "alt" => mods.alt = true,
                "shift" => mods.shift = true,
                "super" | "logo" | "meta" => mods.logo = true,
                "" => return Err(ComboError::Empty(text.to_owned())),
                name => {
                    if key.is_some() {
                        return Err(ComboError::TwoKeys(text.to_owned()));
                    }
                    key = Some(name.to_owned());
                }
            }
        }
        let key = key.ok_or_else(|| ComboError::NoKey(text.to_owned()))?;
        Ok(KeyCombo { mods, key })
    }
}

impl fmt::Display for KeyCombo {
    /// Writes the combination the way people read it: "Ctrl+Alt+Right".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<String> = Vec::new();
        if self.mods.logo {
            parts.push("Super".into());
        }
        if self.mods.ctrl {
            parts.push("Ctrl".into());
        }
        if self.mods.alt {
            parts.push("Alt".into());
        }
        if self.mods.shift {
            parts.push("Shift".into());
        }
        let mut key = self.key.clone();
        if let Some(first) = key.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        parts.push(key);
        f.write_str(&parts.join("+"))
    }
}

/// The table of system shortcuts.
#[derive(Debug, Clone)]
pub struct Shortcuts {
    table: HashMap<KeyCombo, Action>,
}

/// Blueprint 7.1 ("Your shortcuts" and "Fixed"), plus the Super+arrow
/// combinations blueprint 4.4 says must keep working, and Alt+F4.
const DEFAULTS: &[(&str, Action)] = &[
    ("Ctrl+Space", Action::Search),
    ("Ctrl+K", Action::Search),
    ("Ctrl+Alt+D", Action::AllApps),
    ("Ctrl+Alt+W", Action::WindowSwitcher),
    ("Ctrl+Alt+M", Action::Messages),
    ("Ctrl+Alt+V", Action::Clipboard),
    ("Ctrl+Shift+S", Action::Screenshot),
    ("Ctrl+Alt+Right", Action::NextDesktop),
    ("Ctrl+Alt+Left", Action::PreviousDesktop),
    ("Super+L", Action::Lock),
    ("Super+Left", Action::SnapLeft),
    ("Super+Right", Action::SnapRight),
    ("Super+Up", Action::Maximize),
    ("Super+Down", Action::Restore),
    ("Alt+F4", Action::CloseWindow),
];

impl Shortcuts {
    /// The built-in defaults.
    pub fn defaults() -> Self {
        let table = DEFAULTS
            .iter()
            .filter_map(|(text, action)| text.parse().ok().map(|combo| (combo, *action)))
            .collect();
        Self { table }
    }

    /// The action for a combination, if it is a system shortcut.
    pub fn lookup(&self, combo: &KeyCombo) -> Option<Action> {
        self.table.get(combo).copied()
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn combo(text: &str) -> KeyCombo {
        text.parse().unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    #[test]
    fn every_default_parses() {
        assert_eq!(Shortcuts::defaults().len(), DEFAULTS.len());
    }

    #[test]
    fn parsing_ignores_case_and_order() {
        assert_eq!(combo("ctrl+ALT+right"), combo("Alt+Ctrl+Right"));
        assert!(combo("Super+l").mods.logo);
        assert_eq!(combo("Control+K"), combo("Ctrl+K"));
    }

    #[test]
    fn bad_combinations_are_refused() {
        assert!(matches!(
            "Ctrl+Alt".parse::<KeyCombo>(),
            Err(ComboError::NoKey(_))
        ));
        assert!(matches!(
            "Ctrl+A+B".parse::<KeyCombo>(),
            Err(ComboError::TwoKeys(_))
        ));
        assert!(matches!("".parse::<KeyCombo>(), Err(ComboError::Empty(_))));
        assert!(matches!(
            "Ctrl++A".parse::<KeyCombo>(),
            Err(ComboError::Empty(_))
        ));
    }

    #[test]
    fn lookups() {
        let s = Shortcuts::defaults();
        assert_eq!(
            s.lookup(&combo("Ctrl+Alt+Right")),
            Some(Action::NextDesktop)
        );
        assert_eq!(s.lookup(&combo("Super+L")), Some(Action::Lock));
        assert_eq!(s.lookup(&combo("Ctrl+K")), Some(Action::Search));
        // Extra modifiers make it a different combination.
        assert_eq!(s.lookup(&combo("Ctrl+Alt+Shift+Right")), None);
        assert_eq!(s.lookup(&combo("Ctrl+C")), None);
    }

    #[test]
    fn display_reads_naturally() {
        assert_eq!(combo("alt+ctrl+right").to_string(), "Ctrl+Alt+Right");
        assert_eq!(combo("super+l").to_string(), "Super+L");
        assert_eq!(combo("shift+ctrl+s").to_string(), "Ctrl+Shift+S");
    }

    #[test]
    fn later_milestone_actions_are_not_available_yet() {
        assert!(Action::Lock.available());
        assert!(!Action::Search.available());
        assert!(!Action::Screenshot.available());
    }
}
