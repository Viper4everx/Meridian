//! Starting other programs: the lock screen, the drawer, and apps.

use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tracing::{info, warn};

use crate::state::Meridian;

/// A program this compositor started, while it runs.
#[derive(Debug, Clone)]
pub struct Running {
    pub pid: u32,
    alive: Arc<AtomicBool>,
}

impl Running {
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Asks the program to close (SIGTERM, the polite request).
    pub fn close(&self) {
        let _ = Command::new("kill").arg(self.pid.to_string()).status();
    }
}

/// Starts `program` connected to this compositor. It runs in its own process
/// group, so it is not stopped together with the compositor by accident
/// (for example on Ctrl+C during development).
pub fn spawn(state: &Meridian, program: &str, args: &[&str]) -> Option<Running> {
    let mut command = Command::new(program);
    command
        .args(args)
        .env("WAYLAND_DISPLAY", &state.socket_name)
        .env("XDG_CURRENT_DESKTOP", "Meridian")
        .env("XDG_SESSION_TYPE", "wayland")
        .env_remove("DISPLAY")
        .stdin(Stdio::null())
        .process_group(0);
    match command.spawn() {
        Ok(mut child) => {
            info!(program, "started");
            let alive = Arc::new(AtomicBool::new(true));
            let flag = Arc::clone(&alive);
            let pid = child.id();
            // Wait for it on a small thread, so it does not linger as a
            // "zombie" process after it ends.
            std::thread::spawn(move || {
                let _ = child.wait();
                flag.store(false, Ordering::SeqCst);
            });
            Some(Running { pid, alive })
        }
        Err(err) => {
            warn!(program, %err, "could not start");
            None
        }
    }
}

/// "The next window to open goes to desktop N" (Open on desktop). Expires
/// after [`TargetDesktop::WAIT`], in case the app never opens a window.
#[derive(Debug, Default, Clone, Copy)]
pub struct TargetDesktop {
    pending: Option<(u8, Instant)>,
}

impl TargetDesktop {
    pub const WAIT: Duration = Duration::from_secs(15);

    pub fn set(&mut self, desktop: u8, now: Instant) {
        self.pending = Some((desktop, now));
    }

    /// The desktop for a window opening `now`, used up once taken.
    pub fn take(&mut self, now: Instant) -> Option<u8> {
        let (desktop, since) = self.pending.take()?;
        (now.saturating_duration_since(since) < Self::WAIT).then_some(desktop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_window_goes_once_and_only_in_time() {
        let now = Instant::now();
        let mut target = TargetDesktop::default();
        assert_eq!(target.take(now), None);
        target.set(3, now);
        assert_eq!(target.take(now + Duration::from_secs(2)), Some(3));
        assert_eq!(target.take(now + Duration::from_secs(3)), None);
        target.set(2, now);
        assert_eq!(target.take(now + TargetDesktop::WAIT), None);
    }
}
