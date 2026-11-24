//! Locking after inactivity, and keeping a lock safe if the lock program
//! fails.

use std::time::Duration;

#[cfg(test)]
use meridian_config::settings::Layers;
use tracing::{info, warn};

use crate::state::{LockState, Meridian, SessionMode};

/// The inactivity limit from merged settings (the compositor reads it with
/// the other live settings, live_settings.rs); kept for its tests of IT's
/// maximum. 0 or missing means never.
#[cfg(test)]
fn limit_from(layers: &Layers) -> Option<Duration> {
    layers
        .get("security", "lock_screen_timeout_minutes")
        .and_then(|e| e.value.as_integer())
        .and_then(|m| u64::try_from(m).ok())
        .filter(|m| *m > 0)
        .map(|m| Duration::from_secs(m * 60))
}

/// Called every few seconds.
pub fn check_idle(state: &mut Meridian) {
    if state.mode != SessionMode::Desktop || state.live_session {
        return;
    }
    let idle = state.last_activity.elapsed();
    // Settings → Display: the screen goes dark; any input wakes it.
    if let Some(after) = state.screen_off_after {
        if idle >= after && !state.screen_dark {
            info!("screen off after inactivity");
            state.screen_dark = true;
            state.queue_redraw();
        }
    }
    // Settings → Power: sleep (once, until the computer is used again).
    if let Some(after) = state.sleep_after {
        if idle >= after && !state.slept {
            info!("sleeping after inactivity");
            state.slept = true;
            let _ = std::process::Command::new("systemctl")
                .arg("suspend")
                .spawn();
        }
    }
    match &state.lock {
        LockState::Unlocked => {
            if let Some(limit) = state.idle_lock_after {
                if state.last_activity.elapsed() >= limit {
                    info!("locking after inactivity");
                    state.start_lock();
                }
            }
        }
        // Locked but nothing to type the password into: the lock program
        // ended without unlocking (it crashed). Start it again; the screen
        // stays covered meanwhile.
        LockState::Locked { surfaces, since } => {
            if surfaces.is_empty() && since.elapsed() > Duration::from_secs(3) {
                let recently = state
                    .lock_program_started
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(5));
                if !recently {
                    warn!("lock screen missing; starting it again");
                    state.lock_program_started = Some(std::time::Instant::now());
                    let _ = crate::spawn::spawn(state, "meridian-greeter", &["lock", "--relock"]);
                }
            }
        }
        LockState::Locking(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> toml::Table {
        text.parse().unwrap_or_default()
    }

    fn limit(policy: Option<&str>, user: &str) -> Option<Duration> {
        let defaults = table("lock_screen_timeout_minutes = 5\n");
        let policy = policy.map(table);
        let layers = Layers::from_tables(
            &[("security", defaults)],
            policy.as_ref(),
            &[("security", table(user))],
        );
        limit_from(&layers)
    }

    #[test]
    fn default_then_personal_choice() {
        assert_eq!(limit(None, ""), Some(Duration::from_secs(300)));
        assert_eq!(
            limit(None, "lock_screen_timeout_minutes = 2\n"),
            Some(Duration::from_secs(120))
        );
        assert_eq!(limit(None, "lock_screen_timeout_minutes = 0\n"), None);
    }

    #[test]
    fn it_policy_is_a_maximum() {
        let policy = Some("[security]\nlock_screen_timeout_minutes = 3\n");
        // The default 5 is above IT's 3: 3 applies.
        assert_eq!(limit(policy, ""), Some(Duration::from_secs(180)));
        // A shorter personal choice still counts.
        assert_eq!(
            limit(policy, "lock_screen_timeout_minutes = 1\n"),
            Some(Duration::from_secs(60))
        );
        // "Never" is not allowed under a maximum.
        assert_eq!(
            limit(policy, "lock_screen_timeout_minutes = 0\n"),
            Some(Duration::from_secs(180))
        );
    }
}
