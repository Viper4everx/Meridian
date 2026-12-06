//! Saving the language, formats and keyboard layouts chosen in Settings, on
//! the system bus as `org.meridian.Language1` at `/org/meridian/Language`.
//!
//! Why here: Debian keeps these in its own files (`/etc/default/locale`
//! and `/etc/default/keyboard`) and switches off saving them through the
//! system's locale service (it ships a rule that refuses every program,
//! even root). Found while testing "changes apply right away": Settings
//! could never save them.
//!
//! - Asks for the administrator password (polkit
//!   `org.meridian.language.change`, kept for a few minutes), like the
//!   system's own locale service would.
//! - Only well-formed values are accepted (names like `LANG`, values like
//!   `fr_FR.UTF-8`; layouts like `us,fr`).
//! - The files are written with Debian's own tool (`update-locale`) or a
//!   one-line edit, outside this service's sandbox.
//! - Then the `Changed` signal: the desktop switches at once.

use tracing::{info, warn};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;

use crate::caller::{authorize, identify};

pub const PATH: &str = "/org/meridian/Language";
const ACTION: &str = "org.meridian.language.change";
const KEYBOARD_FILE: &str = "/etc/default/keyboard";

/// The language settings that may be saved.
const NAMES: &[&str] = &[
    "LANG",
    "LANGUAGE",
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

/// Whether `item` is a language setting like `LANG=fr_FR.UTF-8`.
pub fn is_setting(item: &str) -> bool {
    let Some((name, value)) = item.split_once('=') else {
        return false;
    };
    NAMES.contains(&name)
        && !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.@-:".contains(c))
}

/// Whether `layouts` is a list of keyboard layouts like `us,fr`.
pub fn is_layouts(layouts: &str) -> bool {
    !layouts.is_empty()
        && layouts.len() <= 64
        && layouts.split(',').all(|l| {
            !l.is_empty()
                && l.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

fn failed(e: impl std::fmt::Display) -> zbus::fdo::Error {
    zbus::fdo::Error::Failed(e.to_string())
}

/// Runs a command as a separate job outside this service's sandbox (it
/// may not write to /etc) and waits for it.
async fn outside_sandbox(command: &[&str]) -> zbus::fdo::Result<()> {
    let status = tokio::process::Command::new("systemd-run")
        .args([
            "--wait",
            "--quiet",
            "--collect",
            "--service-type=oneshot",
            "--",
        ])
        .args(command)
        .status()
        .await
        .map_err(failed)?;
    if status.success() {
        Ok(())
    } else {
        Err(failed("the setting could not be saved"))
    }
}

pub struct LanguageService;

#[zbus::interface(name = "org.meridian.Language1")]
impl LanguageService {
    /// Saves the language and formats (like `LANG=fr_FR.UTF-8`,
    /// `LC_TIME=de_DE.UTF-8`); anything not listed is cleared.
    async fn set_language(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        settings: Vec<String>,
    ) -> zbus::fdo::Result<()> {
        if settings.is_empty() || !settings.iter().all(|s| is_setting(s)) {
            return Err(zbus::fdo::Error::InvalidArgs(
                "not a language setting".into(),
            ));
        }
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION).await?;
        let mut command = vec!["update-locale", "--reset"];
        command.extend(settings.iter().map(String::as_str));
        outside_sandbox(&command).await?;
        info!(?settings, by = %caller.user, "language saved");
        if let Err(e) = Self::changed(&emitter).await {
            warn!("language changed signal: {e}");
        }
        Ok(())
    }

    /// Saves the keyboard layouts (like `us,fr`; the first is used first).
    async fn set_keyboard_layouts(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        layouts: String,
    ) -> zbus::fdo::Result<()> {
        if !is_layouts(&layouts) {
            return Err(zbus::fdo::Error::InvalidArgs("not keyboard layouts".into()));
        }
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION).await?;
        // Variants belong to the old layouts: cleared with them.
        let edit =
            format!("s/^XKBLAYOUT=.*/XKBLAYOUT=\"{layouts}\"/; s/^XKBVARIANT=.*/XKBVARIANT=\"\"/");
        outside_sandbox(&["sed", "-i", "-e", &edit, KEYBOARD_FILE]).await?;
        info!(%layouts, by = %caller.user, "keyboard layouts saved");
        if let Err(e) = Self::changed(&emitter).await {
            warn!("language changed signal: {e}");
        }
        Ok(())
    }

    /// The language or keyboard layouts were saved.
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_well_formed_values() {
        assert!(is_setting("LANG=fr_FR.UTF-8"));
        assert!(is_setting("LC_TIME=de_DE.UTF-8"));
        assert!(is_setting("LANG=sr_RS.UTF-8@latin"));
        assert!(!is_setting("LANG="));
        assert!(!is_setting("PATH=/tmp"));
        assert!(!is_setting("LANG=fr; rm -rf /"));
        assert!(!is_setting("LANG=a b"));
        assert!(is_layouts("us"));
        assert!(is_layouts("us,fr"));
        assert!(!is_layouts(""));
        assert!(!is_layouts("us,"));
        assert!(!is_layouts("us\"/; s/x/y"));
        assert!(!is_layouts("US"));
    }
}
