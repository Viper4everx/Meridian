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
mod devices;
mod disk;
mod drivers;
mod firewall;
mod homenet;
mod language;
mod malware;
mod notifications;
mod notify_bus;
mod people;
mod pin_notice;
mod remote;
mod restart_notice;
mod storage_watch;
mod system;
mod tls;
mod tor;
mod user;
mod workchat;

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
    eprintln!("usage: meridian-daemon system | user | device-rules | set-purpose --install personal|organization | pam-fingerprint [--admin] | pam-keyring-note | pam-keyring-skip | pam-admin-allowed | purpose");
    std::process::exit(2);
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                // Tor's own parts only report errors: while a computer is
                // offline they would otherwise write dozens of warnings a
                // minute (found in testing; Meridian's tor.rs still says
                // when Tor connects or can't).
                .unwrap_or_else(|_| {
                    tracing_subscriber::EnvFilter::new(
                        "info,arti_client=error,tor_dirmgr=error,tor_circmgr=error,\
                         tor_chanmgr=error,tor_guardmgr=error,tor_hsservice=error,\
                         tor_proto=error,tor_netdir=error",
                    )
                }),
        )
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["system"] => runtime().and_then(|rt| rt.block_on(system::run(system::Paths::installed()))),
        // D72: IT's USB storage rule, at start-up (meridian-device-rules.service).
        ["device-rules"] => runtime().map(|rt| rt.block_on(devices::apply_usb_rule())),
        ["user"] => runtime().and_then(|rt| rt.block_on(user::run())),
        // The installer runs this inside the new system, before it first
        // starts, so there is no service to talk to yet.
        ["set-purpose", "--install", word] => match word.parse::<Purpose>() {
            Ok(purpose) => meridian_config::write_purpose(
                std::path::Path::new(meridian_config::PURPOSE_FILE),
                purpose,
            )
            .map_err(anyhow::Error::from)
            .and_then(|()| {
                // Organization computers (Milestone 16): IT installs them,
                // so the account made in the installer is IT's
                // administrator account; people get regular accounts.
                if purpose.is_organization() {
                    make_installer_account_it()
                } else {
                    Ok(())
                }
            }),
            Err(err) => Err(anyhow::Error::from(err)),
        },
        // For polkit's rules (Milestone 16): prints "personal" or
        // "organization".
        ["purpose"] => {
            let (purpose, _) =
                meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
            println!("{purpose}");
            Ok(())
        }
        // Called by PAM for `sudo` (Milestone 16): on organization
        // computers only IT's accounts may be administrators.
        ["pam-admin-allowed"] => {
            let (purpose, _) =
                meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
            let user = std::env::var("PAM_USER").unwrap_or_default();
            let it = system::group_members(system::IT_GROUP);
            std::process::exit(if admin_allowed(purpose.is_organization(), &user, &it) {
                0
            } else {
                1
            });
        }
        // Called by PAM (pam_exec, Milestone 16): exit 0 sends PAM to the
        // fingerprint reader instead of the password check.
        ["pam-fingerprint"] => pam_fingerprint(false),
        ["pam-fingerprint", "--admin"] => pam_fingerprint(true),
        // The keyring (D72), called by PAM at sign-in: remembers whether the
        // fingerprint was used (no password to unlock the keyring with) ...
        ["pam-keyring-note"] => pam_keyring_note(),
        // ... and, when the session opens, says so (exit 0 = fingerprint:
        // the keyring step is skipped, so the marker never becomes the
        // keyring's password).
        ["pam-keyring-skip"] => {
            let user = std::env::var("PAM_USER").unwrap_or_default();
            let note = keyring_note(&user);
            let used = note
                .as_deref()
                .is_some_and(|n| std::fs::remove_file(n).is_ok());
            std::process::exit(if used { 0 } else { 1 });
        }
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

/// Where the "fingerprint was used" note for `user` is kept until the
/// session opens (only in memory: /run is emptied at start-up).
fn keyring_note(user: &str) -> Option<std::path::PathBuf> {
    let ok = !user.is_empty()
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && !user.starts_with('.');
    ok.then(|| std::path::Path::new("/run/meridian/keyring-fingerprint").join(user))
}

/// Reads what PAM passes at sign-in; notes the fingerprint marker, clears
/// the note for a typed password. Always says yes (it checks nothing).
fn pam_keyring_note() -> ! {
    use std::io::Read;
    let mut given = Vec::new();
    let _ = std::io::stdin().take(4096).read_to_end(&mut given);
    let marker = meridian_config::fingerprint::use_reader(&given, false, false);
    given.fill(0);
    let user = std::env::var("PAM_USER").unwrap_or_default();
    if let Some(note) = keyring_note(&user) {
        if marker {
            if let Some(dir) = note.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&note, "");
        } else {
            let _ = std::fs::remove_file(&note);
        }
    }
    std::process::exit(0);
}

/// Whether `user` may act as administrator: anyone the computer's own
/// rules allow on personal computers; only IT's accounts on organization
/// computers.
pub fn admin_allowed(organization: bool, user: &str, it_accounts: &[String]) -> bool {
    !organization || it_accounts.iter().any(|a| a == user)
}

/// The first person's account in a passwd file (user ids 1000 to 59999).
pub fn first_person(passwd: &str) -> Option<String> {
    passwd
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            let uid: u32 = f.get(2)?.parse().ok()?;
            (1000..60000)
                .contains(&uid)
                .then(|| (uid, f[0].to_string()))
        })
        .min()
        .map(|(_, name)| name)
}

/// The installer's account becomes IT's administrator account.
fn make_installer_account_it() -> anyhow::Result<()> {
    let passwd = std::fs::read_to_string("/etc/passwd")?;
    let Some(user) = first_person(&passwd) else {
        return Ok(());
    };
    let run = |args: &[&str]| {
        std::process::Command::new(args[0])
            .args(&args[1..])
            .status()
    };
    run(&["groupadd", "--system", "--force", system::IT_GROUP])?;
    run(&["gpasswd", "--add", &user, system::IT_GROUP])?;
    Ok(())
}

fn runtime() -> anyhow::Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_it_on_organization_computers() {
        let it = vec!["it-lee".to_string()];
        assert!(admin_allowed(false, "amina", &it));
        assert!(!admin_allowed(true, "amina", &it));
        assert!(admin_allowed(true, "it-lee", &it));
        assert!(!admin_allowed(true, "", &[]));
    }

    #[test]
    fn finds_the_first_person() {
        let passwd = "root:x:0:0::/root:/bin/bash\n_greetd:x:101:101::/:/usr/sbin/nologin\n\
                      lee:x:1001:1001::/home/lee:/bin/bash\nada:x:1000:1000::/home/ada:/bin/bash\n\
                      nobody:x:65534:65534::/:/usr/sbin/nologin\n";
        assert_eq!(first_person(passwd).as_deref(), Some("ada"));
        assert_eq!(first_person("root:x:0:0::/root:/bin/bash\n"), None);
    }
}
