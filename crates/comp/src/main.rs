//! `meridian-comp`: Meridian's compositor and window manager.
//!
//! Usage:
//!   meridian-comp              the desktop (started by meridian-session)
//!   meridian-comp --greeter    behind the sign-in screen (started by greetd)
//!   meridian-comp --nested     in a window of another desktop (development)
//!
//! A compositor is the program that draws everything on screen: it takes the
//! pictures each app draws, adds window frames, puts them in place, and sends
//! keyboard and mouse input to the right app.

mod audit;
mod backend;
mod cast;
mod clip;
mod clipboard;
mod cursor;
mod deco;
mod desktop;
mod desktops_bus;
mod file_drag;
mod focus;
mod grabs;
mod handlers;
mod input;
mod keyboard;
mod language;
mod live_settings;
mod lock;
mod motion;
mod panel_shadow;
mod remote_frame;
mod render;
mod screenshot;
mod shaders;
mod shortcuts;
mod sleep;
mod spawn;
mod state;
mod title;
mod video;
mod wallpaper;
mod xwayland;

use std::time::Duration;

use anyhow::Context;
use smithay::reexports::calloop::EventLoop;
use smithay::reexports::wayland_server::Display;
use tracing::{error, info};

use crate::backend::Backend;
use crate::state::{Meridian, SessionMode};

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,smithay=warn")),
        )
        .init();

    if let Err(err) = run() {
        // `{:#}` shows the error with its causes, on one line.
        error!("meridian-comp stopped: {err:#}");
        std::process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let nested = args.iter().any(|a| a == "--nested");
    let mode = if args.iter().any(|a| a == "--greeter") {
        SessionMode::Greeter
    } else {
        SessionMode::Desktop
    };

    let mut event_loop: EventLoop<'static, Meridian> =
        EventLoop::try_new().context("event loop")?;
    let display: Display<Meridian> = Display::new().context("Wayland display")?;
    let mut state = Meridian::new(
        display,
        event_loop.handle(),
        event_loop.get_signal(),
        mode,
        Backend::Starting,
    )?;
    if mode == SessionMode::Desktop {
        state.reload_settings();
    }

    if nested {
        backend::winit::init(&mut event_loop, &mut state)?;
    } else {
        backend::udev::init(&mut event_loop, &mut state)?;
    }

    // Tell programs started from now on where to find us. Done before any
    // other thread exists, so nothing reads the environment meanwhile.
    let socket = state.socket_name.clone();
    std::env::set_var("WAYLAND_DISPLAY", &socket);
    std::env::set_var("XDG_CURRENT_DESKTOP", "Meridian");
    std::env::set_var("XDG_SESSION_TYPE", "wayland");
    info!(socket = ?socket, ?mode, "Meridian is running");

    match mode {
        SessionMode::Greeter => {
            // The sign-in screen. When it exits (someone signed in, or it
            // failed), this compositor exits too and greetd takes over.
            let mut child = std::process::Command::new("meridian-greeter")
                .arg("login")
                .spawn()
                .context("could not start the sign-in screen")?;
            event_loop
                .handle()
                .insert_source(
                    smithay::reexports::calloop::timer::Timer::from_duration(
                        Duration::from_millis(500),
                    ),
                    move |_, _, state| {
                        if let Ok(Some(_)) = child.try_wait() {
                            state.loop_signal.stop();
                            return smithay::reexports::calloop::timer::TimeoutAction::Drop;
                        }
                        smithay::reexports::calloop::timer::TimeoutAction::ToDuration(
                            Duration::from_millis(500),
                        )
                    },
                )
                .map_err(|e| anyhow::anyhow!("greeter watch: {e}"))?;
        }
        SessionMode::Desktop => {
            sleep::watch(&event_loop.handle());
            desktops_bus::start(&event_loop.handle(), &mut state);
            cast::start(&mut state);
            xwayland::start(&event_loop.handle(), &mut state);
            clipboard::start(&event_loop.handle(), &mut state);
            wallpaper::start(&event_loop.handle(), &mut state);
            session_ready(&state);
            state.prestart_drawer();
            state.prestart_panels();
        }
    }

    event_loop
        .run(Some(Duration::from_millis(16)), &mut state, |state| {
            state.space.refresh();
            state.popups.cleanup();
            let _ = state.display_handle.flush_clients();
        })
        .context("event loop")?;
    Ok(())
}

/// Tells systemd the compositor is ready and shares WAYLAND_DISPLAY with the
/// other session services (the password prompt and, later, the shell), so
/// they can connect. Done by running `systemctl --user`, which is part of
/// every systemd system.
fn session_ready(state: &Meridian) {
    if std::env::var_os("NOTIFY_SOCKET").is_none() {
        return; // not started by systemd (for example --nested)
    }
    let socket = state.socket_name.to_string_lossy().to_string();
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "--no-block", "set-environment"])
        .arg(format!("WAYLAND_DISPLAY={socket}"))
        .arg("XDG_CURRENT_DESKTOP=Meridian")
        .arg("XDG_SESSION_TYPE=wayland")
        .status();
    if let Err(err) = notify_ready() {
        error!("could not tell systemd the session is ready: {err}");
    }
}

/// Tells systemd "ready" from this process itself, through the socket named
/// in `NOTIFY_SOCKET`. (The `systemd-notify` helper program can lose the
/// message: if it exits before systemd reads it, systemd cannot tell which
/// service sent it. Under load this stopped sessions from starting.)
fn notify_ready() -> std::io::Result<()> {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixDatagram};
    let Some(path) = std::env::var_os("NOTIFY_SOCKET") else {
        return Ok(());
    };
    let path = path.to_string_lossy().into_owned();
    let address = match path.strip_prefix('@') {
        // A name in the "abstract" space, not a file.
        Some(name) => SocketAddr::from_abstract_name(name.as_bytes())?,
        None => SocketAddr::from_pathname(&path)?,
    };
    let socket = UnixDatagram::unbound()?;
    socket.send_to_addr(b"READY=1", &address)?;
    Ok(())
}
