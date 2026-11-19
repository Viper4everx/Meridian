//! `meridian-portal`: Meridian's backend for xdg-desktop-portal (blueprint
//! section 2), the standard way apps ask the desktop for things they may
//! not do on their own.
//!
//! Milestone 9: **screenshots**. An app asking for one gets the same
//! screenshot tool as Ctrl+Shift+S (`meridian-shell screenshot`): the
//! person always sees it and chooses what to take, so apps never capture
//! the screen silently. The picture is saved to Downloads and copied as
//! usual, and the app receives the file. Picking files and sharing the
//! screen join later (Hub, remote help).
//!
//! Started by D-Bus when xdg-desktop-portal first needs it (see
//! system/dbus-1/services and system/xdg-desktop-portal).

use std::collections::HashMap;

use zbus::zvariant::{ObjectPath, OwnedValue, Value};

const BUS_NAME: &str = "org.freedesktop.impl.portal.desktop.meridian";
const PATH: &str = "/org/freedesktop/portal/desktop";

/// Portal answers: done, cancelled by the person, or something else.
const SUCCESS: u32 = 0;
const CANCELLED: u32 = 1;
const OTHER: u32 = 2;

/// A file path as a `file://` address, as portals answer: letters, digits
/// and `/-._~` stay; everything else (spaces, accents) is %-encoded.
pub fn file_uri(path: &str) -> String {
    let mut out = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// What the screenshot tool printed: the saved file's path, if any.
pub fn saved_path(stdout: &str) -> Option<&str> {
    stdout
        .lines()
        .map(str::trim)
        .rfind(|l| l.starts_with('/') && l.ends_with(".png"))
}

struct Screenshot;

#[zbus::interface(name = "org.freedesktop.impl.portal.Screenshot")]
impl Screenshot {
    /// An app asks for a screenshot. Whether it asked to be "interactive"
    /// or not, the tool is shown: the person decides.
    async fn screenshot(
        &self,
        _handle: ObjectPath<'_>,
        app_id: String,
        _parent_window: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        tracing::info!(app = %app_id, "an app asked for a screenshot");
        let output = tokio::process::Command::new("meridian-shell")
            .arg("screenshot")
            .output()
            .await;
        let mut results = HashMap::new();
        let response = match output {
            Ok(out) if out.status.success() => {
                match saved_path(&String::from_utf8_lossy(&out.stdout)) {
                    Some(path) => {
                        if let Ok(uri) = OwnedValue::try_from(Value::from(file_uri(path))) {
                            results.insert("uri".to_string(), uri);
                        }
                        SUCCESS
                    }
                    None => OTHER,
                }
            }
            // Escape or ✕: the person said no.
            Ok(out) if out.status.code() == Some(1) => CANCELLED,
            Ok(_) => OTHER,
            Err(err) => {
                tracing::warn!("screenshot tool did not start: {err}");
                OTHER
            }
        };
        (response, results)
    }

    /// Picking a colour from the screen is not part of Meridian yet.
    async fn pick_color(
        &self,
        _handle: ObjectPath<'_>,
        _app_id: String,
        _parent_window: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        (OTHER, HashMap::new())
    }

    #[zbus(property)]
    fn version(&self) -> u32 {
        2
    }
}

/// "Allow this app to …?" questions. xdg-desktop-portal offers screenshots
/// to apps only when the backend also answers these. Meridian has no such
/// prompt (the blueprint does not describe one), so the answer is always
/// "not allowed": nothing is ever granted without the person. Apps asking
/// for a screenshot in the usual way never reach this; they get the
/// screenshot tool, where the person chooses.
struct Access;

#[zbus::interface(name = "org.freedesktop.impl.portal.Access")]
impl Access {
    #[allow(clippy::too_many_arguments)]
    async fn access_dialog(
        &self,
        _handle: ObjectPath<'_>,
        app_id: String,
        _parent_window: String,
        _title: String,
        _subtitle: String,
        _body: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        tracing::info!(app = %app_id, "access question answered: not allowed");
        (CANCELLED, HashMap::new())
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let _connection = zbus::connection::Builder::session()?
        .name(BUS_NAME)?
        .serve_at(PATH, Screenshot)?
        .serve_at(PATH, Access)?
        .build()
        .await?;
    tracing::info!("portal ready");
    std::future::pending::<()>().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_become_file_addresses() {
        assert_eq!(
            file_uri("/home/amina/Downloads/Screenshot 2026-11-19 14.05.33.png"),
            "file:///home/amina/Downloads/Screenshot%202026-11-19%2014.05.33.png"
        );
        // Accents are written as their bytes.
        assert_eq!(
            file_uri("/home/a/Téléchargements/x.png"),
            "file:///home/a/T%C3%A9l%C3%A9chargements/x.png"
        );
    }

    #[test]
    fn the_saved_file_is_read_from_the_tools_output() {
        assert_eq!(
            saved_path("/home/a/Downloads/Screenshot 1.png\n"),
            Some("/home/a/Downloads/Screenshot 1.png")
        );
        assert_eq!(saved_path(""), None);
        assert_eq!(saved_path("something else\n"), None);
    }
}
