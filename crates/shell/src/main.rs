//! `meridian-shell`: everything Meridian draws on top of windows.
//!
//! ```text
//! meridian-shell bar                 the top bar (Milestone 4)
//! meridian-shell live-notice         the live-mode card with Install
//! meridian-shell drawer              the All apps drawer (Milestone 5)
//! meridian-shell desktop-menu X Y    the desktop right-click menu (Milestone 6)
//! meridian-shell clipboard X Y       the clipboard list (Ctrl+Alt+V)
//! meridian-shell send-menu X Y ID    Send to desktop, for window ID
//! meridian-shell switcher            the floating window switcher (Milestone 7)
//! meridian-shell open KIND TARGET    what a custom shortcut opens (app, file, web)
//! meridian-shell panel KIND X        a top bar panel under the click at X (Milestone 9)
//! meridian-shell panel messages X [CONVERSATION]  the Messages drop-down (Milestone 12)
//! meridian-shell search              universal search under the bar (Ctrl+Space)
//! meridian-shell panels              the helper that shows Search and the panels
//!                                    above (D92); `panel` and `search` ask it
//! meridian-shell screenshot          the screenshot tool (Ctrl+Shift+S, the camera icon)
//! meridian-shell cards               notification cards (started by the notifications service)
//! meridian-shell remote-help         remote help's questions and summary (Milestone 13)
//! meridian-shell icon-sheet FILE     writes every symbol at 16/24/32/48 px,
//!                                    on dark and light, to a PNG (for checks)
//! ```
//!
//! See docs/architecture/milestone-4.md.

mod bar;
mod battery_panel;
mod camera_ask;
mod cards;
mod clock_panel;
mod keyring_ask;
mod media_eq;
mod media_full;
mod media_library;
mod media_shelf;
mod media_videolib;
mod media_watch;
mod messages_panel;
mod open_with_window;
mod remote_dialog;
mod remote_panel;
mod share;
mod sharing_label;
use meridian_shell::dates;
mod desktop_menu;
mod desktops;
mod drawer;
mod notice;
mod open;
mod panel;
mod panels;
mod pills;
mod screens;
mod screenshot;
mod search_panel;
mod snap;
mod sound_panel;
use meridian_shell::status;
mod status_panel;
mod switcher;
mod switcher_logic;
mod wifi_panel;

use meridian_shell::{apps, bar_style, search, style, symbols};

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        // One top bar and one switcher per screen (D96): without
        // --screen, start a copy for each screen.
        Some("bar") => match screens::screen_arg(&args) {
            Some(screen) => bar::run(Some(screen)),
            None => match screens::supervise("bar") {
                Ok(true) => Ok(()),
                _ => bar::run(None),
            },
        },
        Some("live-notice") => notice::run(),
        Some("drawer") => drawer::run(args.iter().any(|a| a == "--show")),
        Some("switcher") => match screens::screen_arg(&args) {
            Some(screen) => switcher::run(Some(screen)),
            None => match screens::supervise("switcher") {
                Ok(true) => Ok(()),
                _ => switcher::run(None),
            },
        },
        Some("cards") => cards::run(),
        Some("remote-help") => remote_dialog::run(),
        // Search and the top bar's panels: the resident helper (D92).
        Some("panels") => panels::run(None),
        Some("search" | "panel") => match panels::Request::from_args(&args) {
            Some(request) => {
                let line = args.join(" ").replacen("panel ", "", 1);
                if panels::ask(&line) {
                    Ok(())
                } else {
                    // Not running: this becomes the helper.
                    panels::run(Some(request))
                }
            }
            None => Err(anyhow::anyhow!("panel needs clock and an x position")),
        },
        // Music opened in Nexus (D105): Amana's player plays it, with the
        // folder's other songs after it, and the big media panel opens.
        Some("play") => match args.get(1) {
            Some(file) => {
                let file = std::path::PathBuf::from(file);
                let file = file.canonicalize().unwrap_or(file);
                let (songs, start) = meridian_shell::player::queue_for(&file);
                meridian_shell::player::play(&songs, start)
                    .map(|()| {
                        // No panels helper running (it had stopped): start
                        // one, showing the big panel, and leave it running.
                        if !panels::ask("media-full") {
                            use std::os::unix::process::CommandExt;
                            let _ = std::process::Command::new("/proc/self/exe")
                                .args(["panel", "media-full"])
                                .process_group(0)
                                .spawn();
                        }
                    })
                    .map_err(anyhow::Error::from)
            }
            // From the drawer (no file): the Library.
            None => {
                if panels::ask("media-library") {
                    Ok(())
                } else {
                    panels::run(Some(panels::Request::MediaFull(true)))
                }
            }
        },
        Some("share") => share::run(&args[1..]),
        Some("ask-camera") => camera_ask::run(&args[1..]),
        Some("sharing") => sharing_label::run(&args[1..]),
        Some("keyring-ask") => keyring_ask::run(&args[1..]),
        Some("open-with") => open_with_window::run(&args[1..]),
        Some("screenshot") => {
            screenshot::run(args.get(1).map(String::as_str) == Some("--after-menu"))
        }
        Some("open") => match (args.get(1), args.get(2)) {
            (Some(kind), Some(target)) => open::run(kind, target),
            _ => Err(anyhow::anyhow!("open needs a kind and a target")),
        },
        Some(menu @ ("desktop-menu" | "clipboard" | "send-menu")) => {
            let num = |i: usize| {
                args.get(i)
                    .and_then(|v| v.parse::<f32>().ok())
                    .unwrap_or(0.0)
            };
            let at = iced::Point::new(num(1), num(2));
            let mode = match menu {
                "desktop-menu" => desktop_menu::Mode::Desktop,
                "clipboard" => desktop_menu::Mode::Clipboard,
                _ => desktop_menu::Mode::Send {
                    window: args.get(3).and_then(|v| v.parse().ok()).unwrap_or(0),
                },
            };
            desktop_menu::run(mode, at)
        }
        Some("icon-sheet") => match args.get(1) {
            Some(path) => meridian_icons::write_sheet(std::path::Path::new(path)),
            None => Err(anyhow::anyhow!("icon-sheet needs a file name")),
        },
        _ => {
            eprintln!("usage: meridian-shell bar | live-notice | icon-sheet FILE");
            std::process::exit(2);
        }
    };
    if let Err(err) = result {
        eprintln!("meridian-shell: {err:#}");
        std::process::exit(1);
    }
}
