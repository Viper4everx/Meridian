//! Language, formats and keyboard layouts take effect at once (your
//! request), instead of at the next sign-in.
//!
//! Settings saves them through Meridian's system service, which then
//! announces the change on the system bus. This part of the compositor
//! listens for that announcement, reads Debian's files, and:
//! - switches the keyboard layouts right away;
//! - gives apps opened from then on the new language and formats (apps
//!   already open keep theirs until they are opened again: a program reads
//!   its language when it starts);
//! - starts the top bar and the window switcher again, so they follow it
//!   (right-to-left languages turn them around).
//!
//! Rust concept: the listening runs on the bus thread (async); what it
//! finds is sent to the compositor's main loop as a [`Language`] value.

use smithay::reexports::calloop::channel;

use crate::keyboard::Layout;

/// Every language setting a program reads, so old ones can be cleared.
pub const NAMES: &[&str] = &[
    "LANG",
    "LANGUAGE",
    "LC_ALL",
    "LC_CTYPE",
    "LC_NUMERIC",
    "LC_TIME",
    "LC_COLLATE",
    "LC_MONETARY",
    "LC_MESSAGES",
    "LC_PAPER",
    "LC_NAME",
    "LC_ADDRESS",
    "LC_TELEPHONE",
    "LC_MEASUREMENT",
    "LC_IDENTIFICATION",
];

/// The system's language settings and keyboard layouts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Language {
    /// Like ("LANG", "fr_FR.UTF-8"), sorted by name.
    pub locale: Vec<(String, String)>,
    pub keyboard: Layout,
}

/// The locale service's list ("LANG=fr_FR.UTF-8", ...) as pairs, keeping
/// only real language settings with a value.
pub fn pairs(list: &[String]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = list
        .iter()
        .filter_map(|item| item.split_once('='))
        .filter(|(name, value)| NAMES.contains(name) && !value.is_empty())
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// The language settings this compositor was started with.
pub fn from_environment() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = NAMES
        .iter()
        .filter_map(|name| {
            std::env::var(name)
                .ok()
                .filter(|v| !v.is_empty())
                .map(|v| (name.to_string(), v))
        })
        .collect();
    out.sort();
    out
}

/// Whether a language's text reads right to left (Arabic, Hebrew, ...).
pub fn is_rtl_code(lang: &str) -> bool {
    ["ar", "he", "fa", "ur", "yi", "ps", "dv", "ckb"]
        .iter()
        .any(|code| lang == *code || lang.starts_with(&format!("{code}_")))
}

/// The language messages are shown in: LC_ALL, then LC_MESSAGES, then LANG.
pub fn messages_language(locale: &[(String, String)]) -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| locale.iter().find(|(n, _)| n == name))
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

/// Tells the session's service manager and D-Bus about the new language,
/// then starts the top bar and the window switcher again. Runs on its own
/// thread: it waits for other programs.
pub fn pass_on(locale: Vec<(String, String)>) {
    std::thread::spawn(move || {
        let run = |args: Vec<String>| {
            let _ = std::process::Command::new(&args[0])
                .args(&args[1..])
                .status();
        };
        let mut unset = vec![
            "systemctl".to_string(),
            "--user".into(),
            "unset-environment".into(),
        ];
        unset.extend(NAMES.iter().map(|n| n.to_string()));
        run(unset);
        let assignments: Vec<String> = locale.iter().map(|(n, v)| format!("{n}={v}")).collect();
        let mut set = vec![
            "systemctl".to_string(),
            "--user".into(),
            "set-environment".into(),
        ];
        set.extend(assignments.iter().cloned());
        run(set);
        let mut dbus = vec![
            "dbus-update-activation-environment".to_string(),
            "--systemd".into(),
        ];
        dbus.extend(assignments);
        run(dbus);
        run(vec![
            "systemctl".into(),
            "--user".into(),
            "try-restart".into(),
            "meridian-shell.service".into(),
            "meridian-switcher.service".into(),
        ]);
    });
}

/// Listens on the system bus for Meridian's "language saved" signal
/// (`org.meridian.Language1.Changed`). Runs for as long as the session.
pub async fn watch(requests: channel::Sender<crate::desktops_bus::Request>) {
    use futures_util::StreamExt;
    let Ok(connection) = zbus::Connection::system().await else {
        return tracing::warn!("language changes will apply at the next sign-in");
    };
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.meridian.Language1")
        .and_then(|b| b.member("Changed"))
        .map(|b| b.build());
    let Ok(rule) = rule else { return };
    let Ok(mut signals) = zbus::MessageStream::for_match_rule(rule, &connection, Some(16)).await
    else {
        return tracing::warn!("language changes will apply at the next sign-in");
    };
    while let Some(Ok(_)) = signals.next().await {
        let _ = requests.send(crate::desktops_bus::Request::Language(read()));
    }
}

/// The saved settings, from Debian's files.
fn read() -> Language {
    let locale = std::fs::read_to_string("/etc/default/locale")
        .map(|text| locale_file(&text))
        .unwrap_or_default();
    Language {
        locale,
        keyboard: crate::keyboard::installed(),
    }
}

/// The language settings in /etc/default/locale (`LANG=fr_FR.UTF-8` lines,
/// maybe in quotes).
pub fn locale_file(text: &str) -> Vec<(String, String)> {
    let lines: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.replace(['"', '\''], ""))
        .collect();
    pairs(&lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_locale_services_list() {
        let list = vec![
            "LC_TIME=de_DE.UTF-8".to_string(),
            "LANG=fr_FR.UTF-8".to_string(),
            "NOT_A_LANGUAGE=x".to_string(),
            "LC_PAPER=".to_string(),
        ];
        assert_eq!(
            pairs(&list),
            vec![
                ("LANG".to_string(), "fr_FR.UTF-8".to_string()),
                ("LC_TIME".to_string(), "de_DE.UTF-8".to_string()),
            ]
        );
        assert_eq!(messages_language(&pairs(&list)), "fr_FR.UTF-8");
        let arabic = pairs(&["LANG=ar_EG.UTF-8".to_string()]);
        assert!(is_rtl_code(&messages_language(&arabic)));
        assert!(!is_rtl_code("en_GB.UTF-8"));
        assert_eq!(
            locale_file(
                "#  File generated by update-locale\nLANG=\"fr_FR.UTF-8\"\nLC_TIME=de_DE.UTF-8\n"
            ),
            vec![
                ("LANG".to_string(), "fr_FR.UTF-8".to_string()),
                ("LC_TIME".to_string(), "de_DE.UTF-8".to_string()),
            ]
        );
    }
}
