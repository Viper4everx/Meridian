//! `meridian-daemon`: Meridian's background services.
//!
//! ```text
//! meridian-daemon system                    audit log and purpose (root, system bus)
//! meridian-daemon user                      settings for the signed-in person
//! meridian-daemon set-purpose --install P   used by the installer
//! ```
//!
//! See `docs/architecture/milestone-3.md`.

mod app_updates;
mod apps;
mod caller;
mod firewall;
mod notifications;
mod notify_bus;
mod remote;
mod restart_notice;
mod storage_watch;
mod system;
mod user;

use meridian_config::Purpose;

/// Waits for Ctrl+C or systemd's stop signal, whichever comes first.
pub async fn wait_for_stop() -> anyhow::Result<()> {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
    Ok(())
}

fn usage() -> ! {
    eprintln!("usage: meridian-daemon system | user | set-purpose --install personal|organization");
    std::process::exit(2);
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["system"] => runtime().and_then(|rt| rt.block_on(system::run(system::Paths::installed()))),
        ["user"] => runtime().and_then(|rt| rt.block_on(user::run())),
        // The installer runs this inside the new system, before it first
        // starts, so there is no service to talk to yet.
        ["set-purpose", "--install", word] => match word.parse::<Purpose>() {
            Ok(purpose) => meridian_config::write_purpose(
                std::path::Path::new(meridian_config::PURPOSE_FILE),
                purpose,
            )
            .map_err(anyhow::Error::from),
            Err(err) => Err(anyhow::Error::from(err)),
        },
        _ => usage(),
    };
    if let Err(err) = result {
        eprintln!("meridian-daemon: {err:#}");
        std::process::exit(1);
    }
}

fn runtime() -> anyhow::Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?)
}
