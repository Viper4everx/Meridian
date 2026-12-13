//! Talking to the settings service and the compositor, and finding apps
//! and files to open.

use super::*;

pub(super) async fn settings_call<B>(method: &'static str, body: B) -> Result<(), String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    let conn = zbus::Connection::session()
        .await
        .map_err(|e| e.to_string())?;
    conn.call_method(
        Some(SETTINGS_NAME),
        SETTINGS_PATH,
        Some(SETTINGS_IFACE),
        method,
        &body,
    )
    .await
    .map(|_| ())
    .map_err(|e| match e {
        zbus::Error::MethodError(_, Some(detail), _) => detail,
        other => other.to_string(),
    })
}

/// Turns the compositor's system shortcuts off while recording (it turns
/// them back on by itself after 12 seconds).
pub(super) async fn pause(on: bool) {
    let result = async {
        let conn = zbus::Connection::session().await?;
        conn.call_method(
            Some(COMP_NAME),
            COMP_PATH,
            Some(COMP_IFACE),
            "PauseShortcuts",
            &(on,),
        )
        .await?;
        zbus::Result::Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!("could not pause shortcuts: {err}");
    }
}

pub(super) fn load_layers() -> (Layers, bool) {
    let (purpose, _) = meridian_config::read_purpose(Path::new(meridian_config::PURPOSE_FILE));
    (
        Layers::load(&SettingsDirs::installed(true), purpose),
        purpose.is_organization(),
    )
}

pub(super) fn openers(items: &[StoredShortcut]) -> Vec<Opener> {
    items
        .iter()
        .filter_map(|s| Opener::from_fields(&s.name, &s.opens, &s.target, &s.keys).ok())
        .collect()
}

/// The files a custom shortcut can open: the person's own folders, two
/// levels deep, at most 400.
pub(super) fn home_files() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for folder in ["Documents", "Downloads", "Pictures", "Music", "Videos"] {
        collect(&home.join(folder), 2, &mut out);
    }
    out.sort();
    out.truncate(400);
    out
}

pub(super) fn collect(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let hidden = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with('.'));
        if hidden {
            continue;
        }
        if path.is_dir() {
            if depth > 1 {
                collect(&path, depth - 1, out);
            }
        } else {
            out.push(path);
        }
    }
}
