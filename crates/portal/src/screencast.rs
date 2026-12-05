//! Screen sharing for apps (D68, your answer): video calls in Brave, Zoom,
//! Teams, Discord and screen recorders ask here to share the screen.
//!
//! 1. `CreateSession`: an app starts asking. A small "session" object is
//!    made that the app can close later.
//! 2. `SelectSources`: what the app can take (screens, windows), and
//!    whether it wants the pointer in the picture.
//! 3. `Start`: the person picks what to share in Meridian's "what to
//!    share" window (`meridian-shell share`). Nothing is shared without
//!    that choice. Then the compositor starts a video stream of it and the
//!    app gets the stream's number.
//! 4. The session is closed (the app stops sharing, or quits): the
//!    compositor stops the stream.
//!
//! Remembering the choice: an app may ask for its choice to be kept
//! ("persist mode"). Browsers do this because they first show a small
//! preview and then start the real sharing; without it the person would
//! be asked twice. Meridian keeps the choice only while the app stays
//! open (the portal service keeps it in memory, never on disk); after the
//! app quits, the person is asked again.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use meridian_audit::{AuditClient, Event};
use tokio::sync::oneshot;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::{CANCELLED, OTHER, SUCCESS};

const COMPOSITOR: &str = "org.meridian.Compositor";
const COMPOSITOR_PATH: &str = "/org/meridian/Desktops";
const COMPOSITOR_IFACE: &str = "org.meridian.Desktops1";

/// Screens (1) and windows (2) can be shared.
const SOURCE_SCREEN: u32 = 1;
const SOURCE_WINDOW: u32 = 2;
/// The pointer can be left out (1) or drawn into the picture (2).
const CURSOR_HIDDEN: u32 = 1;
const CURSOR_EMBEDDED: u32 = 2;
/// Keep the choice only while the app runs (never 2, "until revoked").
const PERSIST_WHILE_OPEN: u32 = 1;
/// The label on remembered choices, so only Meridian's own are read back.
const RESTORE_VENDOR: &str = "meridian";
const RESTORE_VERSION: u32 = 1;

/// One app's sharing request.
#[derive(Debug, Clone, Default)]
struct Session {
    app_id: String,
    /// What the app can take (SOURCE_*), 0 = not said yet.
    types: u32,
    pointer: bool,
    /// The app wants the choice kept while it is open.
    remember: bool,
    /// The choice kept from earlier ("screen NAME" or "window ID").
    restored: Option<String>,
    /// The PipeWire streams the compositor made for it.
    nodes: Vec<u32>,
    /// What is being shared ("screen" or "window") once sharing started.
    what: Option<String>,
}

type Sessions = Arc<Mutex<HashMap<OwnedObjectPath, Session>>>;
/// The "you are sharing" label of each session (D69). Dropping the
/// sender closes the label.
type Labels = Arc<Mutex<HashMap<OwnedObjectPath, oneshot::Sender<()>>>>;

#[derive(Default)]
pub struct ScreenCast {
    sessions: Sessions,
    labels: Labels,
}

fn number(options: &HashMap<String, OwnedValue>, key: &str) -> Option<u32> {
    match options.get(key).map(|v| &**v) {
        Some(Value::U32(n)) => Some(*n),
        _ => None,
    }
}

/// What the "what to share" window printed: ("screen", name) or
/// ("window", number). `None` when the person cancelled.
pub fn parse_choice(stdout: &str) -> Option<(String, String)> {
    let line = stdout.lines().map(str::trim).find(|l| !l.is_empty())?;
    let (kind, target) = line.split_once(' ')?;
    matches!(kind, "screen" | "window")
        .then(|| (kind.to_string(), target.trim().to_string()))
        .filter(|(_, t)| !t.is_empty())
}

/// A choice kept from earlier: `restore_data` is ("meridian", 1, "screen
/// NAME" or "window ID"). Anything else is ignored (the person is asked).
pub fn restored_choice(value: &Value<'_>) -> Option<String> {
    let Value::Structure(s) = value else {
        return None;
    };
    let [Value::Str(vendor), Value::U32(version), data] = s.fields() else {
        return None;
    };
    if vendor.as_str() != RESTORE_VENDOR || *version != RESTORE_VERSION {
        return None;
    }
    let data = match data {
        Value::Value(inner) => &**inner,
        other => other,
    };
    match data {
        Value::Str(choice) => parse_choice(choice.as_str()).map(|(k, t)| format!("{k} {t}")),
        _ => None,
    }
}

/// The `restore_data` to keep for this choice.
fn restore_data(kind: &str, target: &str) -> Option<OwnedValue> {
    let structure = zbus::zvariant::StructureBuilder::new()
        .add_field(RESTORE_VENDOR)
        .add_field(RESTORE_VERSION)
        .append_field(Value::Value(Box::new(Value::from(format!(
            "{kind} {target}"
        )))))
        .build()
        .ok()?;
    OwnedValue::try_from(Value::Structure(structure)).ok()
}

/// The arguments for the "what to share" window.
pub fn picker_args(types: u32, app_id: &str) -> Vec<String> {
    let mut args = vec!["share".to_string()];
    let types = if types == 0 { SOURCE_SCREEN } else { types };
    if types & SOURCE_SCREEN != 0 {
        args.push("--screens".into());
    }
    if types & SOURCE_WINDOW != 0 {
        args.push("--windows".into());
    }
    if !app_id.is_empty() {
        args.extend(["--app".into(), app_id.to_string()]);
    }
    args
}

async fn compositor() -> zbus::Result<zbus::Connection> {
    zbus::Connection::session().await
}

/// Asks the compositor to stop these streams.
async fn stop(nodes: &[u32]) {
    let Ok(conn) = compositor().await else {
        return;
    };
    for node in nodes {
        let _ = conn
            .call_method(
                Some(COMPOSITOR),
                COMPOSITOR_PATH,
                Some(COMPOSITOR_IFACE),
                "StopCast",
                &(*node,),
            )
            .await;
    }
}

/// Writes "started/stopped sharing" into the activity log (D69). The
/// log keeps it only on organization computers; elsewhere it is ignored.
fn record(app_id: &str, what: &str, started: bool) {
    let event = Event::ScreenShared {
        app: if app_id.is_empty() {
            "an app".into()
        } else {
            app_id.to_string()
        },
        what: what.to_string(),
        started,
    };
    tokio::spawn(async move {
        let result = match AuditClient::connect().await {
            Ok(client) => client.record(&event).await,
            Err(err) => Err(err),
        };
        if let Err(err) = result {
            tracing::debug!("the activity log did not take the sharing: {err}");
        }
    });
}

/// Ends one sharing session: stops the streams, closes the label, logs
/// the stop and tells the app. Does nothing if it already ended.
async fn end(
    sessions: &Sessions,
    labels: &Labels,
    connection: &zbus::Connection,
    path: &OwnedObjectPath,
) {
    let Some(session) = sessions.lock().ok().and_then(|mut s| s.remove(path)) else {
        return;
    };
    if let Ok(mut l) = labels.lock() {
        l.remove(path);
    }
    stop(&session.nodes).await;
    if let Some(what) = &session.what {
        record(&session.app_id, what, false);
    }
    tracing::info!("sharing session closed");
    if let Ok(emitter) = SignalEmitter::new(connection, path.clone()) {
        let _ = SessionObject::closed(&emitter).await;
    }
    // Removed in its own task: a session can't remove itself while it is
    // still answering the app's Close.
    let connection = connection.clone();
    let path = path.clone();
    tokio::spawn(async move {
        let _ = connection
            .object_server()
            .remove::<SessionObject, _>(path.as_ref())
            .await;
    });
}

/// Shows the label while sharing goes on. **Stop** on it ends the sharing.
fn show_label(
    sessions: &Sessions,
    labels: &Labels,
    connection: &zbus::Connection,
    path: &OwnedObjectPath,
    app_id: &str,
    what: &str,
) {
    let mut command = tokio::process::Command::new("meridian-shell");
    command.args(["sharing", "--what", what]);
    if !app_id.is_empty() {
        command.args(["--app", app_id]);
    }
    let mut child = match command.kill_on_drop(true).spawn() {
        Ok(child) => child,
        Err(err) => {
            tracing::warn!("the sharing label did not start: {err}");
            return;
        }
    };
    let (closed, closing) = oneshot::channel();
    if let Ok(mut l) = labels.lock() {
        l.insert(path.clone(), closed);
    }
    let (sessions, labels) = (Arc::clone(sessions), Arc::clone(labels));
    let connection = connection.clone();
    let path = path.clone();
    tokio::spawn(async move {
        tokio::select! {
            status = child.wait() => match status {
                Ok(s) if s.success() => {
                    tracing::info!("Stop pressed on the sharing label");
                    end(&sessions, &labels, &connection, &path).await;
                }
                other => tracing::warn!("the sharing label closed by itself: {other:?}"),
            },
            // The sharing ended another way: the label goes.
            _ = closing => {
                let _ = child.kill().await;
            }
        }
    });
}

impl ScreenCast {
    /// Asks the compositor to share `kind target` and makes the answer
    /// for the app.
    async fn begin(
        &self,
        connection: &zbus::Connection,
        path: &OwnedObjectPath,
        session: &Session,
        kind: &str,
        target: &str,
    ) -> zbus::Result<HashMap<String, OwnedValue>> {
        let conn = compositor().await?;
        let reply = conn
            .call_method(
                Some(COMPOSITOR),
                COMPOSITOR_PATH,
                Some(COMPOSITOR_IFACE),
                "StartCast",
                &(kind, target, session.pointer),
            )
            .await?;
        let (node, width, height): (u32, u32, u32) = reply.body().deserialize()?;
        tracing::info!(app = %session.app_id, %kind, node, "sharing started");
        if let Ok(mut s) = self.sessions.lock() {
            if let Some(session) = s.get_mut(path) {
                session.nodes.push(node);
                session.what = Some(kind.to_string());
            }
        }
        record(&session.app_id, kind, true);
        show_label(
            &self.sessions,
            &self.labels,
            connection,
            path,
            &session.app_id,
            kind,
        );
        let source_type = if kind == "window" {
            SOURCE_WINDOW
        } else {
            SOURCE_SCREEN
        };
        let mut props: HashMap<String, OwnedValue> = HashMap::new();
        let mut put = |k: &str, v: Value<'_>| {
            if let Ok(v) = OwnedValue::try_from(v) {
                props.insert(k.to_string(), v);
            }
        };
        put("size", Value::from((width as i32, height as i32)));
        put("position", Value::from((0_i32, 0_i32)));
        put("source_type", Value::from(source_type));
        let streams = vec![(node, props)];
        let mut results = HashMap::new();
        if let Ok(v) = OwnedValue::try_from(Value::from(streams)) {
            results.insert("streams".to_string(), v);
        }
        // Kept only while the app is open, and only when it asked.
        let persist = if session.remember {
            PERSIST_WHILE_OPEN
        } else {
            0
        };
        if let Ok(v) = OwnedValue::try_from(Value::from(persist)) {
            results.insert("persist_mode".to_string(), v);
        }
        if session.remember {
            if let Some(data) = restore_data(kind, target) {
                results.insert("restore_data".to_string(), data);
            }
        }
        Ok(results)
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.ScreenCast")]
impl ScreenCast {
    async fn create_session(
        &self,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        _handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        app_id: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let path = OwnedObjectPath::from(session_handle.clone());
        let object = SessionObject {
            sessions: Arc::clone(&self.sessions),
            labels: Arc::clone(&self.labels),
            path: path.clone(),
        };
        if server.at(&session_handle, object).await.is_err() {
            return (OTHER, HashMap::new());
        }
        if let Ok(mut s) = self.sessions.lock() {
            s.insert(
                path,
                Session {
                    app_id: app_id.clone(),
                    ..Session::default()
                },
            );
        }
        tracing::info!(app = %app_id, "an app wants to share the screen");
        (SUCCESS, HashMap::new())
    }

    async fn select_sources(
        &self,
        _handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        _app_id: String,
        options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let path = OwnedObjectPath::from(session_handle);
        let Ok(mut sessions) = self.sessions.lock() else {
            return (OTHER, HashMap::new());
        };
        let Some(session) = sessions.get_mut(&path) else {
            return (OTHER, HashMap::new());
        };
        session.types =
            number(&options, "types").unwrap_or(SOURCE_SCREEN) & (SOURCE_SCREEN | SOURCE_WINDOW);
        session.pointer = number(&options, "cursor_mode") == Some(CURSOR_EMBEDDED);
        session.remember = number(&options, "persist_mode").is_some_and(|m| m > 0);
        session.restored = options.get("restore_data").and_then(|v| restored_choice(v));
        tracing::info!(
            types = session.types,
            remember = session.remember,
            restored = session.restored.is_some(),
            "what the app can share"
        );
        (SUCCESS, HashMap::new())
    }

    async fn start(
        &self,
        #[zbus(connection)] connection: &zbus::Connection,
        _handle: ObjectPath<'_>,
        session_handle: ObjectPath<'_>,
        _app_id: String,
        _parent_window: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        let path = OwnedObjectPath::from(session_handle);
        let Some(session) = self
            .sessions
            .lock()
            .ok()
            .and_then(|s| s.get(&path).cloned())
        else {
            return (OTHER, HashMap::new());
        };
        // Chosen earlier while this app was open: share that again, if
        // it is still there.
        if let Some((kind, target)) = session.restored.as_deref().and_then(parse_choice) {
            match self
                .begin(connection, &path, &session, &kind, &target)
                .await
            {
                Ok(results) => return (SUCCESS, results),
                Err(err) => tracing::info!("the earlier choice is gone ({err}); asking again"),
            }
        }
        // The person chooses; Escape or Cancel shares nothing.
        let picked = tokio::process::Command::new("meridian-shell")
            .args(picker_args(session.types, &session.app_id))
            .output()
            .await;
        let choice = match picked {
            Ok(out) if out.status.success() => parse_choice(&String::from_utf8_lossy(&out.stdout)),
            Ok(_) => None,
            Err(err) => {
                tracing::warn!("the share window did not start: {err}");
                return (OTHER, HashMap::new());
            }
        };
        let Some((kind, target)) = choice else {
            return (CANCELLED, HashMap::new());
        };
        match self
            .begin(connection, &path, &session, &kind, &target)
            .await
        {
            Ok(results) => (SUCCESS, results),
            Err(err) => {
                tracing::warn!("sharing could not start: {err}");
                (OTHER, HashMap::new())
            }
        }
    }

    #[zbus(property)]
    fn available_source_types(&self) -> u32 {
        SOURCE_SCREEN | SOURCE_WINDOW
    }

    #[zbus(property)]
    fn available_cursor_modes(&self) -> u32 {
        CURSOR_HIDDEN | CURSOR_EMBEDDED
    }

    #[zbus(property)]
    fn version(&self) -> u32 {
        4
    }
}

/// The app's sharing session; closing it stops the sharing.
struct SessionObject {
    sessions: Sessions,
    labels: Labels,
    path: OwnedObjectPath,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Session")]
impl SessionObject {
    async fn close(&self, #[zbus(connection)] connection: &zbus::Connection) {
        end(&self.sessions, &self.labels, connection, &self.path).await;
    }

    #[zbus(signal)]
    async fn closed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(property)]
    fn version(&self) -> u32 {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_share_window_answer_is_read() {
        assert_eq!(
            parse_choice("screen Virtual-1\n"),
            Some(("screen".into(), "Virtual-1".into()))
        );
        assert_eq!(
            parse_choice("window 42"),
            Some(("window".into(), "42".into()))
        );
        assert_eq!(parse_choice(""), None);
        assert_eq!(parse_choice("camera 1"), None);
        assert_eq!(parse_choice("screen "), None);
    }

    #[test]
    fn remembered_choices_are_read_back() {
        let kept = restore_data("screen", "Virtual-1").map(Value::from);
        assert_eq!(
            kept.as_ref().and_then(restored_choice).as_deref(),
            Some("screen Virtual-1")
        );
        // Another portal's data, or nonsense, is ignored.
        let other = zbus::zvariant::StructureBuilder::new()
            .add_field("gnome")
            .add_field(1_u32)
            .append_field(Value::Value(Box::new(Value::from("screen X"))))
            .build()
            .map(Value::Structure)
            .ok();
        assert_eq!(other.as_ref().and_then(restored_choice), None);
        assert_eq!(restored_choice(&Value::from("screen X")), None);
    }

    #[test]
    fn the_share_window_offers_what_the_app_can_take() {
        assert_eq!(picker_args(0, ""), ["share", "--screens"]);
        assert_eq!(
            picker_args(3, "com.discordapp.Discord"),
            [
                "share",
                "--screens",
                "--windows",
                "--app",
                "com.discordapp.Discord"
            ]
        );
        assert_eq!(picker_args(2, ""), ["share", "--windows"]);
    }
}
