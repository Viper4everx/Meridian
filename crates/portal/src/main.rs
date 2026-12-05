//! `meridian-portal`: Meridian's backend for xdg-desktop-portal (blueprint
//! section 2), the standard way apps ask the desktop for things they may
//! not do on their own.
//!
//! Milestone 9: **screenshots**. An app asking for one gets the same
//! screenshot tool as Ctrl+Shift+S (`meridian-shell screenshot`): the
//! person always sees it and chooses what to take, so apps never capture
//! the screen silently. The picture is saved to Downloads and copied as
//! usual, and the app receives the file.
//!
//! Milestone 11: **Open and Save windows** (your answer, decision D35).
//! Apps asking for one get Nexus in its choosing mode
//! (`meridian-nexus --choose …`), with its sidebar and folders. Sharing the
//! screen joins with remote help.
//!
//! After the third-party app tests (your answer, D64): **settings** (light
//! or dark, accent colour), **notifications**, and **opening links and
//! files** in another app (an app chooser that picks the usual app).
//!
//! D68 (your answer): **screen sharing** for video calls and recorders,
//! with a "what to share" window (screencast.rs), and a **camera**
//! question for apps from Flathub.
//!
//! Started by D-Bus when xdg-desktop-portal first needs it (see
//! system/dbus-1/services and system/xdg-desktop-portal).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use zbus::zvariant::{ObjectPath, OwnedValue, Value};

const BUS_NAME: &str = "org.freedesktop.impl.portal.desktop.meridian";
const PATH: &str = "/org/freedesktop/portal/desktop";

/// Portal answers: done, cancelled by the person, or something else.
mod chooser;
mod notify;
mod screencast;
mod settings;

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

/// "Allow this app to …?" questions. xdg-desktop-portal asks these
/// before it gives an app something. Only the camera gets a question (D68,
/// your answer): the person sees "Allow … to use the camera?" and the
/// standard portal service remembers the answer for that app. Anything
/// else is "not allowed", as before: Meridian has no other such prompt, so
/// nothing else is ever granted without the person (apps asking for a
/// screenshot in the usual way get the screenshot tool instead).
struct Access;

/// The standard portal service marks its camera question with this icon.
pub fn is_camera_question(options: &HashMap<String, OwnedValue>) -> bool {
    matches!(
        options.get("icon").map(|v| &**v),
        Some(Value::Str(icon)) if icon.as_str() == "camera-web-symbolic"
    )
}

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
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        if !is_camera_question(&options) {
            tracing::info!(app = %app_id, "access question answered: not allowed");
            return (CANCELLED, HashMap::new());
        }
        let mut args = vec!["ask-camera".to_string()];
        if !app_id.is_empty() {
            args.extend(["--app".to_string(), app_id.clone()]);
        }
        let answer = tokio::process::Command::new("meridian-shell")
            .args(args)
            .status()
            .await;
        let allowed = answer.is_ok_and(|s| s.success());
        tracing::info!(app = %app_id, allowed, "camera question answered");
        (if allowed { SUCCESS } else { CANCELLED }, HashMap::new())
    }
}

/// The arguments for Nexus's Open or Save window from a portal request.
pub fn chooser_args(save: bool, title: &str, options: &HashMap<String, OwnedValue>) -> Vec<String> {
    let flag = |key: &str| matches!(options.get(key).map(|v| &**v), Some(Value::Bool(true)));
    let text = |key: &str| match options.get(key).map(|v| &**v) {
        Some(Value::Str(s)) => Some(s.to_string()),
        _ => None,
    };
    let mut args = vec![
        "--choose".to_string(),
        if save { "save" } else { "open" }.into(),
    ];
    if !save && flag("multiple") {
        args.push("--multiple".into());
    }
    if !save && flag("directory") {
        args.push("--folders".into());
    }
    if !title.trim().is_empty() {
        args.extend(["--title".into(), title.to_string()]);
    }
    if let Some(name) = text("current_name").filter(|_| save) {
        args.extend(["--name".into(), name]);
    }
    // The starting folder comes as bytes ending in a 0.
    if let Some(Value::Array(bytes)) = options.get("current_folder").map(|v| &**v) {
        let raw: Vec<u8> = bytes
            .iter()
            .filter_map(|b| match b {
                Value::U8(b) => Some(*b),
                _ => None,
            })
            .take_while(|b| *b != 0)
            .collect();
        if let Ok(folder) = String::from_utf8(raw) {
            if folder.starts_with('/') {
                args.extend(["--folder".into(), folder]);
            }
        }
    }
    args
}

async fn choose(
    save: bool,
    app_id: &str,
    title: &str,
    options: &HashMap<String, OwnedValue>,
) -> (u32, HashMap<String, OwnedValue>) {
    tracing::info!(app = %app_id, save, "an app asked for a file window");
    let output = tokio::process::Command::new("meridian-nexus")
        .args(chooser_args(save, title, options))
        .output()
        .await;
    let mut results = HashMap::new();
    let response = match output {
        Ok(out) if out.status.success() => {
            let uris: Vec<String> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|l| l.starts_with('/'))
                .map(file_uri)
                .collect();
            if uris.is_empty() {
                CANCELLED
            } else {
                if let Ok(v) = OwnedValue::try_from(Value::from(uris)) {
                    results.insert("uris".to_string(), v);
                }
                SUCCESS
            }
        }
        Ok(_) => CANCELLED,
        Err(err) => {
            tracing::warn!("Nexus did not start: {err}");
            OTHER
        }
    };
    (response, results)
}

/// Open and Save windows for apps (Nexus's choosing mode).
struct FileChooser;

#[zbus::interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl FileChooser {
    async fn open_file(
        &self,
        _handle: ObjectPath<'_>,
        app_id: String,
        _parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        choose(false, &app_id, &title, &options).await
    }

    async fn save_file(
        &self,
        _handle: ObjectPath<'_>,
        app_id: String,
        _parent_window: String,
        title: String,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        choose(true, &app_id, &title, &options).await
    }

    /// Saving several files: the app gets a folder to save them in.
    async fn save_files(
        &self,
        _handle: ObjectPath<'_>,
        app_id: String,
        _parent_window: String,
        title: String,
        mut options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        if let Ok(v) = OwnedValue::try_from(Value::from(true)) {
            options.insert("directory".into(), v);
        }
        choose(false, &app_id, &title, &options).await
    }

    #[zbus(property)]
    fn version(&self) -> u32 {
        3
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
    let look = Arc::new(Mutex::new(settings::Look::current()));
    let notes = notify::Notes::default();
    let connection = zbus::connection::Builder::session()?
        .name(BUS_NAME)?
        .serve_at(PATH, Screenshot)?
        .serve_at(PATH, Access)?
        .serve_at(PATH, FileChooser)?
        .serve_at(PATH, settings::Settings { look: look.clone() })?
        .serve_at(
            PATH,
            notify::Notification {
                notes: notes.clone(),
            },
        )?
        .serve_at(PATH, chooser::AppChooser)?
        .serve_at(PATH, screencast::ScreenCast::default())?
        .build()
        .await?;
    tokio::spawn(settings::watch(connection.clone(), PATH, look));
    tokio::spawn(notify::watch(connection.clone(), PATH, notes));
    tracing::info!("portal ready");
    std::future::pending::<()>().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_window_requests_become_hub_arguments() {
        let mut options: HashMap<String, OwnedValue> = HashMap::new();
        let put = |o: &mut HashMap<String, OwnedValue>, k: &str, v: Value<'static>| {
            if let Ok(v) = OwnedValue::try_from(v) {
                o.insert(k.into(), v);
            }
        };
        put(&mut options, "multiple", Value::from(true));
        put(
            &mut options,
            "current_folder",
            Value::from(b"/home/a/Documents\0".to_vec()),
        );
        assert_eq!(
            chooser_args(false, "Upload a file", &options),
            [
                "--choose",
                "open",
                "--multiple",
                "--title",
                "Upload a file",
                "--folder",
                "/home/a/Documents"
            ]
        );
        let mut save: HashMap<String, OwnedValue> = HashMap::new();
        put(&mut save, "current_name", Value::from("page.html"));
        put(&mut save, "multiple", Value::from(true));
        assert_eq!(
            chooser_args(true, "", &save),
            ["--choose", "save", "--name", "page.html"]
        );
    }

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
