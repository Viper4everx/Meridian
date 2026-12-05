//! Notifications for apps in a sandbox (your answer after the third-party
//! app tests). Flatpak apps can't reach Meridian's notification service
//! directly, so they ask through the portal; this passes each one on to
//! the same service regular apps use (cards, Do not disturb, the list).
//! A click on the card or on one of its buttons goes back to the app.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};

const DEST: &str = "org.freedesktop.Notifications";
const NOTIFY_PATH: &str = "/org/freedesktop/Notifications";

/// One app's notification as Meridian's service takes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Outgoing {
    pub summary: String,
    pub body: String,
    /// Key, label pairs: "default" for a click on the card, "b0", "b1"…
    /// for the buttons.
    pub actions: Vec<String>,
    /// 0 low, 1 normal, 2 urgent.
    pub urgency: u8,
    /// What each key means to the app: its action name and value.
    pub targets: Vec<(String, String, Option<OwnedValue>)>,
}

fn text(v: Option<&OwnedValue>) -> Option<String> {
    match v.map(|v| &**v) {
        Some(Value::Str(s)) => Some(s.to_string()),
        _ => None,
    }
}

fn clone(v: Option<&OwnedValue>) -> Option<OwnedValue> {
    v.and_then(|v| v.try_clone().ok())
}

/// Reads the app's request.
pub fn outgoing(notification: &HashMap<String, OwnedValue>) -> Outgoing {
    let summary = text(notification.get("title")).unwrap_or_default();
    let body = text(notification.get("body")).unwrap_or_default();
    let urgency = match text(notification.get("priority")).as_deref() {
        Some("low") => 0,
        Some("high" | "urgent") => 2,
        _ => 1,
    };
    let mut actions = Vec::new();
    let mut targets = Vec::new();
    if let Some(action) = text(notification.get("default-action")) {
        actions.extend(["default".to_string(), String::new()]);
        targets.push((
            "default".to_string(),
            action,
            clone(notification.get("default-action-target")),
        ));
    }
    if let Some(Value::Array(buttons)) = notification.get("buttons").map(|v| &**v) {
        for (i, button) in buttons.iter().enumerate() {
            let Value::Dict(dict) = button else { continue };
            let field = |name: &str| {
                dict.iter().find_map(|(k, v)| match (k, v) {
                    (Value::Str(k), Value::Value(v)) if k.as_str() == name => Some(&**v),
                    (Value::Str(k), v) if k.as_str() == name => Some(v),
                    _ => None,
                })
            };
            let word = |name: &str| match field(name) {
                Some(Value::Str(s)) => Some(s.to_string()),
                _ => None,
            };
            let (Some(label), Some(action)) = (word("label"), word("action")) else {
                continue;
            };
            let target = field("target")
                .and_then(|v| v.try_clone().ok())
                .and_then(|v| OwnedValue::try_from(v).ok());
            let key = format!("b{i}");
            actions.extend([key.clone(), label]);
            targets.push((key, action, target));
        }
    }
    Outgoing {
        summary,
        body,
        actions,
        urgency,
        targets,
    }
}

/// The app's name as people know it, from its launcher entry.
pub fn app_name(app_id: &str) -> String {
    if app_id.is_empty() {
        return "App".into();
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let dirs = [
        format!("{home}/.local/share/flatpak/exports/share/applications"),
        "/var/lib/flatpak/exports/share/applications".to_string(),
        "/usr/share/applications".to_string(),
    ];
    dirs.iter()
        .filter_map(|d| std::fs::read_to_string(format!("{d}/{app_id}.desktop")).ok())
        .find_map(|text| name_in(&text))
        .unwrap_or_else(|| app_id.to_string())
}

/// `Name=` in the main section of a launcher entry.
pub fn name_in(desktop: &str) -> Option<String> {
    let mut main = false;
    for line in desktop.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            main = line == "[Desktop Entry]";
        } else if main {
            if let Some(name) = line.strip_prefix("Name=") {
                return Some(name.trim().to_string());
            }
        }
    }
    None
}

/// A notification shown for an app: its number in Meridian's service and
/// what its keys mean.
struct Shown {
    app_id: String,
    id: String,
    targets: Vec<(String, String, Option<OwnedValue>)>,
}

#[derive(Default, Clone)]
pub struct Notes {
    shown: Arc<Mutex<HashMap<u32, Shown>>>,
}

impl Notes {
    fn number_of(&self, app_id: &str, id: &str) -> Option<u32> {
        self.shown.lock().ok().and_then(|s| {
            s.iter()
                .find(|(_, n)| n.app_id == app_id && n.id == id)
                .map(|(k, _)| *k)
        })
    }
}

pub struct Notification {
    pub notes: Notes,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Notification")]
impl Notification {
    async fn add_notification(
        &self,
        #[zbus(connection)] connection: &zbus::Connection,
        app_id: String,
        id: String,
        notification: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<()> {
        let out = outgoing(&notification);
        // The same id from the same app replaces the earlier one.
        let replaces = self.notes.number_of(&app_id, &id).unwrap_or(0);
        let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
        hints.insert("urgency", Value::from(out.urgency));
        hints.insert("desktop-entry", Value::from(app_id.as_str()));
        let reply = connection
            .call_method(
                Some(DEST),
                NOTIFY_PATH,
                Some(DEST),
                "Notify",
                &(
                    app_name(&app_id),
                    replaces,
                    "",
                    out.summary.as_str(),
                    out.body.as_str(),
                    &out.actions,
                    hints,
                    -1i32,
                ),
            )
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        let number: u32 = reply
            .body()
            .deserialize()
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        tracing::info!(app = %app_id, number, "an app's notification");
        if let Ok(mut shown) = self.notes.shown.lock() {
            shown.remove(&replaces);
            shown.insert(
                number,
                Shown {
                    app_id,
                    id,
                    targets: out.targets,
                },
            );
        }
        Ok(())
    }

    async fn remove_notification(
        &self,
        #[zbus(connection)] connection: &zbus::Connection,
        app_id: String,
        id: String,
    ) {
        let Some(number) = self.notes.number_of(&app_id, &id) else {
            return;
        };
        if let Ok(mut shown) = self.notes.shown.lock() {
            shown.remove(&number);
        }
        let _ = connection
            .call_method(
                Some(DEST),
                NOTIFY_PATH,
                Some(DEST),
                "CloseNotification",
                &(number,),
            )
            .await;
    }

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        app_id: &str,
        id: &str,
        action: &str,
        parameter: Vec<Value<'_>>,
    ) -> zbus::Result<()>;

    #[zbus(property)]
    fn version(&self) -> u32 {
        1
    }
}

/// Passes clicks back to the app, and forgets notifications once closed.
pub async fn watch(connection: zbus::Connection, path: &'static str, notes: Notes) {
    let Ok(proxy) = zbus::Proxy::new(&connection, DEST, NOTIFY_PATH, DEST).await else {
        return;
    };
    let (Ok(mut clicks), Ok(mut closes)) = (
        proxy.receive_signal("ActionInvoked").await,
        proxy.receive_signal("NotificationClosed").await,
    ) else {
        tracing::warn!("cannot follow notification clicks");
        return;
    };
    loop {
        tokio::select! {
            Some(message) = clicks.next() => {
                let Ok((number, key)) = message.body().deserialize::<(u32, String)>() else { continue };
                let found = notes.shown.lock().ok().and_then(|s| {
                    let n = s.get(&number)?;
                    let (_, action, target) = n.targets.iter().find(|(k, _, _)| *k == key)?;
                    Some((n.app_id.clone(), n.id.clone(), action.clone(), target.as_ref().and_then(|t| t.try_clone().ok())))
                });
                let Some((app_id, id, action, target)) = found else { continue };
                let Ok(iface) = connection.object_server().interface::<_, Notification>(path).await else { continue };
                let parameter: Vec<Value<'_>> = target.map(Value::from).into_iter().collect();
                let _ = Notification::action_invoked(iface.signal_emitter(), &app_id, &id, &action, parameter).await;
            }
            Some(message) = closes.next() => {
                if let Ok((number, _)) = message.body().deserialize::<(u32, u32)>() {
                    if let Ok(mut shown) = notes.shown.lock() {
                        shown.remove(&number);
                    }
                }
            }
            else => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(o: &mut HashMap<String, OwnedValue>, k: &str, v: Value<'_>) {
        if let Ok(v) = OwnedValue::try_from(v) {
            o.insert(k.into(), v);
        }
    }

    #[test]
    fn an_apps_notification_becomes_a_card_with_buttons() {
        let mut n = HashMap::new();
        put(&mut n, "title", Value::from("New message"));
        put(&mut n, "body", Value::from("Hello"));
        put(&mut n, "priority", Value::from("high"));
        put(&mut n, "default-action", Value::from("app.open"));
        let mut button: HashMap<&str, Value<'_>> = HashMap::new();
        button.insert("label", Value::from("Reply"));
        button.insert("action", Value::from("app.reply"));
        button.insert("target", Value::from("chat-7"));
        put(&mut n, "buttons", Value::from(vec![button]));
        let out = outgoing(&n);
        assert_eq!(out.summary, "New message");
        assert_eq!(out.body, "Hello");
        assert_eq!(out.urgency, 2);
        assert_eq!(out.actions, ["default", "", "b0", "Reply"]);
        assert_eq!(out.targets[1].0, "b0");
        assert_eq!(out.targets[1].1, "app.reply");
        assert!(matches!(
            out.targets[1].2.as_deref(),
            Some(Value::Str(s)) if s.as_str() == "chat-7"
        ));
    }

    #[test]
    fn a_plain_notification_has_no_buttons() {
        let mut n = HashMap::new();
        put(&mut n, "title", Value::from("Done"));
        let out = outgoing(&n);
        assert!(out.actions.is_empty());
        assert_eq!(out.urgency, 1);
    }

    #[test]
    fn the_apps_name_comes_from_its_launcher_entry() {
        let entry = "[Desktop Entry]\nType=Application\nName=Text Editor\nName[fr]=Éditeur\n[Desktop Action new]\nName=New Window\n";
        assert_eq!(name_in(entry).as_deref(), Some("Text Editor"));
        assert_eq!(name_in("[Other]\nName=x\n"), None);
    }
}
