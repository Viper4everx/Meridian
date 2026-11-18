//! `meridian-shell`: everything Meridian draws on top of windows.
//!
//! ```text
//! meridian-shell bar                 the top bar (Milestone 4)
//! meridian-shell live-notice         the live-mode card with Install
//! meridian-shell drawer              the All apps drawer (Milestone 5)
//! meridian-shell power-menu [MARGIN] the battery indicator's menu
//! meridian-shell icon-sheet FILE     writes every symbol at 16/24/32/48 px,
//!                                    on dark and light, to a PNG (for checks)
//! ```
//!
//! See docs/architecture/milestone-4.md.

mod apps;
mod bar;
mod desktops;
mod drawer;
mod menu;
mod notice;
mod pills;
mod search;
mod status;
mod style;
mod symbols;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("bar") => bar::run(),
        Some("live-notice") => notice::run(),
        Some("drawer") => drawer::run(),
        Some("power-menu") => {
            let margin = args.get(1).and_then(|m| m.parse().ok()).unwrap_or(8);
            menu::run(margin)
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
