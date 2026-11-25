//! App Center's update notice (Milestone 15, D46): three minutes after
//! sign-in and then every 6 hours, asks Flathub whether installed apps have
//! updates. If some do, one quiet notification card, "Updates are available
//! for N apps"; clicking it opens App Center on Updates. Nothing is updated
//! without the person pressing Update.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tracing::{info, warn};

const FIRST_CHECK: Duration = Duration::from_secs(180);
const EVERY: Duration = Duration::from_secs(6 * 3600);

/// The card's title.
pub fn title(count: usize) -> String {
    if count == 1 {
        "An update is available for 1 app".into()
    } else {
        format!("Updates are available for {count} apps")
    }
}

/// Runs for the whole session.
pub async fn watch(connection: zbus::Connection) {
    // The cards this posted: only a click on one of them opens App Center.
    let ours: Arc<Mutex<Vec<u32>>> = Arc::default();
    tokio::spawn(open_on_click(connection.clone(), ours.clone()));
    tokio::time::sleep(FIRST_CHECK).await;
    let mut told: Option<usize> = None;
    loop {
        let updates = tokio::task::spawn_blocking(meridian_appcenter::flatpak::updates)
            .await
            .unwrap_or_default();
        let n = updates.len();
        if n > 0 && told != Some(n) {
            told = Some(n);
            match notify(&connection, n).await {
                Ok(id) => {
                    if let Ok(mut v) = ours.lock() {
                        v.push(id);
                    }
                    info!(n, "app updates available");
                }
                Err(e) => warn!("update notice: {e}"),
            }
        } else if n == 0 {
            told = None;
        }
        tokio::time::sleep(EVERY).await;
    }
}

async fn notify(connection: &zbus::Connection, count: usize) -> zbus::Result<u32> {
    let hints: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> =
        std::collections::HashMap::new();
    connection
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                "App Center",
                0u32,
                "meridian-app-center",
                title(count),
                "Open App Center to update them.",
                vec!["default", "Open App Center"],
                hints,
                -1i32,
            ),
        )
        .await?
        .body()
        .deserialize()
}

/// A click on the card ("default" action from App Center's card) opens
/// App Center on Updates.
async fn open_on_click(connection: zbus::Connection, ours: Arc<Mutex<Vec<u32>>>) {
    use futures_util::StreamExt;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.Notifications")
        .and_then(|b| b.member("ActionInvoked"))
        .map(|b| b.build());
    let Ok(rule) = rule else { return };
    let Ok(mut signals) = zbus::MessageStream::for_match_rule(rule, &connection, Some(8)).await
    else {
        return;
    };
    while let Some(Ok(m)) = signals.next().await {
        let Ok((id, action)) = m.body().deserialize::<(u32, String)>() else {
            continue;
        };
        let mine = ours.lock().is_ok_and(|v| v.contains(&id));
        if mine && action == "default" {
            if let Err(e) = std::process::Command::new("meridian-app-center")
                .arg("--updates")
                .spawn()
            {
                warn!("App Center: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn titles() {
        assert_eq!(super::title(1), "An update is available for 1 app");
        assert_eq!(super::title(3), "Updates are available for 3 apps");
    }
}
