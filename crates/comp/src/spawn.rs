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

    /// Sends a signal by name ("USR1", "USR2"): how the compositor tells the
    /// resident drawer to show or hide (D89).
    pub fn signal(&self, name: &str) {
        let _ = Command::new("kill")
            .arg(format!("-{name}"))
            .arg(self.pid.to_string())
            .status();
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
        .envs(state.x_display.map(|n| ("DISPLAY", format!(":{n}"))))
        .stdin(Stdio::null())
        .process_group(0);
    // The language chosen in Settings during this session (language.rs).
    if let Some(language) = &state.language_now {
        for name in crate::language::NAMES {
            command.env_remove(name);
        }
        command.envs(language.iter().map(|(n, v)| (n, v)));
    }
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

/// "Open on desktop": apps started for another desktop, waiting for their
/// first window. A window belongs to an app if its process is the one
/// started or one of that process's children. Forgotten after
/// [`TargetDesktop::WAIT`], in case the app never opens a window.
#[derive(Debug, Default, Clone)]
pub struct TargetDesktop {
    waiting: Vec<(u32, u8, Instant)>,
}

/// The parent of a process, from /proc.
fn parent_of(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name is in brackets and may contain spaces: read after the last ')'.
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(1)?.parse().ok()
}

impl TargetDesktop {
    pub const WAIT: Duration = Duration::from_secs(60);

    pub fn add(&mut self, pid: u32, desktop: u8, now: Instant) {
        self.waiting.push((pid, desktop, now));
    }

    /// The desktop for a new window of process `pid`, used up once taken.
    /// `parent` finds a process's parent (passed in so tests need no /proc).
    pub fn take_for(
        &mut self,
        pid: u32,
        now: Instant,
        parent: impl Fn(u32) -> Option<u32>,
    ) -> Option<u8> {
        self.waiting
            .retain(|(_, _, since)| now.saturating_duration_since(*since) < Self::WAIT);
        // Walk up from the window's process to the start of the system.
        let mut current = Some(pid);
        let mut steps = 0;
        while let Some(p) = current {
            if let Some(i) = self.waiting.iter().position(|(w, _, _)| *w == p) {
                return Some(self.waiting.remove(i).1);
            }
            steps += 1;
            if p <= 1 || steps > 64 {
                break;
            }
            current = parent(p);
        }
        None
    }

    pub fn take(&mut self, pid: u32, now: Instant) -> Option<u8> {
        self.take_for(pid, now, parent_of)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_of_the_app_or_its_children_go_once_and_only_in_time() {
        let now = Instant::now();
        // 300 started 400, which started 500.
        let parent = |p: u32| match p {
            500 => Some(400),
            400 => Some(300),
            _ => Some(1),
        };
        let mut target = TargetDesktop::default();
        target.add(300, 2, now);
        assert_eq!(target.take_for(999, now, parent), None); // another app
        assert_eq!(target.take_for(500, now, parent), Some(2)); // a grandchild
        assert_eq!(target.take_for(500, now, parent), None); // only once
        target.add(300, 3, now);
        assert_eq!(
            target.take_for(300, now + TargetDesktop::WAIT, parent),
            None
        );
    }
}
