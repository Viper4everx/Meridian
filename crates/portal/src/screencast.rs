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

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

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

/// One app's sharing request.
#[derive(Debug, Clone, Default)]
struct Session {
    app_id: String,
    /// What the app can take (SOURCE_*), 0 = not said yet.
    types: u32,
    pointer: bool,
    /// The PipeWire streams the compositor made for it.
    nodes: Vec<u32>,
}

type Sessions = Arc<Mutex<HashMap<OwnedObjectPath, Session>>>;

#[derive(Default)]
pub struct ScreenCast {
    sessions: Sessions,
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
        (SUCCESS, HashMap::new())
    }

    async fn start(
        &self,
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
        let started: zbus::Result<(u32, u32, u32)> = async {
            let conn = compositor().await?;
            let reply = conn
                .call_method(
                    Some(COMPOSITOR),
                    COMPOSITOR_PATH,
                    Some(COMPOSITOR_IFACE),
                    "StartCast",
                    &(kind.as_str(), target.as_str(), session.pointer),
                )
                .await?;
            reply.body().deserialize()
        }
        .await;
        let (node, width, height) = match started {
            Ok(v) => v,
            Err(err) => {
                tracing::warn!("sharing could not start: {err}");
                return (OTHER, HashMap::new());
            }
        };
        tracing::info!(app = %session.app_id, %kind, node, "sharing started");
        if let Ok(mut s) = self.sessions.lock() {
            if let Some(session) = s.get_mut(&path) {
                session.nodes.push(node);
            }
        }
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
        // Not remembered: the app asks again next time (and the person
        // chooses again).
        if let Ok(v) = OwnedValue::try_from(Value::from(0_u32)) {
            results.insert("persist_mode".to_string(), v);
        }
        (SUCCESS, results)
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
    path: OwnedObjectPath,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Session")]
impl SessionObject {
    async fn close(
        &self,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let nodes = self
            .sessions
            .lock()
            .ok()
            .and_then(|mut s| s.remove(&self.path))
            .map(|s| s.nodes)
            .unwrap_or_default();
        stop(&nodes).await;
        tracing::info!("sharing session closed");
        let _ = Self::closed(&emitter).await;
        // Removed after this answer is sent (it can't remove itself while
        // answering).
        let connection = connection.clone();
        let path = self.path.clone();
        tokio::spawn(async move {
            let _ = connection
                .object_server()
                .remove::<Self, _>(path.as_ref())
                .await;
        });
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
