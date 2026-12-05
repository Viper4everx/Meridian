//! Dragging files out of Nexus into other apps (your answer after the
//! third-party app tests, D64). Pressing on a file and moving the mouse a
//! little starts the drag; the compositor runs it, because Nexus's toolkit
//! can't start a drag between apps itself.
//!
//! Apps in a sandbox (Flatpak) can't open files by their path, so the files
//! are also handed to the document portal, which gives a key the app uses
//! to receive them (read-only).

use std::collections::HashMap;
use std::path::PathBuf;

use zbus::zvariant::{Fd, Value};

/// How far (in pixels) the mouse moves with the button down before a
/// press becomes a drag, so an ordinary click never starts one.
pub const DRAG_DISTANCE: f32 = 8.0;

/// Whether moving from `from` to `to` with the button down starts a drag.
pub fn starts_drag(from: (f32, f32), to: (f32, f32)) -> bool {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    dx * dx + dy * dy >= DRAG_DISTANCE * DRAG_DISTANCE
}

/// Hands the files to the document portal for apps in a sandbox. Empty
/// when there is no portal (the drag still works for other apps).
pub async fn transfer_key(conn: &zbus::Connection, paths: &[PathBuf]) -> String {
    const DEST: &str = "org.freedesktop.portal.Documents";
    const PATH: &str = "/org/freedesktop/portal/documents";
    const IFACE: &str = "org.freedesktop.portal.FileTransfer";
    let files: Vec<std::fs::File> = paths
        .iter()
        .filter_map(|p| std::fs::File::open(p).ok())
        .collect();
    if files.is_empty() {
        return String::new();
    }
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("writable", Value::from(false));
    options.insert("autostop", Value::from(true));
    let Ok(reply) = conn
        .call_method(Some(DEST), PATH, Some(IFACE), "StartTransfer", &(options,))
        .await
    else {
        return String::new();
    };
    let Ok(key) = reply.body().deserialize::<String>() else {
        return String::new();
    };
    let fds: Vec<Fd<'_>> = files.iter().map(Fd::from).collect();
    let none: HashMap<&str, Value<'_>> = HashMap::new();
    match conn
        .call_method(
            Some(DEST),
            PATH,
            Some(IFACE),
            "AddFiles",
            &(key.as_str(), fds, none),
        )
        .await
    {
        Ok(_) => key,
        Err(err) => {
            tracing::warn!("document portal refused the files: {err}");
            String::new()
        }
    }
}

/// One connection kept open for as long as Nexus runs: the document
/// portal forgets the files as soon as the connection that gave them
/// closes, which would be before the other app asks for them.
static CONNECTION: std::sync::Mutex<Option<zbus::Connection>> = std::sync::Mutex::new(None);

async fn connection() -> Option<zbus::Connection> {
    if let Some(conn) = CONNECTION.lock().ok().and_then(|c| c.clone()) {
        return Some(conn);
    }
    let conn = zbus::Connection::session().await.ok()?;
    if let Ok(mut kept) = CONNECTION.lock() {
        *kept = Some(conn.clone());
    }
    Some(conn)
}

/// Asks the compositor to drag `paths` while the button is still down.
pub async fn drag_out(paths: Vec<PathBuf>) {
    let Some(conn) = connection().await else {
        return;
    };
    let key = transfer_key(&conn, &paths).await;
    let paths: Vec<String> = paths
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    if let Err(err) = conn
        .call_method(
            Some("org.meridian.Compositor"),
            "/org/meridian/Desktops",
            Some("org.meridian.Desktops1"),
            "DragFiles",
            &(paths, key),
        )
        .await
    {
        tracing::warn!("could not start the drag: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_is_not_a_drag() {
        assert!(!starts_drag((100.0, 100.0), (100.0, 100.0)));
        assert!(!starts_drag((100.0, 100.0), (104.0, 105.0)));
        assert!(starts_drag((100.0, 100.0), (108.0, 100.0)));
        assert!(starts_drag((100.0, 100.0), (94.0, 94.0)));
    }
}
