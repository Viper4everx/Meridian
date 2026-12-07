//! When Messages plays its sound (your request, D77):
//!
//! - **Direct messages:** always, even while Messages is closed (the top bar
//!   plays it when its unread count goes up).
//! - **Channels:** only while the expanded Messages window is open (D40).
//! - **Never** while the small speaker button has muted Messages, or while
//!   your status is Do not disturb.
//!
//! The sound itself is chosen in Settings → Sound (`messages.sound`); the
//! speaker button is `messages.muted`. Both are kept by the settings
//! service, so every Meridian program sees the same.

use meridian_config::settings::{Layers, SettingsDirs};
use meridian_messages::Presence;

fn layers() -> Layers {
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    Layers::load(&SettingsDirs::installed(true), purpose)
}

/// The chosen sound: chime, bell, pop, rising or off.
pub fn sound() -> String {
    layers()
        .get("messages", "sound")
        .and_then(|e| e.value.as_str().map(str::to_string))
        .unwrap_or_else(|| "chime".into())
}

/// Whether the speaker button has muted Messages.
pub fn muted() -> bool {
    layers()
        .get("messages", "muted")
        .and_then(|e| e.value.as_bool())
        .unwrap_or(false)
}

/// Whether a sound may play now.
pub fn may_play(muted: bool, mine: Presence) -> bool {
    !muted && mine != Presence::DoNotDisturb
}

/// Plays the Messages sound, unless muted or Do not disturb.
pub fn play(mine: Presence) {
    if may_play(muted(), mine) {
        crate::sounds::play(&sound());
    }
}

/// The speaker button: keeps the choice (through the settings service, on
/// its own thread: it waits for the service).
pub fn set_muted(on: bool) {
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        let result: zbus::Result<()> = rt.block_on(async move {
            let conn = zbus::Connection::session().await?;
            conn.call_method(
                Some("org.meridian.Settings"),
                "/org/meridian/Settings",
                Some("org.meridian.Settings1"),
                "Set",
                &("messages", "muted", if on { "true" } else { "false" }),
            )
            .await?;
            Ok(())
        });
        if let Err(e) = result {
            tracing::warn!("messages mute: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_when_muted_or_do_not_disturb() {
        assert!(may_play(false, Presence::Active));
        assert!(may_play(false, Presence::Away));
        assert!(!may_play(true, Presence::Active));
        assert!(!may_play(false, Presence::DoNotDisturb));
    }
}
