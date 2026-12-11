//! A one-time reminder to set up the start-up PIN (Milestone 16, D51).
//!
//! When the disk is encrypted and unlocks with its passphrase, and the
//! computer has a security chip, a card a minute after sign-in says so;
//! clicking it opens Settings → Security, where the PIN is set up. Shown
//! once per sign-in, and not at all once the PIN is set up.
//!
//! The same card, worded for the moment, comes after NVIDIA's driver added
//! a key (D90): the disk asked for its passphrase this time, which is
//! expected, and the PIN is turned back on in a minute.
//!
//! First of all, though (D93): while the recovery key made by the installer
//! hasn't been written down, the card asks for that instead (people who
//! may set up the computer only, since it needs the administrator
//! password).

use std::time::Duration;

use tracing::warn;

const AFTER: Duration = Duration::from_secs(60);

pub const TITLE: &str = "Set up a start-up PIN";
pub const BODY: &str =
    "Unlock the disk with the security chip and a short PIN instead of the long passphrase.";

/// After NVIDIA's driver added a key (D90).
pub const AGAIN_TITLE: &str = "Turn your start-up PIN back on";
pub const AGAIN_BODY: &str = "Your computer asked for the disk password this time because \
    NVIDIA's driver added a new security key. That's normal, and your files are safe. Click \
    here to use your short PIN again; it takes a minute.";

/// The recovery key made by the installer is waiting to be written down
/// (D93).
pub const RECOVERY_TITLE: &str = "Write down your recovery key";
pub const RECOVERY_BODY: &str = "If you ever forget your disk password, this key opens your \
    disk. Click here to see it and write it down. It takes a minute.";

/// Whether this person is an administrator (the sudo group).
fn is_admin() -> bool {
    std::process::Command::new("id")
        .arg("-Gn")
        .output()
        .is_ok_and(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split_whitespace()
                .any(|g| g == "sudo")
        })
}

/// Whether to remind: encrypted with the passphrase only, and a chip.
pub fn should_remind(unlocking: &str, chip: bool) -> bool {
    unlocking == "passphrase" && chip
}

async fn disk_state(conn: &zbus::Connection) -> Option<(String, bool, bool, String)> {
    let proxy = zbus::Proxy::new(
        conn,
        meridian_audit::client::BUS_NAME,
        crate::disk::PATH,
        "org.meridian.Disk1",
    )
    .await
    .ok()?;
    Some((
        proxy.get_property::<String>("Unlocking").await.ok()?,
        proxy.get_property::<bool>("Chip").await.ok()?,
        proxy.get_property::<bool>("PinAgain").await.unwrap_or(false),
        proxy
            .get_property::<String>("RecoveryKey")
            .await
            .unwrap_or_default(),
    ))
}

/// Runs once per sign-in.
pub async fn watch(session: zbus::Connection) {
    tokio::time::sleep(AFTER).await;
    let Ok(system) = zbus::Connection::system().await else {
        return;
    };
    let Some((unlocking, chip, again, recovery)) = disk_state(&system).await else {
        return;
    };
    let (title, body) = if recovery == "waiting" && is_admin() {
        (RECOVERY_TITLE, RECOVERY_BODY)
    } else if again {
        (AGAIN_TITLE, AGAIN_BODY)
    } else if should_remind(&unlocking, chip) {
        (TITLE, BODY)
    } else {
        return;
    };
    let hints: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> =
        std::collections::HashMap::new();
    let id: u32 = match session
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                "Settings",
                0u32,
                "meridian-settings",
                title,
                body,
                vec!["default", "Open Settings"],
                hints,
                0i32,
            ),
        )
        .await
        .and_then(|r| r.body().deserialize())
    {
        Ok(id) => id,
        Err(e) => {
            warn!("PIN reminder: {e}");
            return;
        }
    };
    // A click opens Settings → Security.
    use futures_util::StreamExt;
    let Ok(rule) = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.Notifications")
        .and_then(|b| b.member("ActionInvoked"))
        .map(|b| b.build())
    else {
        return;
    };
    let Ok(mut signals) = zbus::MessageStream::for_match_rule(rule, &session, Some(8)).await else {
        return;
    };
    while let Some(Ok(m)) = signals.next().await {
        if let Ok((got, action)) = m.body().deserialize::<(u32, String)>() {
            if got == id && action == "default" {
                if let Err(e) = std::process::Command::new("meridian-settings")
                    .args(["--page", "security"])
                    .spawn()
                {
                    warn!("Settings: {e}");
                }
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reminds_only_when_useful() {
        assert!(super::should_remind("passphrase", true));
        assert!(!super::should_remind("passphrase", false));
        assert!(!super::should_remind("chip", true));
        assert!(!super::should_remind("none", true));
    }
}
