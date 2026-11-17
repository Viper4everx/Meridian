//! Starting other programs (the lock screen, the stand-in Terminal).

use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

use tracing::{info, warn};

use crate::state::Meridian;

/// Starts `program` connected to this compositor. It runs in its own process
/// group, so it is not stopped together with the compositor by accident
/// (for example on Ctrl+C during development).
pub fn spawn(state: &Meridian, program: &str, args: &[&str]) {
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
            // Wait for it on a small thread, so it does not linger as a
            // "zombie" process after it ends.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(err) => warn!(program, %err, "could not start"),
    }
}
