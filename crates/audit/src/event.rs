//! What can be recorded.
//!
//! The blueprint's rule: never message text, clipboard contents or passwords
//! in any record. Rather than filtering text afterwards, events are a fixed
//! list of kinds, and each kind only has room for what may be recorded. A
//! message event has a field for the conversation and none for the text; a
//! clipboard event has the kind of content and where it came from, nothing
//! else.
//!
//! Rust concept: `#[serde(tag = "kind")]` writes each event as JSON with a
//! `"kind"` field naming the variant, for example
//! `{"kind":"app_opened","app":"foot"}`. `deny_unknown_fields` makes reading
//! fail if a program sends a field that is not listed here, so nothing
//! extra can sneak in.

use meridian_config::Purpose;
use serde::{Deserialize, Serialize};

/// Longest text allowed in any one field.
pub const MAX_FIELD_CHARS: usize = 512;

/// What is written instead of a secret setting's value.
pub const HIDDEN: &str = "(hidden)";

/// Words that mark a setting as secret: its values are never recorded.
const SECRET_WORDS: &[&str] = &["password", "secret", "token", "key", "passphrase", "pin"];

/// How a window was moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowMove {
    Moved,
    Resized,
    SnappedLeft,
    SnappedRight,
    Maximized,
    Restored,
    SentToDesktop { desktop: u8 },
}

/// One thing that happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    // ---- recorded from Milestone 3 on
    SignedIn,
    SignedOut,
    Locked,
    Unlocked,
    /// `app` is the app's identifier (for example `foot`), never a window
    /// title: titles can contain message text.
    AppOpened {
        app: String,
    },
    AppClosed {
        app: String,
    },
    /// Desktops are numbered from 1, as people see them.
    DesktopSwitched {
        to: u8,
    },
    /// No longer recorded (D79: it only filled the log); kept so older
    /// logs still read.
    WindowMoved {
        app: String,
        how: WindowMove,
    },
    /// An administrator password was accepted for `action` (a polkit action
    /// name such as `org.freedesktop.policykit.exec`).
    AdminAccess {
        action: String,
    },
    SettingChanged {
        section: String,
        key: String,
        from: String,
        to: String,
    },
    PurposeChanged {
        from: Purpose,
        to: Purpose,
    },
    LogViewed,
    IntegrityChecked {
        result: String,
    },

    // ---- kinds later milestones fill in; listed now so the whole list is
    // reviewed once
    FileCreated {
        path: String,
    },
    FileRenamed {
        from: String,
        to: String,
    },
    FileTrashed {
        path: String,
    },
    /// A file opened from Nexus (D72), with the app that opens it.
    FileOpened {
        path: String,
        app: String,
    },
    FileDeleted {
        path: String,
    },
    /// A USB stick, memory card or other storage device was plugged in
    /// (Milestone 11). `device` is its name ("SanDisk Ultra, 32 GB").
    StorageConnected {
        device: String,
    },
    StorageRemoved {
        device: String,
    },
    FileShared {
        path: String,
        recipient: String,
        label: String,
        access: String,
    },
    /// The conversation, never the text.
    MessageSent {
        conversation: String,
    },
    /// Work chat (Milestone 18): signing in, contacts and rooms, like
    /// "added a contact" with "Ben Ortiz". Never message text.
    ChatAction {
        action: String,
        target: String,
    },
    /// The kind of content (text, image, file) and the app it came from,
    /// never the content.
    ClipboardCopied {
        content_type: String,
        source_app: String,
    },
    ShortcutChanged {
        action: String,
        from: String,
        to: String,
    },
    TerminalCommand {
        command: String,
    },
    AppearanceChanged {
        what: String,
        from: String,
        to: String,
    },
    RemoteHelp {
        stage: String,
    },
    Screenshot {
        area: String,
    },
    /// A Terminal window was opened (Milestone 10), and whether the
    /// administrator password was asked first.
    TerminalOpened {
        password_required: bool,
    },
    /// IT made an account an auditor, or stopped it being one.
    AuditorChanged {
        user: String,
        added: bool,
    },
    /// An account was made one of IT's administrator accounts, or stopped
    /// being one (Milestone 16: on organization computers only IT is
    /// administrator).
    ItAdminChanged {
        user: String,
        added: bool,
    },
    LogExported {
        file: String,
    },
    /// Settings → Security: the person said a recent sign-in was not them
    /// (Milestone 14). `when` is the sign-in's time as shown.
    SignInReported {
        when: String,
    },
    /// App Center (Milestone 15): a Flathub app installed or removed for
    /// the whole computer, or apps updated (their IDs, comma-separated, or
    /// "all").
    AppInstalled {
        app: String,
    },
    AppRemoved {
        app: String,
    },
    AppsUpdated {
        apps: String,
    },
    /// Screen sharing (D69): an app started or stopped seeing the screen
    /// or one window (`what`: "screen" or "window"). Never what was shown.
    ScreenShared {
        app: String,
        what: String,
        started: bool,
    },
}

/// The groups the Audit Log app (Milestone 10) filters by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Session,
    Apps,
    Desktop,
    Files,
    Sharing,
    Messages,
    Clipboard,
    Settings,
    Admin,
    Terminal,
    Appearance,
    RemoteHelp,
    Screenshots,
    Audit,
}

/// Why an event was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EventError {
    #[error("the event is not valid: {0}")]
    Invalid(String),
    #[error("the field \"{field}\" is longer than {MAX_FIELD_CHARS} characters")]
    TooLong { field: &'static str },
    #[error("the field \"{field}\" is empty")]
    Empty { field: &'static str },
}

fn is_secret_setting(section: &str, key: &str) -> bool {
    let name = format!("{section}.{key}").to_lowercase();
    // Split on anything that is not a letter, so "monkey" is not "key".
    name.split(|c: char| !c.is_ascii_alphabetic())
        .any(|word| SECRET_WORDS.contains(&word))
}

impl Event {
    /// Reads an event sent by another program.
    ///
    /// Besides the type check, the fields received must be exactly the
    /// fields the event has: serde's `deny_unknown_fields` does not cover
    /// kinds without fields (like `signed_in`), so this check closes that gap
    /// for every kind.
    pub fn from_json(json: &str) -> Result<Self, EventError> {
        let invalid = |e: serde_json::Error| EventError::Invalid(e.to_string());
        let received: serde_json::Value = serde_json::from_str(json).map_err(invalid)?;
        let event: Event = serde_json::from_value(received.clone()).map_err(invalid)?;
        // Written back out, the event must be exactly what was received,
        // nested parts included: anything extra was not allowed in.
        if serde_json::to_value(&event).map_err(invalid)? != received {
            return Err(EventError::Invalid(
                "the event has fields that are not allowed".to_string(),
            ));
        }
        Ok(event)
    }

    pub fn to_json(&self) -> String {
        // Serializing these plain types cannot fail.
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn category(&self) -> Category {
        use Event::*;
        match self {
            SignedIn | SignedOut | Locked | Unlocked | SignInReported { .. } => Category::Session,
            AppOpened { .. }
            | AppClosed { .. }
            | AppInstalled { .. }
            | AppRemoved { .. }
            | AppsUpdated { .. } => Category::Apps,
            DesktopSwitched { .. } | WindowMoved { .. } => Category::Desktop,
            AdminAccess { .. } | PurposeChanged { .. } => Category::Admin,
            SettingChanged { .. } | ShortcutChanged { .. } => Category::Settings,
            LogViewed | IntegrityChecked { .. } | LogExported { .. } => Category::Audit,
            FileCreated { .. }
            | FileRenamed { .. }
            | FileTrashed { .. }
            | FileOpened { .. }
            | FileDeleted { .. }
            | StorageConnected { .. }
            | StorageRemoved { .. } => Category::Files,
            FileShared { .. } | ScreenShared { .. } => Category::Sharing,
            MessageSent { .. } | ChatAction { .. } => Category::Messages,
            ClipboardCopied { .. } => Category::Clipboard,
            TerminalCommand { .. } | TerminalOpened { .. } => Category::Terminal,
            AuditorChanged { .. } | ItAdminChanged { .. } => Category::Admin,
            AppearanceChanged { .. } => Category::Appearance,
            RemoteHelp { .. } => Category::RemoteHelp,
            Screenshot { .. } => Category::Screenshots,
        }
    }

    /// Shown in amber in the Audit Log app.
    pub fn is_admin_action(&self) -> bool {
        self.category() == Category::Admin
    }

    /// Shown in red in the Audit Log app.
    /// Everyday things the Audit Log app hides until "All" is chosen
    /// (D79): they are still recorded and still in the log.
    pub fn is_everyday(&self) -> bool {
        use Event::*;
        matches!(
            self,
            Locked
                | Unlocked
                | AppOpened { .. }
                | AppClosed { .. }
                | DesktopSwitched { .. }
                | WindowMoved { .. }
                | MessageSent { .. }
                | ChatAction { .. }
                | ClipboardCopied { .. }
                | AppearanceChanged { .. }
                | TerminalOpened { .. }
        )
    }

    pub fn is_permanent_deletion(&self) -> bool {
        matches!(self, Event::FileDeleted { .. })
    }

    /// Every text field, with its name, for checking.
    fn text_fields(&self) -> Vec<(&'static str, &str)> {
        use Event::*;
        match self {
            SignedIn
            | SignedOut
            | Locked
            | Unlocked
            | DesktopSwitched { .. }
            | LogViewed
            | TerminalOpened { .. }
            | PurposeChanged { .. } => vec![],
            AuditorChanged { user, .. } | ItAdminChanged { user, .. } => vec![("user", user)],
            AppOpened { app } | AppClosed { app } | WindowMoved { app, .. } => vec![("app", app)],
            AdminAccess { action } => vec![("action", action)],
            SettingChanged {
                section,
                key,
                from,
                to,
            } => vec![
                ("section", section),
                ("key", key),
                ("from", from),
                ("to", to),
            ],
            IntegrityChecked { result } => vec![("result", result)],
            StorageConnected { device } | StorageRemoved { device } => vec![("device", device)],
            FileCreated { path } | FileTrashed { path } | FileDeleted { path } => {
                vec![("path", path)]
            }
            FileRenamed { from, to } => vec![("from", from), ("to", to)],
            FileOpened { path, app } => vec![("path", path), ("app", app)],
            FileShared {
                path,
                recipient,
                label,
                access,
            } => vec![
                ("path", path),
                ("recipient", recipient),
                ("label", label),
                ("access", access),
            ],
            MessageSent { conversation } => vec![("conversation", conversation)],
            ChatAction { action, target } => vec![("action", action), ("target", target)],
            ClipboardCopied {
                content_type,
                source_app,
            } => vec![("content_type", content_type), ("source_app", source_app)],
            ShortcutChanged { action, from, to } => {
                vec![("action", action), ("from", from), ("to", to)]
            }
            TerminalCommand { command } => vec![("command", command)],
            AppearanceChanged { what, from, to } => {
                vec![("what", what), ("from", from), ("to", to)]
            }
            RemoteHelp { stage } => vec![("stage", stage)],
            Screenshot { area } => vec![("area", area)],
            LogExported { file } => vec![("file", file)],
            SignInReported { when } => vec![("when", when)],
            AppInstalled { app } | AppRemoved { app } => vec![("app", app)],
            AppsUpdated { apps } => vec![("apps", apps)],
            ScreenShared { app, what, .. } => vec![("app", app), ("what", what)],
        }
    }

    /// Hides secret setting values. Applied by the daemon to every event
    /// before it is stored, whoever sent it.
    pub fn redacted(mut self) -> Self {
        if let Event::SettingChanged {
            section,
            key,
            from,
            to,
        } = &mut self
        {
            if is_secret_setting(section, key) {
                *from = HIDDEN.to_string();
                *to = HIDDEN.to_string();
            }
        }
        self
    }

    /// Checks the limits that types cannot express: no field is overlong,
    /// and names that must be there are not empty.
    pub fn validate(&self) -> Result<(), EventError> {
        for (field, text) in self.text_fields() {
            if text.chars().count() > MAX_FIELD_CHARS {
                return Err(EventError::TooLong { field });
            }
            // "from"/"to" may be empty (a setting that had no value).
            if text.trim().is_empty() && !matches!(field, "from" | "to") {
                return Err(EventError::Empty { field });
            }
        }
        Ok(())
    }

    /// A short, plain description for `meridianctl log`.
    pub fn describe(&self) -> String {
        use Event::*;
        match self {
            SignedIn => "Signed in".into(),
            SignedOut => "Signed out".into(),
            Locked => "Locked the screen".into(),
            Unlocked => "Unlocked the screen".into(),
            AppOpened { app } => format!("Opened {app}"),
            AppClosed { app } => format!("Closed {app}"),
            DesktopSwitched { to } => format!("Switched to desktop {to}"),
            WindowMoved { app, how } => match how {
                WindowMove::Moved => format!("Moved a {app} window"),
                WindowMove::Resized => format!("Resized a {app} window"),
                WindowMove::SnappedLeft => format!("Snapped a {app} window to the left"),
                WindowMove::SnappedRight => format!("Snapped a {app} window to the right"),
                WindowMove::Maximized => format!("Maximized a {app} window"),
                WindowMove::Restored => format!("Restored a {app} window"),
                WindowMove::SentToDesktop { desktop } => {
                    format!("Sent a {app} window to desktop {desktop}")
                }
            },
            AdminAccess { action } => format!("Administrator password accepted ({action})"),
            SettingChanged {
                section,
                key,
                from,
                to,
            } => format!("Changed {section}.{key} from {from} to {to}"),
            PurposeChanged { from, to } => format!("Computer purpose changed from {from} to {to}"),
            LogViewed => "Viewed the audit log".into(),
            IntegrityChecked { result } => format!("Checked the audit log: {result}"),
            FileCreated { path } => format!("Created {path}"),
            FileRenamed { from, to } => format!("Renamed {from} to {to}"),
            FileTrashed { path } => format!("Moved {path} to the Trash"),
            FileOpened { path, app } => format!("Opened {path} with {app}"),
            FileDeleted { path } => format!("Deleted {path} permanently"),
            StorageConnected { device } => format!("Plugged in {device}"),
            StorageRemoved { device } => format!("Removed {device}"),
            FileShared {
                path,
                recipient,
                label,
                access,
            } => format!("Shared {path} with {recipient} ({label}, {access})"),
            MessageSent { conversation } => format!("Sent a message in {conversation}"),
            ChatAction { action, target } if target.is_empty() => upper_first(action),
            ChatAction { action, target } => format!("{}: {target}", upper_first(action)),
            ClipboardCopied {
                content_type,
                source_app,
            } => format!("Copied {content_type} from {source_app}"),
            ShortcutChanged { action, from, to } => {
                format!("Changed the shortcut for {action} from {from} to {to}")
            }
            TerminalCommand { command } => format!("Ran: {command}"),
            AppearanceChanged { what, from, to } => format!("Changed {what} from {from} to {to}"),
            RemoteHelp { stage } => format!("Remote help: {stage}"),
            Screenshot { area } => format!("Took a screenshot ({area})"),
            LogExported { file } => format!("Exported the audit log to {file}"),
            SignInReported { when } => format!("Reported the sign-in of {when} as not theirs"),
            AppInstalled { app } => format!("Installed {app} from Flathub"),
            AppRemoved { app } => format!("Removed {app}"),
            AppsUpdated { apps } => format!("Updated apps: {apps}"),
            ScreenShared { app, what, started } => {
                let thing = if what == "window" {
                    "a window"
                } else {
                    "the screen"
                };
                if *started {
                    format!("Started sharing {thing} with {app}")
                } else {
                    format!("Stopped sharing {thing} with {app}")
                }
            }
            TerminalOpened { password_required } => {
                if *password_required {
                    "Opened Terminal (password required)".into()
                } else {
                    "Opened Terminal".into()
                }
            }
            AuditorChanged { user, added } => {
                if *added {
                    format!("Made {user} an auditor")
                } else {
                    format!("{user} is no longer an auditor")
                }
            }
            ItAdminChanged { user, added } => {
                if *added {
                    format!("Made {user} an IT administrator")
                } else {
                    format!("{user} is no longer an IT administrator")
                }
            }
        }
    }

    /// The Audit Log app's Action and Details columns: what happened, in a
    /// few words, and the particulars.
    pub fn action_and_details(&self) -> (String, String) {
        use Event::*;
        let a = |s: &str| s.to_string();
        match self {
            SignedIn => (a("Signed in"), String::new()),
            SignedOut => (a("Signed out"), String::new()),
            Locked => (a("Locked the screen"), String::new()),
            Unlocked => (a("Unlocked the screen"), String::new()),
            AppOpened { app } => (a("Opened an app"), app.clone()),
            AppClosed { app } => (a("Closed an app"), app.clone()),
            DesktopSwitched { to } => (a("Switched desktop"), format!("Desktop {to}")),
            WindowMoved { app, how } => {
                let how = match how {
                    WindowMove::Moved => "moved".to_string(),
                    WindowMove::Resized => "resized".to_string(),
                    WindowMove::SnappedLeft => "snapped left".to_string(),
                    WindowMove::SnappedRight => "snapped right".to_string(),
                    WindowMove::Maximized => "maximized".to_string(),
                    WindowMove::Restored => "restored".to_string(),
                    WindowMove::SentToDesktop { desktop } => format!("sent to desktop {desktop}"),
                };
                (a("Moved a window"), format!("{app}, {how}"))
            }
            AdminAccess { action } => (a("Administrator password accepted"), action.clone()),
            SettingChanged {
                section,
                key,
                from,
                to,
            } => (
                a("Changed a setting"),
                format!("{section}.{key}: {from} \u{2192} {to}"),
            ),
            PurposeChanged { from, to } => (
                a("Changed the computer's purpose"),
                format!("{from} \u{2192} {to}"),
            ),
            LogViewed => (a("Viewed the audit log"), String::new()),
            IntegrityChecked { result } => (a("Checked the audit log"), result.clone()),
            FileCreated { path } => (a("Created a file"), path.clone()),
            FileRenamed { from, to } => (a("Renamed a file"), format!("{from} \u{2192} {to}")),
            FileTrashed { path } => (a("Moved a file to the Trash"), path.clone()),
            FileOpened { path, app } => (a("Opened a file"), format!("{path} ({app})")),
            FileDeleted { path } => (a("Deleted a file permanently"), path.clone()),
            StorageConnected { device } => (a("Plugged in a storage device"), device.clone()),
            StorageRemoved { device } => (a("Removed a storage device"), device.clone()),
            FileShared {
                path,
                recipient,
                label,
                access,
            } => (
                a("Shared a file"),
                format!("{path} with {recipient} ({label}, {access})"),
            ),
            MessageSent { conversation } => (a("Sent a message"), conversation.clone()),
            ChatAction { action, target } => (upper_first(action), target.clone()),
            ClipboardCopied {
                content_type,
                source_app,
            } => (a("Copied"), format!("{content_type} from {source_app}")),
            ShortcutChanged { action, from, to } => (
                a("Changed a shortcut"),
                format!("{action}: {from} \u{2192} {to}"),
            ),
            TerminalCommand { command } => (a("Ran a command"), command.clone()),
            TerminalOpened { password_required } => (
                a("Opened Terminal"),
                if *password_required {
                    a("password required")
                } else {
                    a("no password required")
                },
            ),
            AppearanceChanged { what, from, to } => (
                a("Changed the appearance"),
                format!("{what}: {from} \u{2192} {to}"),
            ),
            RemoteHelp { stage } => (a("Remote help"), stage.clone()),
            Screenshot { area } => (a("Took a screenshot"), area.clone()),
            ScreenShared { app, what, started } => (
                match (*started, what == "window") {
                    (true, false) => a("Started sharing the screen"),
                    (true, true) => a("Started sharing a window"),
                    (false, false) => a("Stopped sharing the screen"),
                    (false, true) => a("Stopped sharing a window"),
                },
                app.clone(),
            ),
            AuditorChanged { user, added } => (
                if *added {
                    a("Made an auditor")
                } else {
                    a("Removed an auditor")
                },
                user.clone(),
            ),
            ItAdminChanged { user, added } => (
                if *added {
                    a("Made an IT administrator")
                } else {
                    a("Removed an IT administrator")
                },
                user.clone(),
            ),
            LogExported { file } => (a("Exported the audit log"), file.clone()),
            SignInReported { when } => (a("Reported a sign-in to IT"), when.clone()),
            AppInstalled { app } => (a("Installed an app"), app.clone()),
            AppRemoved { app } => (a("Removed an app"), app.clone()),
            AppsUpdated { apps } => (a("Updated apps"), apps.clone()),
        }
    }
}

impl Category {
    /// Every category, in the order of the filter chips.
    pub const ALL: [Category; 14] = [
        Category::Session,
        Category::Apps,
        Category::Files,
        Category::Sharing,
        Category::Messages,
        Category::Clipboard,
        Category::Desktop,
        Category::Settings,
        Category::Appearance,
        Category::Terminal,
        Category::Screenshots,
        Category::RemoteHelp,
        Category::Admin,
        Category::Audit,
    ];

    /// The name people see.
    pub fn label(self) -> &'static str {
        match self {
            Category::Session => "Session",
            Category::Apps => "Apps",
            Category::Desktop => "Desktop",
            Category::Files => "Files",
            Category::Sharing => "Sharing",
            Category::Messages => "Messages",
            Category::Clipboard => "Clipboard",
            Category::Settings => "Settings",
            Category::Admin => "Admin",
            Category::Terminal => "Terminal",
            Category::Appearance => "Appearance",
            Category::RemoteHelp => "Remote help",
            Category::Screenshots => "Screenshots",
            Category::Audit => "Audit",
        }
    }
}

/// "added a contact" → "Added a contact".
fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_round_trip_through_json() {
        let events = [
            Event::SignedIn,
            Event::AppOpened { app: "foot".into() },
            Event::WindowMoved {
                app: "foot".into(),
                how: WindowMove::SentToDesktop { desktop: 2 },
            },
            Event::PurposeChanged {
                from: Purpose::Personal,
                to: Purpose::Organization,
            },
        ];
        for event in events {
            assert_eq!(Event::from_json(&event.to_json()), Ok(event));
        }
        assert_eq!(Event::SignedIn.to_json(), r#"{"kind":"signed_in"}"#);
    }

    #[test]
    fn extra_fields_are_refused() {
        // A program trying to add message text to a message event.
        let json = r#"{"kind":"message_sent","conversation":"Team","text":"secret plans"}"#;
        assert!(matches!(
            Event::from_json(json),
            Err(EventError::Invalid(_))
        ));
        let json = r#"{"kind":"clipboard_copied","content_type":"text","source_app":"brave","content":"x"}"#;
        assert!(Event::from_json(json).is_err());
        let json = r#"{"kind":"signed_in","password":"hunter2"}"#;
        assert!(Event::from_json(json).is_err());
        // Nested parts too.
        let json = r#"{"kind":"window_moved","app":"foot","how":{"sent_to_desktop":{"desktop":2,"note":"x"}}}"#;
        assert!(Event::from_json(json).is_err());
        let json =
            r#"{"kind":"window_moved","app":"foot","how":{"sent_to_desktop":{"desktop":2}}}"#;
        assert!(Event::from_json(json).is_ok());
    }

    #[test]
    fn message_and_clipboard_events_have_no_room_for_content() {
        let message = Event::MessageSent {
            conversation: "Team".into(),
        };
        assert_eq!(
            message.to_json(),
            r#"{"kind":"message_sent","conversation":"Team"}"#
        );
        let copy = Event::ClipboardCopied {
            content_type: "text".into(),
            source_app: "brave".into(),
        };
        assert_eq!(
            copy.to_json(),
            r#"{"kind":"clipboard_copied","content_type":"text","source_app":"brave"}"#
        );
    }

    #[test]
    fn secret_settings_are_hidden() {
        let event = Event::SettingChanged {
            section: "network".into(),
            key: "vpn.password".into(),
            from: "old".into(),
            to: "new".into(),
        }
        .redacted();
        assert!(
            matches!(&event, Event::SettingChanged { from, to, .. } if from == HIDDEN && to == HIDDEN)
        );

        // "monkey" contains "key" but is not a secret word.
        let plain = Event::SettingChanged {
            section: "appearance".into(),
            key: "monkey_mode".into(),
            from: "a".into(),
            to: "b".into(),
        };
        assert_eq!(plain.clone().redacted(), plain);
    }

    #[test]
    fn overlong_and_empty_fields_are_refused() {
        let long = Event::FileCreated {
            path: "x".repeat(MAX_FIELD_CHARS + 1),
        };
        assert_eq!(long.validate(), Err(EventError::TooLong { field: "path" }));
        let empty = Event::AppOpened { app: " ".into() };
        assert_eq!(empty.validate(), Err(EventError::Empty { field: "app" }));
        let ok = Event::SettingChanged {
            section: "security".into(),
            key: "firewall".into(),
            from: String::new(),
            to: "true".into(),
        };
        assert_eq!(ok.validate(), Ok(()));
    }

    #[test]
    fn categories_and_colors() {
        assert_eq!(Event::Locked.category(), Category::Session);
        assert_eq!(Event::LogViewed.category(), Category::Audit);
        assert!(Event::AdminAccess { action: "x".into() }.is_admin_action());
        assert!(Event::FileDeleted { path: "a".into() }.is_permanent_deletion());
        assert!(!Event::FileTrashed { path: "a".into() }.is_permanent_deletion());
    }
}
