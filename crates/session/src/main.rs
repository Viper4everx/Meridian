//! `meridian-session`: starts a Meridian session.
//!
//! greetd runs this program as the person who just signed in. It:
//! 1. tells systemd (the service manager every Debian system has) about the
//!    session: which seat, which display, which language;
//! 2. starts `meridian.service` (the compositor) and waits until it stops;
//! 3. tidies up, so the next sign-in starts clean.
//!
//! The compositor and its helpers (the password prompt, and from later
//! milestones the shell and daemon) run as systemd services, so systemd can
//! restart a helper that crashes and stop everything at sign-out.

mod folders;

use std::process::Command;

use anyhow::{bail, Context, Result};
use meridian_audit::Event;

/// Settings passed on to every program in the session.
const DESKTOP_ENV: &[(&str, &str)] = &[
    ("XDG_CURRENT_DESKTOP", "Meridian"),
    ("XDG_SESSION_DESKTOP", "meridian"),
    ("XDG_SESSION_TYPE", "wayland"),
];

/// Variables systemd's services need to see from the sign-in.
const IMPORTED: &[&str] = &[
    "XDG_SESSION_ID",
    "XDG_SEAT",
    "XDG_VTNR",
    "XDG_SESSION_CLASS",
    "XDG_CURRENT_DESKTOP",
    "XDG_SESSION_DESKTOP",
    "XDG_SESSION_TYPE",
    "LANG",
    "LANGUAGE",
    "LC_ALL",
    "PATH",
];

fn main() {
    if let Err(err) = run() {
        eprintln!("meridian-session: {err:#}");
        std::process::exit(1);
    }
}

/// Sends an event to the audit log. A failure is reported but never stops
/// the session: people must always be able to sign in.
fn record(event: Event) {
    if let Err(err) = meridian_audit::client::record_blocking(&event) {
        eprintln!(
            "meridian-session: could not record {}: {err}",
            event.describe()
        );
    }
}

fn systemctl(args: &[&str]) -> Result<()> {
    let status = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .status()
        .context("starting systemctl")?;
    if !status.success() {
        bail!("systemctl --user {} failed", args.join(" "));
    }
    Ok(())
}

fn run() -> Result<()> {
    // No Desktop folder (blueprint 4.5b). A problem here must never stop
    // the person signing in.
    if let Some((home, config)) = folders::locations() {
        match folders::set_up(&home, &config) {
            Ok(folders::OldDesktop::KeptBecauseNotEmpty) => eprintln!(
                "meridian-session: ~/Desktop has files in it; left alone (saving goes to Documents)"
            ),
            Ok(_) => {}
            Err(err) => eprintln!("meridian-session: setting up folders: {err}"),
        }
    }

    for (key, value) in DESKTOP_ENV {
        // Single-threaded at this point, so changing the environment is safe.
        std::env::set_var(key, value);
    }

    // A previous session that ended badly may have left the compositor
    // running; never start a second one.
    if Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", "meridian.service"])
        .status()
        .is_ok_and(|s| s.success())
    {
        bail!("a Meridian session is already running");
    }

    // Forget the previous session's display, then share this sign-in's
    // details with systemd and with D-Bus activated programs.
    let _ = systemctl(&["unset-environment", "WAYLAND_DISPLAY", "DISPLAY"]);
    let present: Vec<&str> = IMPORTED
        .iter()
        .copied()
        .filter(|name| std::env::var_os(name).is_some())
        .collect();
    let mut args = vec!["import-environment"];
    args.extend(&present);
    systemctl(&args)?;
    let _ = Command::new("dbus-update-activation-environment")
        .arg("--systemd")
        .args(&present)
        .status();

    // Recorded on organization computers (the audit service decides).
    record(Event::SignedIn);

    // Start the compositor and wait for it to stop (sign-out or failure).
    let result = systemctl(&["--wait", "start", "meridian.service"]);
    record(Event::SignedOut);

    // Stop the session's helpers too.
    let _ = systemctl(&["stop", "graphical-session.target"]);
    let _ = systemctl(&["unset-environment", "WAYLAND_DISPLAY"]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_settings_are_also_imported() {
        for (key, _) in DESKTOP_ENV {
            assert!(IMPORTED.contains(key), "{key} must reach systemd services");
        }
    }

    #[test]
    fn session_id_is_imported() {
        // Services use it to find the sign-in (seat, screen) in logind.
        assert!(IMPORTED.contains(&"XDG_SESSION_ID"));
    }
}
