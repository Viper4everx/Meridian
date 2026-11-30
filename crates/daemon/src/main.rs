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
mod disk;
mod firewall;
mod notifications;
mod notify_bus;
mod pin_notice;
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
    eprintln!("usage: meridian-daemon system | user | set-purpose --install personal|organization | pam-fingerprint [--admin]");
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
        // Called by PAM (pam_exec, Milestone 16): exit 0 sends PAM to the
        // fingerprint reader instead of the password check.
        ["pam-fingerprint"] => pam_fingerprint(false),
        ["pam-fingerprint", "--admin"] => pam_fingerprint(true),
        _ => usage(),
    };
    if let Err(err) = result {
        eprintln!("meridian-daemon: {err:#}");
        std::process::exit(1);
    }
}

/// Reads what PAM passes (the password box's text) and exits 0 when the
/// "Use fingerprint" button sent it; 1 otherwise. Never prints it.
fn pam_fingerprint(admin_prompt: bool) -> ! {
    use std::io::Read;
    let mut given = Vec::new();
    let _ = std::io::stdin().take(4096).read_to_end(&mut given);
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    let yes =
        meridian_config::fingerprint::use_reader(&given, admin_prompt, purpose.is_organization());
    given.fill(0);
    std::process::exit(if yes { 0 } else { 1 });
}

fn runtime() -> anyhow::Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?)
}
