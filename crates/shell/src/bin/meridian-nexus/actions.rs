//! Loading a folder, opening files (with the right app, on the right desktop),
//! the audit record, and deleting.

use super::*;
use meridian_config::words::{t, tf};

/// Reads a location in the background.
pub(super) fn load(location: Location) -> Task<Message> {
    let at = location.clone();
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || match &at {
                Location::Folder(path) => files::list(path)
                    .map(|e| (e, Vec::new()))
                    .map_err(|e| reason(&e)),
                Location::Trash => {
                    let items = Trash::home().map(|t| t.list()).unwrap_or_default();
                    let entries = items
                        .iter()
                        .filter_map(|t| {
                            let mut e = Entry::of(&t.path).ok()?;
                            e.name = t
                                .original
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| t.name.clone());
                            Some(e)
                        })
                        .collect();
                    Ok((entries, items))
                }
                // Media: the Music and Videos folders (made if missing).
                Location::Media => {
                    let entries = std::env::var_os("HOME")
                        .map(|home| places::media_folders(Path::new(&home)))
                        .into_iter()
                        .flatten()
                        .filter_map(|dir| {
                            let _ = std::fs::create_dir_all(&dir);
                            Entry::of(&dir).ok()
                        })
                        .collect();
                    Ok((entries, Vec::new()))
                }
                Location::Starred => Ok((
                    saved_drives::config_dir()
                        .map(|d| Starred::load(&d).entries())
                        .unwrap_or_default(),
                    Vec::new(),
                )),
                Location::Cloud(_) => Ok((Vec::new(), Vec::new())),
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
        },
        move |result| Message::Listed(location.clone(), result),
    )
}

/// A problem in words for people.
pub(super) fn reason(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => t("You don't have permission to open this.").into(),
        std::io::ErrorKind::NotFound => t("This isn't there any more.").into(),
        _ => {
            let s = e.to_string();
            // Strip the " (os error N)" ending.
            s.split(" (os error").next().unwrap_or(&s).to_string()
        }
    }
}

// ------------------------------------------------------------------ D-Bus

pub(super) const DESKTOPS: (&str, &str, &str) = (
    "org.meridian.Compositor",
    "/org/meridian/Desktops",
    "org.meridian.Desktops1",
);

pub(super) async fn window_counts() -> Vec<u8> {
    let Ok(conn) = zbus::Connection::session().await else {
        return Vec::new();
    };
    let Ok(reply) = conn
        .call_method(
            Some(DESKTOPS.0),
            DESKTOPS.1,
            Some(DESKTOPS.2),
            "WindowCounts",
            &(),
        )
        .await
    else {
        return Vec::new();
    };
    reply.body().deserialize::<Vec<u8>>().unwrap_or_default()
}

/// Starts a program through the compositor, on `desktop` (0: the current
/// one), so it opens where it should and is recorded like every app.
pub(super) async fn launch(argv: Vec<String>, desktop: u8) -> Result<(), String> {
    let conn = zbus::Connection::session()
        .await
        .map_err(|e| e.to_string())?;
    conn.call_method(
        Some(DESKTOPS.0),
        DESKTOPS.1,
        Some(DESKTOPS.2),
        "Launch",
        &(argv, desktop),
    )
    .await
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// How a path is opened: folders in a new Nexus, files with their usual app.
pub(super) fn opener(path: &Path) -> Vec<String> {
    vec![
        files::opener_program(path, path.is_dir()).into(),
        path.to_string_lossy().into_owned(),
    ]
}

/// Opens a path on a desktop; files opened are recorded in the audit log
/// with the app that opens them (D72; folders are not).
pub(super) fn open_file(path: PathBuf, desktop: u8) -> Task<Message> {
    let open = Task::perform(launch(opener(&path), desktop), Message::Done);
    if path.is_dir() {
        return open;
    }
    let record = Task::perform(
        async move {
            let app = usual_app(&path).await;
            if let Ok(client) = meridian_audit::AuditClient::connect().await {
                let event = Event::FileOpened {
                    path: path.to_string_lossy().into_owned(),
                    app,
                };
                if let Err(err) = client.record(&event).await {
                    tracing::warn!("audit: {err}");
                }
            }
        },
        |()| Message::Recorded,
    );
    Task::batch([open, record])
}

/// Open with…: asks which app (D74); the command that opens the file in
/// it, or `None` when cancelled.
pub(super) fn open_with(path: PathBuf) -> Result<Option<(PathBuf, Vec<String>, String)>, String> {
    use meridian_shell::open_with as ow;
    let mime = ow::mime_of(&path).ok_or(t("Amana doesn't know what kind of file this is."))?;
    let choices = ow::apps_for(&mime);
    if choices.is_empty() {
        return Err(t("No app on this computer opens this kind of file.").into());
    }
    let usual = ow::saved_choice(&mime).or_else(|| {
        std::process::Command::new("xdg-mime")
            .args(["query", "default", &mime])
            .output()
            .ok()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .trim_end_matches(".desktop")
                    .to_string()
            })
    });
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let Some(picked) = ow::ask(name.as_deref(), &choices, usual.as_deref()) else {
        return Ok(None);
    };
    let Some(choice) = choices.iter().find(|c| c.id == picked.id) else {
        return Ok(None);
    };
    if picked.always {
        ow::save_choice(&mime, &choice.id);
    }
    let argv = ow::exec_with(&choice.exec, &path.to_string_lossy());
    Ok(Some((path, argv, choice.id.clone())))
}

/// Records a file opened in a chosen app (audit log, D72).
pub(super) async fn record_opened(path: PathBuf, app: String) {
    if let Ok(client) = meridian_audit::AuditClient::connect().await {
        let event = Event::FileOpened {
            path: path.to_string_lossy().into_owned(),
            app,
        };
        if let Err(err) = client.record(&event).await {
            tracing::warn!("audit: {err}");
        }
    }
}

/// The app that opens a file, for the audit log: Image Viewer for
/// pictures, else the usual app for its type ("org.kde.okular").
pub(super) async fn usual_app(path: &Path) -> String {
    let program = files::opener_program(path, false);
    if program != "xdg-open" {
        return program.into();
    }
    let ask = |args: Vec<String>| async move {
        tokio::process::Command::new("xdg-mime")
            .args(args)
            .output()
            .await
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let kind = ask(vec![
        "query".into(),
        "filetype".into(),
        path.to_string_lossy().into_owned(),
    ])
    .await;
    let app = match kind {
        Some(kind) => ask(vec!["query".into(), "default".into(), kind]).await,
        None => None,
    };
    app.map_or_else(
        || t("its usual app").into(),
        |a| a.trim_end_matches(".desktop").to_string(),
    )
}

/// Records events in the audit log (organization computers keep them;
/// personal computers drop them). Never blocks the window.
pub(super) fn record(events: Vec<Event>) -> Task<Message> {
    Task::perform(
        async move {
            if let Ok(client) = meridian_audit::AuditClient::connect().await {
                for e in &events {
                    if let Err(err) = client.record(e).await {
                        tracing::warn!("audit: {err}");
                    }
                }
            }
        },
        |()| Message::Recorded,
    )
}

pub(super) fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

// ----------------------------------------------------------------- update

pub(super) fn delete(paths: Vec<PathBuf>, permanent: bool, at: Location) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                let trash = Trash::home().ok_or_else(|| t("No Trash").to_string())?;
                let now = trash::now_local();
                let mut elsewhere = Vec::new();
                let mut events = Vec::new();
                for p in &paths {
                    let result = if permanent {
                        match (&at, p.file_name()) {
                            // In the Trash: forget its record too.
                            (Location::Trash, Some(name)) => trash.erase(&name.to_string_lossy()),
                            _ => match std::fs::symlink_metadata(p) {
                                Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
                                _ => std::fs::remove_file(p),
                            },
                        }
                    } else {
                        match trash.put(p, &now) {
                            Err(e) if trash::is_other_drive(&e) => {
                                elsewhere.push(p.clone());
                                Ok(())
                            }
                            other => other.map(|_| ()),
                        }
                    };
                    result.map_err(|e| tf("Could not delete: {v1}", &[("v1", &(reason(&e)))]))?;
                    if !elsewhere.contains(p) {
                        // In the Trash, the original place is what matters.
                        let original = match &at {
                            Location::Trash => p
                                .file_name()
                                .and_then(|n| {
                                    trash
                                        .list()
                                        .into_iter()
                                        .find(|t| t.name == n.to_string_lossy())
                                })
                                .map(|t| t.original)
                                .unwrap_or_else(|| p.clone()),
                            _ => p.clone(),
                        };
                        events.push(if permanent {
                            Event::FileDeleted {
                                path: shown(&original),
                            }
                        } else {
                            Event::FileTrashed { path: shown(p) }
                        });
                    }
                }
                Ok((elsewhere, events))
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
        },
        |result| match result {
            Ok((elsewhere, events)) => Message::Deleted(elsewhere, events),
            Err(why) => Message::Done(Err(why)),
        },
    )
}
