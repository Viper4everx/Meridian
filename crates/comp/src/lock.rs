//! Locking after inactivity, and keeping a lock safe if the lock program
//! fails.

use std::path::Path;
use std::time::Duration;

use tracing::{info, warn};

use crate::state::{LockState, Meridian, SessionMode};

/// Reads the inactivity limit from the settings files: the default in
/// /etc/meridian/defaults/security.toml, lowered (never raised) by IT policy
/// in /etc/meridian/policy/. In Milestone 3 `meridian-daemon` takes over
/// reading settings; this keeps the lock working until then.
pub fn idle_limit() -> Option<Duration> {
    let read = |path: &Path| -> Option<u64> {
        let text = std::fs::read_to_string(path).ok()?;
        let value: toml::Value = text.parse().ok()?;
        let table = value.get("security").unwrap_or(&value);
        table
            .get("lock_screen_timeout_minutes")?
            .as_integer()
            .and_then(|m| u64::try_from(m).ok())
    };
    let mut minutes = read(Path::new("/etc/meridian/defaults/security.toml"));
    if let Ok(entries) = std::fs::read_dir("/etc/meridian/policy") {
        let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        {
            if let Some(policy) = read(path) {
                minutes = Some(minutes.map_or(policy, |m| m.min(policy)));
            }
        }
    }
    minutes
        .filter(|m| *m > 0)
        .map(|m| Duration::from_secs(m * 60))
}

/// Called every few seconds.
pub fn check_idle(state: &mut Meridian) {
    if state.mode != SessionMode::Desktop || state.live_session {
        return;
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
                    crate::spawn::spawn(state, "meridian-greeter", &["lock", "--relock"]);
                }
            }
        }
        LockState::Locking(_) => {}
    }
}
