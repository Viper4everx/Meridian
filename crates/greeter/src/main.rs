//! `meridian-greeter`: Meridian's password screens.
//!
//!   meridian-greeter login           the sign-in screen (started by greetd)
//!   meridian-greeter lock            the lock screen (started by the compositor)
//!   meridian-greeter polkit          the administrator-password service
//!   meridian-greeter polkit-dialog   one administrator-password window
//!
//! One program with several modes, because they share their look and their
//! password field.

mod lock;
mod login;
mod polkit;
mod reader;
mod style;
mod users;

use tracing::error;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("login") => login::run(),
        Some("lock") => lock::run(),
        Some("polkit") => polkit::agent(),
        Some("polkit-dialog") => polkit::dialog(&args[1..]),
        _ => {
            eprintln!("usage: meridian-greeter login | lock | polkit");
            std::process::exit(2);
        }
    };
    if let Err(err) = result {
        error!("{err:#}");
        std::process::exit(1);
    }
}
