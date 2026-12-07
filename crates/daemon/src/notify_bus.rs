//! The notifications service on the session bus (Milestone 9, part 1).
//!
//! * `org.freedesktop.Notifications` at `/org/freedesktop/Notifications`:
//!   the standard interface every app uses to send notifications.
//! * `org.meridian.Notifications1` at `/org/meridian/Notifications`: what
//!   the Clock panel and the cards read.
//!
//! The rules live in notifications.rs. (Do not disturb for notifications
//! is gone: it is now a Messages status, your request, D77.)

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tracing::{info, warn};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedValue;

use crate::notifications::{Incoming, Store, Urgency};

pub const STANDARD_NAME: &str = "org.freedesktop.Notifications";
pub const STANDARD_PATH: &str = "/org/freedesktop/Notifications";
pub const MERIDIAN_PATH: &str = "/org/meridian/Notifications";

/// (id, app, summary, body, time, kind, has default action)
pub type NoteRow = (u32, String, String, String, u64, String, bool);

#[derive(Clone)]
pub struct Shared {
    store: Arc<Mutex<Store>>,
    started: Instant,
}

impl Shared {
    pub fn new() -> Self {
        Self {
            store: Arc::new(Mutex::new(Store::default())),
            started: Instant::now(),
        }
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// The app's actions other than "default", as (key, label) buttons.
/// Actions come in pairs: key, label.
pub fn buttons_from(actions: &[String]) -> Vec<(String, String)> {
    actions
        .chunks(2)
        .filter(|pair| pair.len() == 2 && pair[0] != "default" && !pair[1].trim().is_empty())
        .map(|pair| (pair[0].clone(), pair[1].trim().to_string()))
        .take(2)
        .collect()
}

#[cfg(test)]
mod button_tests {
    #[test]
    fn actions_become_buttons() {
        let a: Vec<String> = [
            "default",
            "Open",
            "restart",
            "Restart now",
            "later",
            "Later",
            "x",
            "More",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            super::buttons_from(&a),
            vec![
                ("restart".to_string(), "Restart now".to_string()),
                ("later".to_string(), "Later".to_string())
            ]
        );
        assert!(super::buttons_from(&["default".into(), "Open".into()]).is_empty());
    }
}

fn row(n: &crate::notifications::Note) -> NoteRow {
    (
        n.id,
        n.app.clone(),
        n.summary.clone(),
        n.body.clone(),
        n.time,
        n.kind.as_str().to_string(),
        n.has_default_action,
    )
}

/// The cards program runs only while there are cards (systemd starts it
/// once; starting it again while it runs does nothing).
fn show_cards() {
    std::thread::spawn(|| {
        let _ = std::process::Command::new("systemctl")
            .args(["--user", "--no-block", "start", "meridian-cards.service"])
            .status();
    });
}

pub struct Standard {
    shared: Shared,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Standard {
    fn get_capabilities(&self) -> Vec<String> {
        vec!["body".into(), "actions".into()]
    }

    #[allow(clippy::too_many_arguments)]
    async fn notify(
        &self,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        app_name: String,
        replaces_id: u32,
        _app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let urgency = hints
            .get("urgency")
            .and_then(|v| u8::try_from(v).ok())
            .map_or(Urgency::Normal, Urgency::from_byte);
        let category = hints
            .get("category")
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok());
        // Actions come in pairs: key, label. "default" is a click on the card.
        let has_default_action = actions.chunks(2).any(|pair| pair[0] == "default");
        // The other actions become buttons on the card.
        let buttons = buttons_from(&actions);
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let now = self.shared.now_ms();
        let (id, card) = {
            let Ok(mut store) = self.shared.store.lock() else {
                return 0;
            };
            let id = store.add(
                Incoming {
                    replaces: replaces_id,
                    app: app_name.clone(),
                    summary,
                    body,
                    category,
                    urgency,
                    expire_timeout,
                    has_default_action,
                    buttons,
                },
                now,
                time,
            );
            let card = store.get(id).is_some_and(|n| n.card_until.is_some());
            (id, card)
        };
        info!(id, app = %app_name, "notification");
        if card {
            show_cards();
        }
        changed(server).await;
        id
    }

    async fn close_notification(
        &self,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        id: u32,
    ) {
        let existed = self
            .shared
            .store
            .lock()
            .map(|mut s| s.dismiss(id))
            .unwrap_or(false);
        if existed {
            closed(server, id, 3).await;
            changed(server).await;
        }
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        (
            "Meridian".into(),
            "Meridian".into(),
            env!("CARGO_PKG_VERSION").into(),
            "1.2".into(),
        )
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;
}

async fn changed(server: &zbus::ObjectServer) {
    if let Ok(iface) = server.interface::<_, Meridian>(MERIDIAN_PATH).await {
        let _ = Meridian::changed(iface.signal_emitter()).await;
    }
}

/// Reasons: 1 expired, 2 dismissed by the person, 3 closed by the app.
async fn closed(server: &zbus::ObjectServer, id: u32, reason: u32) {
    if let Ok(iface) = server.interface::<_, Standard>(STANDARD_PATH).await {
        let _ = Standard::notification_closed(iface.signal_emitter(), id, reason).await;
    }
}

pub struct Meridian {
    shared: Shared,
}

#[zbus::interface(name = "org.meridian.Notifications1")]
impl Meridian {
    /// The Clock panel's list, newest first.
    fn kept(&self) -> Vec<NoteRow> {
        self.shared
            .store
            .lock()
            .map(|s| s.panel().into_iter().map(row).collect())
            .unwrap_or_default()
    }

    /// The cards to show now, newest first, with how many milliseconds each
    /// has left.
    fn cards(&self) -> Vec<(NoteRow, u64)> {
        let now = self.shared.now_ms();
        self.shared
            .store
            .lock()
            .map(|mut s| {
                s.cards(now)
                    .into_iter()
                    .map(|n| (row(n), n.card_until.unwrap_or(now).saturating_sub(now)))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The card's ✕, or its time ran out: the card goes, the notification
    /// stays in the panel if it belongs there.
    async fn hide_card(&self, #[zbus(object_server)] server: &zbus::ObjectServer, id: u32) {
        let gone = self
            .shared
            .store
            .lock()
            .map(|mut s| {
                s.hide_card(id);
                s.get(id).is_none()
            })
            .unwrap_or(false);
        if gone {
            closed(server, id, 1).await;
        }
        changed(server).await;
    }

    /// A click on the card or the panel row: the app's default action.
    async fn activate(&self, #[zbus(object_server)] server: &zbus::ObjectServer, id: u32) {
        let had = self
            .shared
            .store
            .lock()
            .map(|mut s| {
                let had = s.get(id).is_some_and(|n| n.has_default_action);
                s.dismiss(id);
                had
            })
            .unwrap_or(false);
        if had {
            if let Ok(iface) = server.interface::<_, Standard>(STANDARD_PATH).await {
                let _ = Standard::action_invoked(iface.signal_emitter(), id, "default").await;
            }
        }
        closed(server, id, 2).await;
        changed(server).await;
    }

    /// The buttons of the cards showing now: (id, [(action key, label)]).
    fn card_buttons(&self) -> Vec<(u32, Vec<(String, String)>)> {
        let now = self.shared.now_ms();
        self.shared
            .store
            .lock()
            .map(|mut s| {
                s.cards(now)
                    .into_iter()
                    .filter(|n| !n.buttons.is_empty())
                    .map(|n| (n.id, n.buttons.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A button on a card was pressed: the app hears which, the card goes.
    async fn press(
        &self,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        id: u32,
        key: String,
    ) {
        let had = self
            .shared
            .store
            .lock()
            .map(|mut s| {
                let had = s
                    .get(id)
                    .is_some_and(|n| n.buttons.iter().any(|(k, _)| *k == key));
                s.dismiss(id);
                had
            })
            .unwrap_or(false);
        if had {
            if let Ok(iface) = server.interface::<_, Standard>(STANDARD_PATH).await {
                let _ = Standard::action_invoked(iface.signal_emitter(), id, &key).await;
            }
        }
        closed(server, id, 2).await;
        changed(server).await;
    }

    async fn dismiss(&self, #[zbus(object_server)] server: &zbus::ObjectServer, id: u32) {
        if self
            .shared
            .store
            .lock()
            .map(|mut s| s.dismiss(id))
            .unwrap_or(false)
        {
            closed(server, id, 2).await;
            changed(server).await;
        }
    }

    async fn clear_all(&self, #[zbus(object_server)] server: &zbus::ObjectServer) {
        let ids = self
            .shared
            .store
            .lock()
            .map(|mut s| s.clear_panel())
            .unwrap_or_default();
        for id in ids {
            closed(server, id, 2).await;
        }
        changed(server).await;
    }

    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Adds both objects to the session connection and claims the standard name.
pub async fn serve(connection: &zbus::Connection) -> anyhow::Result<()> {
    let shared = Shared::new();
    connection
        .object_server()
        .at(
            STANDARD_PATH,
            Standard {
                shared: shared.clone(),
            },
        )
        .await?;
    connection
        .object_server()
        .at(MERIDIAN_PATH, Meridian { shared })
        .await?;
    if let Err(err) = connection.request_name(STANDARD_NAME).await {
        warn!("another notifications service is running: {err}");
    } else {
        info!("notifications service ready");
    }
    Ok(())
}
