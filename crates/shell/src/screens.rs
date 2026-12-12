//! One top bar and one window switcher on every screen (D96).
//!
//! `meridian-shell bar` and `meridian-shell switcher` (started by their
//! systemd services) don't draw anything themselves any more: they ask the
//! compositor for the screens and start one copy per screen,
//! `meridian-shell bar --screen HDMI-1`, and so on. When a screen is
//! plugged in or out the compositor says `ScreensChanged`, and copies are
//! started or stopped to match. A copy that stops by itself (a crash) is
//! started again two seconds later.
//!
//! If the compositor can't be asked within half a minute (an older one),
//! the program simply runs once, on the screen the compositor picks, as before.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::StreamExt;
use iced_layershell::settings::StartMode;

const BUS_NAME: &str = "org.meridian.Compositor";
const PATH: &str = "/org/meridian/Desktops";
const INTERFACE: &str = "org.meridian.Desktops1";

/// The screen named after `--screen` in the arguments, if any.
pub fn screen_arg(args: &[String]) -> Option<String> {
    let at = args.iter().position(|a| a == "--screen")?;
    args.get(at + 1).cloned()
}

/// Where a copy shows itself: its own screen, or (without one) the screen
/// the compositor picks.
pub fn start_mode(screen: Option<&str>) -> StartMode {
    match screen {
        Some(name) => StartMode::TargetScreen(name.to_string()),
        None => StartMode::Active,
    }
}

/// The screens' names, as the compositor lists them.
async fn screens(conn: &zbus::Connection) -> Option<Vec<String>> {
    let reply = conn
        .call_method(Some(BUS_NAME), PATH, Some(INTERFACE), "Screens", &())
        .await
        .ok()?;
    let list: Vec<(String, u32, u32)> = reply.body().deserialize().ok()?;
    Some(list.into_iter().map(|(name, _, _)| name).collect())
}

/// Which copies to start and stop so there is one per screen: (start,
/// stop). `running` are the screens with a copy that is still going.
pub fn plan(screens: &[String], running: &[String]) -> (Vec<String>, Vec<String>) {
    let start = screens
        .iter()
        .filter(|s| !running.contains(s))
        .cloned()
        .collect();
    let stop = running
        .iter()
        .filter(|r| !screens.contains(r))
        .cloned()
        .collect();
    (start, stop)
}

/// Keeps one `meridian-shell ROLE --screen NAME` per screen until the
/// session ends. Returns false at once if the compositor can't be asked,
/// so the caller runs a single copy instead.
pub fn supervise(role: &'static str) -> anyhow::Result<bool> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async move {
        let Ok(conn) = zbus::Connection::session().await else {
            return Ok(false);
        };
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(INTERFACE)?
            .path(PATH)?
            .member("ScreensChanged")?
            .build();
        // Listen first, so a screen plugged in meanwhile isn't missed.
        let mut signals = zbus::MessageStream::for_match_rule(rule, &conn, Some(8)).await?;
        // At the start of a session the compositor may not be on the bus
        // yet: ask again for up to half a minute.
        let mut names = None;
        for _ in 0..30 {
            names = screens(&conn).await;
            if names.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        let Some(mut names) = names else {
            return Ok(false);
        };
        let program = std::env::current_exe()?;
        let mut copies: HashMap<String, tokio::process::Child> = HashMap::new();
        loop {
            // Forget copies that stopped by themselves, so they start again.
            copies.retain(|_, child| matches!(child.try_wait(), Ok(None)));
            let running: Vec<String> = copies.keys().cloned().collect();
            let (start, stop) = plan(&names, &running);
            for name in stop {
                if let Some(mut child) = copies.remove(&name) {
                    let _ = child.start_kill();
                    tracing::info!(role, screen = %name, "screen gone; stopped its copy");
                }
            }
            for name in start {
                match tokio::process::Command::new(&program)
                    .args([role, "--screen", &name])
                    .kill_on_drop(true)
                    .spawn()
                {
                    Ok(child) => {
                        tracing::info!(role, screen = %name, "started a copy");
                        copies.insert(name, child);
                    }
                    Err(err) => tracing::warn!(role, screen = %name, "could not start: {err}"),
                }
            }
            tokio::select! {
                signal = signals.next() => {
                    if signal.is_none() {
                        // The compositor went away: the session is ending.
                        return Ok(true);
                    }
                }
                () = tokio::time::sleep(Duration::from_secs(2)) => {}
            }
            if let Some(now) = screens(&conn).await {
                names = now;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn one_copy_per_screen() {
        // A second screen is plugged in.
        assert_eq!(
            plan(&v(&["eDP-1", "HDMI-1"]), &v(&["eDP-1"])),
            (v(&["HDMI-1"]), v(&[]))
        );
        // It is unplugged again.
        assert_eq!(
            plan(&v(&["eDP-1"]), &v(&["eDP-1", "HDMI-1"])),
            (v(&[]), v(&["HDMI-1"]))
        );
        // Nothing changed.
        assert_eq!(plan(&v(&["eDP-1"]), &v(&["eDP-1"])), (v(&[]), v(&[])));
    }

    #[test]
    fn the_screen_comes_from_the_arguments() {
        assert_eq!(
            screen_arg(&v(&["bar", "--screen", "HDMI-1"])).as_deref(),
            Some("HDMI-1")
        );
        assert_eq!(screen_arg(&v(&["bar"])), None);
        assert_eq!(screen_arg(&v(&["bar", "--screen"])), None);
    }
}
