//! The restart notice for security updates (Milestone 16, decision D50).
//!
//! Security updates download and install by themselves (the standard
//! `unattended-upgrades`, set up in the image). Some only take effect after
//! a restart, most often a new kernel. The computer **never restarts by
//! itself**: this asks, with a card that has two buttons, "Later" and
//! "Restart now". After "Later" it asks again some hours later.
//!
//! A restart is needed when:
//! - the file `/run/reboot-required` exists (some packages leave it), or
//! - a kernel in `/boot` was installed after the computer started.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tracing::{info, warn};

const FIRST_CHECK: Duration = Duration::from_secs(120);
const EVERY: Duration = Duration::from_secs(3600);
/// After "Later" (or ✕), ask again after this long.
const ASK_AGAIN: Duration = Duration::from_secs(8 * 3600);

pub const TITLE: &str = "Restart to finish security updates";
pub const BODY: &str =
    "Updates are installed. Restart when it suits you; nothing restarts by itself.";

/// Whether a restart is needed, from what was found on disk.
///
/// `boot_time` and each kernel's install time are seconds since 1970.
pub fn needs_restart(flag_file: bool, boot_time: u64, kernel_times: &[u64]) -> bool {
    // A minute's slack: the kernel file can be written while the computer
    // is still starting.
    flag_file || kernel_times.iter().any(|t| *t > boot_time + 60)
}

/// When the computer started (the `btime` line of `/proc/stat`).
fn boot_time() -> Option<u64> {
    std::fs::read_to_string("/proc/stat")
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("btime ")?.trim().parse().ok())
}

/// When each kernel in /boot was last written.
fn kernel_times() -> Vec<u64> {
    let Ok(dir) = std::fs::read_dir("/boot") else {
        return Vec::new();
    };
    dir.flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("vmlinuz-"))
        .filter_map(|e| e.metadata().ok()?.modified().ok())
        .filter_map(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .collect()
}

fn restart_needed_now() -> bool {
    let Some(boot) = boot_time() else {
        return false;
    };
    needs_restart(
        Path::new("/run/reboot-required").exists(),
        boot,
        &kernel_times(),
    )
}

/// The live system (Try without installing) gets no updates.
fn is_live() -> bool {
    std::fs::read_to_string("/proc/cmdline")
        .is_ok_and(|c| c.split_whitespace().any(|w| w == "boot=live"))
}

/// Runs for the whole session.
pub async fn watch(connection: zbus::Connection) {
    if is_live() {
        return;
    }
    let ours: Arc<Mutex<Vec<u32>>> = Arc::default();
    tokio::spawn(answer(connection.clone(), ours.clone()));
    tokio::time::sleep(FIRST_CHECK).await;
    let mut asked_at: Option<SystemTime> = None;
    loop {
        let due = asked_at.is_none_or(|t| t.elapsed().unwrap_or_default() >= ASK_AGAIN);
        let needed = tokio::task::spawn_blocking(restart_needed_now)
            .await
            .unwrap_or(false);
        if needed && due {
            match notify(&connection).await {
                Ok(id) => {
                    asked_at = Some(SystemTime::now());
                    if let Ok(mut v) = ours.lock() {
                        v.push(id);
                    }
                    info!("asked to restart for security updates");
                }
                Err(e) => warn!("restart notice: {e}"),
            }
        }
        tokio::time::sleep(EVERY).await;
    }
}

async fn notify(connection: &zbus::Connection) -> zbus::Result<u32> {
    let hints: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> =
        std::collections::HashMap::new();
    connection
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                "Security updates",
                0u32,
                "system-software-update",
                TITLE,
                BODY,
                // Buttons: Later, then the main one, Restart now.
                vec!["later", "Later", "restart", "Restart now"],
                hints,
                0i32,
            ),
        )
        .await?
        .body()
        .deserialize()
}

/// "Restart now" on one of our cards restarts the computer.
async fn answer(connection: zbus::Connection, ours: Arc<Mutex<Vec<u32>>>) {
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
        if mine && action == "restart" {
            info!("restarting for security updates");
            if let Err(e) = std::process::Command::new("systemctl")
                .arg("reboot")
                .spawn()
            {
                warn!("restart: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_a_restart_is_needed() {
        let boot = 1_000_000;
        // Nothing new: no restart.
        assert!(!needs_restart(false, boot, &[boot - 5000]));
        assert!(!needs_restart(false, boot, &[]));
        // Written while starting (within a minute): no restart.
        assert!(!needs_restart(false, boot, &[boot + 30]));
        // A kernel installed after start: restart.
        assert!(needs_restart(false, boot, &[boot - 5000, boot + 3600]));
        // A package asked for one.
        assert!(needs_restart(true, boot, &[]));
    }
}
