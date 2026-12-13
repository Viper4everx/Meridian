//! Keyboard shortcuts: which key combination means which action, and the
//! rules for changing them (blueprint 7.1, Milestone 8).
//!
//! Everything here is plain logic, tested below. The compositor uses the
//! table; the Shortcuts app uses the catalogue, the checks and the recorder.
//! See docs/architecture/milestone-8.md.

use meridian_config::words::word;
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

/// Everything a shortcut can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    NextDesktop,
    PreviousDesktop,
    /// Bring the next (or previous) window on this desktop forward, like
    /// scrolling over the window switcher's button (your request after
    /// Milestone 15).
    NextWindow,
    PreviousWindow,
    Lock,
    SnapLeft,
    SnapRight,
    Maximize,
    Restore,
    CloseWindow,
    Search,
    AllApps,
    WindowSwitcher,
    Messages,
    Clipboard,
    Screenshot,
    /// Open something: the n-th entry of [`Shortcuts::opener`] (a custom or
    /// IT shortcut).
    Open(usize),
}

impl Action {
    /// True for actions that exist in this milestone. Until an action
    /// exists its keys are left to the app (nothing is taken away for no
    /// visible benefit) and the Shortcuts app does not list it (D28).
    pub fn available(self) -> bool {
        // Messages arrived in Milestone 12: every action now exists.
        true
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

// ------------------------------------------------------------- catalogue

/// One system shortcut as the Shortcuts app lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemShortcut {
    /// Its key in the `[shortcuts]` settings section ("all_apps").
    pub id: &'static str,
    pub name: &'static str,
    pub default: &'static str,
    pub action: Action,
    /// People can change it (otherwise it is "Fixed").
    pub changeable: bool,
}

impl SystemShortcut {
    /// Listed in the Shortcuts app (D28: hidden until its feature exists).
    pub fn shown(&self) -> bool {
        self.action.available() && self.id != "close_window"
    }
}

/// Blueprint 7.1 "Your shortcuts" and "Fixed", the Super+arrow keys of
/// blueprint 4.4, Ctrl+K (the fixed backup for search) and Alt+F4. "Open
/// the app menu" is left out: there is no app menu (D21).
pub const CATALOGUE: &[SystemShortcut] = &[
    sys(
        "all_apps",
        word("Open all apps"),
        "Ctrl+Alt+D",
        Action::AllApps,
        true,
    ),
    sys(
        "window_switcher",
        word("Open the window switcher"),
        "Super+M",
        Action::WindowSwitcher,
        true,
    ),
    sys(
        "clipboard",
        word("Open the Clipboard menu"),
        "Ctrl+Alt+V",
        Action::Clipboard,
        true,
    ),
    sys(
        "next_desktop",
        word("Next desktop"),
        "Ctrl+Alt+Right",
        Action::NextDesktop,
        true,
    ),
    sys(
        "previous_desktop",
        word("Previous desktop"),
        "Ctrl+Alt+Left",
        Action::PreviousDesktop,
        true,
    ),
    sys(
        "next_window",
        word("Bring the next window forward"),
        "Alt+Right",
        Action::NextWindow,
        true,
    ),
    sys(
        "previous_window",
        word("Bring the previous window forward"),
        "Alt+Left",
        Action::PreviousWindow,
        true,
    ),
    sys(
        "search",
        word("Search apps, files and people"),
        "Ctrl+Space",
        Action::Search,
        true,
    ),
    sys(
        "messages",
        word("Open Messages"),
        "Ctrl+Alt+M",
        Action::Messages,
        true,
    ),
    sys(
        "screenshot",
        word("Take a screenshot"),
        "Ctrl+Shift+S",
        Action::Screenshot,
        true,
    ),
    sys("lock", word("Lock screen"), "Super+L", Action::Lock, false),
    sys(
        "snap_left",
        word("Snap the window to the left half"),
        "Super+Left",
        Action::SnapLeft,
        false,
    ),
    sys(
        "snap_right",
        word("Snap the window to the right half"),
        "Super+Right",
        Action::SnapRight,
        false,
    ),
    sys(
        "maximize",
        word("Maximize the window"),
        "Super+Up",
        Action::Maximize,
        false,
    ),
    sys(
        "restore",
        word("Restore the window's size"),
        "Super+Down",
        Action::Restore,
        false,
    ),
    sys(
        "search_backup",
        word("Search (backup)"),
        "Ctrl+K",
        Action::Search,
        false,
    ),
    sys(
        "close_window",
        word("Close the window"),
        "Alt+F4",
        Action::CloseWindow,
        false,
    ),
];

const fn sys(
    id: &'static str,
    name: &'static str,
    default: &'static str,
    action: Action,
    changeable: bool,
) -> SystemShortcut {
    SystemShortcut {
        id,
        name,
        default,
        action,
        changeable,
    }
}

pub fn system(id: &str) -> Option<&'static SystemShortcut> {
    CATALOGUE.iter().find(|s| s.id == id)
}

/// Keys every app relies on; no shortcut may take them (blueprint 7.1).
pub const PROTECTED: &[(&str, &str)] = &[
    ("Ctrl+C", "copy"),
    ("Ctrl+V", "paste"),
    ("Ctrl+X", "cut"),
    ("Ctrl+Z", "undo"),
    ("Ctrl+Y", "redo"),
    ("Ctrl+Shift+Z", "redo"),
    ("Ctrl+S", "save"),
    ("Ctrl+P", "print"),
    ("Ctrl+F", "find"),
    ("Ctrl+A", "select all"),
    ("Alt+F4", "close the window"),
    ("Alt+Left", "back"),
    ("Alt+Right", "forward"),
    ("Alt+Up", "up a level"),
    ("Alt+Down", "down a level"),
];

// ------------------------------------------------------- custom shortcuts

/// What a custom or IT shortcut opens (D28: Folder and Conversation come
/// with Nexus and Messages).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Opens {
    App,
    File,
    Web,
}

impl Opens {
    pub fn as_str(self) -> &'static str {
        match self {
            Opens::App => "app",
            Opens::File => "file",
            Opens::Web => "web",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "app" => Some(Opens::App),
            "file" => Some(Opens::File),
            "web" => Some(Opens::Web),
            _ => None,
        }
    }
}

/// A shortcut that opens something. Never a command: only these three kinds
/// exist, and the compositor checks the target again before opening it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opener {
    pub name: String,
    pub opens: Opens,
    /// A desktop entry id ("vlc.desktop"), a file path, or a web address.
    pub target: String,
    pub keys: KeyCombo,
}

/// Why a saved custom shortcut was skipped.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OpenerError {
    #[error("unknown kind \"{0}\" (only app, file and web)")]
    Kind(String),
    #[error("\"{0}\" is not a web address starting with http:// or https://")]
    Web(String),
    #[error("\"{0}\" is not a full file path")]
    File(String),
    #[error("\"{0}\" is not an app's desktop entry")]
    App(String),
    #[error(transparent)]
    Keys(#[from] ComboError),
}

impl Opener {
    /// Builds one from the four text fields stored in the settings.
    pub fn from_fields(
        name: &str,
        opens: &str,
        target: &str,
        keys: &str,
    ) -> Result<Self, OpenerError> {
        let kind = Opens::parse(opens).ok_or_else(|| OpenerError::Kind(opens.to_string()))?;
        let target = valid_target(kind, target)?;
        let keys: KeyCombo = keys.parse()?;
        let name = if name.trim().is_empty() {
            auto_name(kind, &target, None)
        } else {
            name.trim().to_string()
        };
        Ok(Self {
            name,
            opens: kind,
            target,
            keys,
        })
    }
}

/// The target, checked: only what its kind allows.
pub fn valid_target(kind: Opens, target: &str) -> Result<String, OpenerError> {
    let target = target.trim();
    match kind {
        Opens::Web => web_address(target).ok_or_else(|| OpenerError::Web(target.to_string())),
        Opens::File => {
            let ok = target.starts_with('/') && !target.contains('\n') && target.len() > 1;
            ok.then(|| target.to_string())
                .ok_or_else(|| OpenerError::File(target.to_string()))
        }
        Opens::App => {
            let ok = target.ends_with(".desktop")
                && !target.contains('/')
                && target.len() > ".desktop".len();
            ok.then(|| target.to_string())
                .ok_or_else(|| OpenerError::App(target.to_string()))
        }
    }
}

/// A web address as typed ("example.org", "https://example.org/x"), made
/// complete; None if it is not one.
pub fn web_address(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let full = if lower.starts_with("https://") || lower.starts_with("http://") {
        text.to_string()
    } else if lower.contains("://") {
        // Other kinds of address (file://, javascript:…) are refused.
        return None;
    } else {
        format!("https://{text}")
    };
    let host = host_of(&full)?;
    (host.contains('.') || host == "localhost").then_some(full)
}

fn host_of(address: &str) -> Option<&str> {
    let rest = address.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?;
    (!host.is_empty()).then_some(host)
}

/// "Open VLC", "Open report.pdf", "Open example.org". `app_name` is the
/// app's name as the drawer shows it.
pub fn auto_name(kind: Opens, target: &str, app_name: Option<&str>) -> String {
    let what = match kind {
        Opens::App => app_name
            .map(str::to_string)
            .unwrap_or_else(|| target.trim_end_matches(".desktop").to_string()),
        Opens::File => target.rsplit('/').next().unwrap_or(target).to_string(),
        Opens::Web => host_of(target)
            .map(|h| h.trim_start_matches("www.").to_string())
            .unwrap_or_else(|| target.to_string()),
    };
    format!("Open {what}")
}

// ------------------------------------------------------------------ table

/// Who owns a combination (for "already used for …" and for leaving a
/// shortcut's own keys out of its own check).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    System(&'static str),
    Custom(usize),
    It(usize),
}

#[derive(Debug, Clone)]
struct Entry {
    combo: KeyCombo,
    name: String,
    slot: Slot,
    /// Its feature does not exist yet.
    later: bool,
}

/// The table of shortcuts in use.
#[derive(Debug, Clone)]
pub struct Shortcuts {
    entries: Vec<Entry>,
    table: HashMap<KeyCombo, Action>,
    openers: Vec<Opener>,
}

/// Why a combination cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Must include Ctrl or Alt.
    NeedsCtrlOrAlt,
    /// A key every app relies on: (combination, what it does).
    Protected(String, &'static str),
    /// Taken by another shortcut; `later` when its feature arrives later.
    UsedBy { name: String, later: bool },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::NeedsCtrlOrAlt => f.write_str("Shortcuts need Ctrl or Alt"),
            Refusal::Protected(combo, what) => write!(f, "{combo} is {what} in every app"),
            Refusal::UsedBy { name, later: false } => write!(f, "Already used for {name}"),
            Refusal::UsedBy { name, later: true } => {
                write!(f, "Already used for {name}, which arrives later")
            }
        }
    }
}

impl Shortcuts {
    /// The built-in defaults, with no custom or IT shortcuts.
    pub fn defaults() -> Self {
        Self::build(|_| None, &[], &[])
    }

    /// Builds the table. `chosen(id)` gives the person's (or IT's) keys for a
    /// changeable system shortcut, if changed. Priority when two claim the
    /// same keys: fixed shortcuts, then IT's, then system ones, then the
    /// person's custom ones. Unreadable keys fall back to the default.
    pub fn build(
        chosen: impl Fn(&str) -> Option<String>,
        custom: &[Opener],
        it: &[Opener],
    ) -> Self {
        let mut s = Self {
            entries: Vec::new(),
            table: HashMap::new(),
            openers: Vec::new(),
        };
        let fixed = CATALOGUE.iter().filter(|c| !c.changeable);
        let changeable = CATALOGUE.iter().filter(|c| c.changeable);
        for c in fixed {
            if let Ok(combo) = c.default.parse() {
                s.add(combo, c.action, c.name.to_string(), Slot::System(c.id));
            }
        }
        for (i, o) in it.iter().enumerate() {
            let action = Action::Open(s.openers.len());
            s.openers.push(o.clone());
            s.add(o.keys.clone(), action, o.name.clone(), Slot::It(i));
        }
        for c in changeable {
            let combo = chosen(c.id)
                .and_then(|text| text.parse::<KeyCombo>().ok())
                .or_else(|| c.default.parse().ok());
            if let Some(combo) = combo {
                s.add(combo, c.action, c.name.to_string(), Slot::System(c.id));
            }
        }
        for (i, o) in custom.iter().enumerate() {
            let action = Action::Open(s.openers.len());
            s.openers.push(o.clone());
            s.add(o.keys.clone(), action, o.name.clone(), Slot::Custom(i));
        }
        s
    }

    fn add(&mut self, combo: KeyCombo, action: Action, name: String, slot: Slot) {
        if self.table.contains_key(&combo) {
            return;
        }
        self.table.insert(combo.clone(), action);
        self.entries.push(Entry {
            combo,
            name,
            slot,
            later: !action.available(),
        });
    }

    /// The action for a combination, if it is a shortcut.
    pub fn lookup(&self, combo: &KeyCombo) -> Option<Action> {
        self.table.get(combo).copied()
    }

    /// What `Action::Open(n)` opens.
    pub fn opener(&self, n: usize) -> Option<&Opener> {
        self.openers.get(n)
    }

    /// The keys in use for a system shortcut.
    pub fn keys_of(&self, id: &str) -> Option<&KeyCombo> {
        self.entries
            .iter()
            .find(|e| e.slot == Slot::System(system(id).map_or("", |c| c.id)))
            .map(|e| &e.combo)
    }

    /// Can `combo` be given to `slot`? Its own current keys never count as
    /// a clash.
    pub fn check(&self, combo: &KeyCombo, slot: &Slot) -> Result<(), Refusal> {
        if !combo.mods.ctrl && !combo.mods.alt {
            return Err(Refusal::NeedsCtrlOrAlt);
        }
        for (text, what) in PROTECTED {
            if text.parse::<KeyCombo>().ok().as_ref() == Some(combo) {
                return Err(Refusal::Protected(combo.to_string(), what));
            }
        }
        if let Some(other) = self
            .entries
            .iter()
            .find(|e| &e.combo == combo && &e.slot != slot)
        {
            return Err(Refusal::UsedBy {
                name: other.name.clone(),
                later: other.later,
            });
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }
}

// ---------------------------------------------------------------- recorder

/// How long recording waits for a key (blueprint: 10 seconds).
pub const RECORD_TIMEOUT_MS: u64 = 10_000;

/// What happens while a shortcut is being recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordEvent {
    /// A key with its modifiers; `None` when only modifiers are held so
    /// far (Ctrl alone), which keeps recording going.
    Key(Option<KeyCombo>),
    Escape,
    /// The person clicked elsewhere or the window lost focus.
    FocusLost,
    /// The window is closing.
    Closed,
    /// Time passes (milliseconds since recording began).
    Tick(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recording {
    Waiting,
    /// A combination was pressed (still to be checked and saved).
    Pressed(KeyCombo),
    /// Ended without a new combination; the old one stays.
    Cancelled,
}

/// Recording one shortcut. Always ends: on a combination, Escape, focus
/// lost, the window closing, or 10 seconds without a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorder {
    last_key_ms: u64,
    pub state: Recording,
}

impl Recorder {
    /// Starts at time `now_ms`.
    pub fn start(now_ms: u64) -> Self {
        Self {
            last_key_ms: now_ms,
            state: Recording::Waiting,
        }
    }

    pub fn feed(&mut self, event: RecordEvent) -> &Recording {
        if self.state != Recording::Waiting {
            return &self.state;
        }
        self.state = match event {
            RecordEvent::Key(Some(combo)) => Recording::Pressed(combo),
            RecordEvent::Key(None) => Recording::Waiting,
            RecordEvent::Escape | RecordEvent::FocusLost | RecordEvent::Closed => {
                Recording::Cancelled
            }
            RecordEvent::Tick(now) if now.saturating_sub(self.last_key_ms) >= RECORD_TIMEOUT_MS => {
                Recording::Cancelled
            }
            RecordEvent::Tick(_) => Recording::Waiting,
        };
        &self.state
    }

    /// A modifier was pressed at `now_ms`: the 10 seconds start again.
    pub fn activity(&mut self, now_ms: u64) {
        self.last_key_ms = now_ms;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn combo(text: &str) -> KeyCombo {
        text.parse().unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    fn opener(name: &str, opens: &str, target: &str, keys: &str) -> Opener {
        Opener::from_fields(name, opens, target, keys).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn every_default_parses() {
        for c in CATALOGUE {
            assert!(c.default.parse::<KeyCombo>().is_ok(), "{}", c.default);
        }
        assert_eq!(Shortcuts::defaults().len(), CATALOGUE.len());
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
        assert_eq!(s.lookup(&combo("Alt+Right")), Some(Action::NextWindow));
        assert_eq!(s.lookup(&combo("Alt+Left")), Some(Action::PreviousWindow));
        assert_eq!(s.lookup(&combo("Ctrl+K")), Some(Action::Search));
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
    fn every_feature_now_exists_and_is_listed() {
        assert!(Action::Search.available());
        assert!(Action::Screenshot.available());
        assert!(Action::Messages.available());
        assert!(Action::WindowSwitcher.available());
        let shown: Vec<&str> = CATALOGUE
            .iter()
            .filter(|c| c.shown())
            .map(|c| c.id)
            .collect();
        // Search and Screenshot arrived in Milestone 9, Messages in 12.
        assert!(shown.contains(&"search") && shown.contains(&"screenshot"));
        assert!(shown.contains(&"messages"));
        assert!(shown.contains(&"all_apps") && shown.contains(&"lock"));
        let s = Shortcuts::defaults();
        assert_eq!(s.lookup(&combo("Ctrl+Alt+M")), Some(Action::Messages));
        assert_eq!(
            s.check(&combo("Ctrl+Alt+M"), &Slot::Custom(0)),
            Err(Refusal::UsedBy {
                name: "Open Messages".into(),
                later: false
            })
        );
    }

    #[test]
    fn changes_from_settings_replace_the_default() {
        let s = Shortcuts::build(
            |id| (id == "all_apps").then(|| "Ctrl+Alt+Y".to_string()),
            &[],
            &[],
        );
        assert_eq!(s.lookup(&combo("Ctrl+Alt+Y")), Some(Action::AllApps));
        assert_eq!(s.lookup(&combo("Ctrl+Alt+D")), None);
        assert_eq!(s.keys_of("all_apps"), Some(&combo("Ctrl+Alt+Y")));
        // Unreadable text: the default stays.
        let s = Shortcuts::build(|_| Some("Ctrl+".to_string()), &[], &[]);
        assert_eq!(s.lookup(&combo("Ctrl+Alt+D")), Some(Action::AllApps));
    }

    #[test]
    fn fixed_and_it_shortcuts_win_clashes() {
        // Someone set "Open all apps" to Super+L by editing the file: Lock
        // keeps it.
        let s = Shortcuts::build(
            |id| (id == "all_apps").then(|| "Super+L".to_string()),
            &[opener("", "web", "intranet.example.org", "Super+M")],
            &[opener(
                "Open the intranet",
                "web",
                "intranet.example.org",
                "Ctrl+Alt+I",
            )],
        );
        assert_eq!(s.lookup(&combo("Super+L")), Some(Action::Lock));
        // The custom shortcut clashes with the switcher: the switcher wins.
        assert_eq!(s.lookup(&combo("Super+M")), Some(Action::WindowSwitcher));
        let Some(Action::Open(n)) = s.lookup(&combo("Ctrl+Alt+I")) else {
            panic!("IT shortcut missing")
        };
        assert_eq!(
            s.opener(n).map(|o| o.name.as_str()),
            Some("Open the intranet")
        );
    }

    #[test]
    fn recording_rules() {
        let s = Shortcuts::defaults();
        let me = Slot::System("all_apps");
        assert_eq!(
            s.check(&combo("Super+P"), &me),
            Err(Refusal::NeedsCtrlOrAlt)
        );
        assert_eq!(
            s.check(&combo("Shift+P"), &me),
            Err(Refusal::NeedsCtrlOrAlt)
        );
        assert_eq!(
            s.check(&combo("Ctrl+C"), &me),
            Err(Refusal::Protected("Ctrl+C".into(), "copy"))
        );
        assert!(matches!(
            s.check(&combo("Alt+Left"), &me),
            Err(Refusal::Protected(..))
        ));
        assert!(matches!(
            s.check(&combo("Ctrl+Shift+Z"), &me),
            Err(Refusal::Protected(..))
        ));
        assert_eq!(
            s.check(&combo("Ctrl+Alt+M"), &me),
            Err(Refusal::UsedBy {
                name: "Open Messages".into(),
                later: false
            })
        );
        assert_eq!(
            s.check(&combo("Ctrl+Alt+M"), &me)
                .map_err(|r| r.to_string()),
            Err("Already used for Open Messages".to_string())
        );
        // Its own keys are fine, and so is something free.
        assert_eq!(s.check(&combo("Ctrl+Alt+D"), &me), Ok(()));
        assert_eq!(s.check(&combo("Ctrl+Alt+Y"), &me), Ok(()));
        assert_eq!(s.check(&combo("Alt+Shift+P"), &me), Ok(()));
    }

    #[test]
    fn custom_shortcuts_only_open_things() {
        let o = opener("", "app", "vlc.desktop", "Ctrl+Alt+P");
        assert_eq!(o.name, "Open vlc");
        assert_eq!(o.opens, Opens::App);
        assert!(Opener::from_fields("", "command", "rm -rf /", "Ctrl+Alt+P").is_err());
        assert!(Opener::from_fields("", "app", "/usr/bin/sh", "Ctrl+Alt+P").is_err());
        assert!(Opener::from_fields("", "file", "relative.pdf", "Ctrl+Alt+P").is_err());
        assert!(Opener::from_fields("", "web", "javascript:alert(1)", "Ctrl+Alt+P").is_err());
        assert!(Opener::from_fields("", "web", "file:///etc/passwd", "Ctrl+Alt+P").is_err());
        assert!(Opener::from_fields("", "app", "vlc.desktop", "Ctrl+Alt").is_err());
        let f = opener("", "file", "/home/amina/Documents/report.pdf", "Ctrl+Alt+R");
        assert_eq!(f.name, "Open report.pdf");
    }

    #[test]
    fn web_addresses_are_completed_and_checked() {
        assert_eq!(
            web_address("example.org"),
            Some("https://example.org".into())
        );
        assert_eq!(
            web_address("http://intranet.example.org/a?b"),
            Some("http://intranet.example.org/a?b".into())
        );
        assert_eq!(
            web_address("HTTPS://Example.org"),
            Some("HTTPS://Example.org".into())
        );
        assert_eq!(web_address("not an address"), None);
        assert_eq!(web_address("example"), None);
        assert_eq!(web_address("ftp://example.org"), None);
        assert_eq!(web_address(""), None);
        assert_eq!(
            auto_name(Opens::Web, "https://www.example.org/x", None),
            "Open example.org"
        );
        assert_eq!(
            auto_name(Opens::App, "vlc.desktop", Some("VLC")),
            "Open VLC"
        );
    }

    #[test]
    fn recording_always_ends() {
        let mut r = Recorder::start(0);
        assert_eq!(r.feed(RecordEvent::Key(None)), &Recording::Waiting);
        assert_eq!(r.feed(RecordEvent::Tick(5_000)), &Recording::Waiting);
        assert_eq!(
            r.feed(RecordEvent::Key(Some(combo("Ctrl+Alt+Y")))),
            &Recording::Pressed(combo("Ctrl+Alt+Y"))
        );
        // Once ended, nothing changes it.
        assert_eq!(
            r.feed(RecordEvent::Escape),
            &Recording::Pressed(combo("Ctrl+Alt+Y"))
        );
        for end in [
            RecordEvent::Escape,
            RecordEvent::FocusLost,
            RecordEvent::Closed,
        ] {
            let mut r = Recorder::start(0);
            assert_eq!(r.feed(end), &Recording::Cancelled);
        }
        let mut r = Recorder::start(1_000);
        assert_eq!(r.feed(RecordEvent::Tick(10_999)), &Recording::Waiting);
        assert_eq!(r.feed(RecordEvent::Tick(11_000)), &Recording::Cancelled);
        // Holding a modifier restarts the 10 seconds.
        let mut r = Recorder::start(0);
        r.activity(8_000);
        assert_eq!(r.feed(RecordEvent::Tick(12_000)), &Recording::Waiting);
        assert_eq!(r.feed(RecordEvent::Tick(18_000)), &Recording::Cancelled);
    }
}
