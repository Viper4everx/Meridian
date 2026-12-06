//! App Center's install service (Milestone 15, decision D46): installs,
//! removes and updates Flathub apps **for the whole computer**, on the
//! system bus as `org.meridian.Apps1` at `/org/meridian/Apps`.
//!
//! - **Personal computer:** the person at the screen may, without a
//!   password.
//! - **Organization computer:** the administrator password (polkit
//!   `org.meridian.apps.manage`), and every change is an audit record.
//! - Only Flathub app IDs are accepted, and only from the `flathub` remote.
//! - One job at a time; progress is announced with the `Progress` signal.
//! - An install can be cancelled (`Cancel`): flatpak is stopped, and the
//!   shared parts it already brought (that no app uses) are removed again.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use meridian_appcenter::flatpak::is_app_id;
use meridian_audit::Event;
use tokio::io::AsyncReadExt;
use tokio::sync::Mutex;
use tracing::{info, warn};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;

use crate::caller::{authorize, identify, Caller};
use crate::system::{daemon_sender, Audit};

pub const PATH: &str = "/org/meridian/Apps";
const ACTION_APPS: &str = "org.meridian.apps.manage";
const FLATHUB_FILE: &str = "/usr/share/meridian/flathub.flatpakrepo";
/// The name flatpak runs under while it works, so Cancel can stop it.
const JOB_UNIT: &str = "meridian-app-job";
/// What a cancelled install answers (App Center shows it as it is).
pub const CANCELLED: &str = "Installing was cancelled. Nothing was installed.";
/// Nobody is installing (`installer` holds a person's user number).
const NOBODY: u32 = u32::MAX;

/// What the rule says for a caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Allow,
    AskAdministrator,
    Refuse,
}

/// Who may install, remove and update (D46).
pub fn rule(organization: bool, caller_at_screen: bool, caller_is_root: bool) -> Rule {
    if organization {
        Rule::AskAdministrator
    } else if caller_at_screen || caller_is_root {
        Rule::Allow
    } else {
        Rule::Refuse
    }
}

/// The latest "NN%" in flatpak's output so far (it prints progress as it
/// goes). None when there is none.
pub fn percent_in(text: &str) -> Option<i32> {
    text.split(|c: char| c == '\r' || c == '\n' || c.is_whitespace())
        .filter_map(|w| w.strip_suffix('%')?.parse::<i32>().ok())
        .rfind(|p| (0..=100).contains(p))
}

/// What flatpak is doing, in plain words, from one of its lines (outside a
/// terminal it prints "Installing runtime/org.freedesktop.Platform/…",
/// "Installing app/org.luanti.luanti/…", and no percentages).
pub fn stage_in(line: &str) -> Option<String> {
    let line = line.trim();
    let (verb, rest) = line.split_once(' ')?;
    let doing = match verb {
        "Installing" => "Downloading",
        "Updating" => "Updating",
        "Uninstalling" => "Removing",
        _ => return None,
    };
    let what = if rest.starts_with("app/") {
        "the app"
    } else if rest.contains(".Locale/") {
        "translations"
    } else if rest.starts_with("runtime/") {
        "shared parts"
    } else {
        return None;
    };
    Some(format!("{doing} {what}"))
}

#[derive(Clone)]
pub struct AppsService {
    audit: Audit,
    busy: Arc<Mutex<()>>,
    /// Who started the install running now (NOBODY: none).
    installer: Arc<AtomicU32>,
    /// Cancel was asked for the install running now.
    cancelled: Arc<AtomicBool>,
}

fn failed(e: impl std::fmt::Display) -> zbus::fdo::Error {
    zbus::fdo::Error::Failed(e.to_string())
}

impl AppsService {
    pub fn new(audit: Audit) -> Self {
        Self {
            audit,
            busy: Arc::new(Mutex::new(())),
            installer: Arc::new(AtomicU32::new(NOBODY)),
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    async fn check(
        &self,
        conn: &zbus::Connection,
        header: &Header<'_>,
    ) -> zbus::fdo::Result<Caller> {
        let caller = identify(conn, header).await?;
        let organization = self.audit.is_organization().await;
        let at_screen = crate::remote::person_at_screen(conn).await == Some(caller.uid);
        match rule(organization, at_screen, caller.uid == 0) {
            Rule::Allow => Ok(caller),
            Rule::AskAdministrator => {
                authorize(conn, &caller, ACTION_APPS).await?;
                Ok(caller)
            }
            Rule::Refuse => Err(zbus::fdo::Error::AccessDenied(
                "only the person at the computer can install apps".into(),
            )),
        }
    }

    /// Runs flatpak as root, outside this service's sandbox, announcing
    /// progress as it goes.
    async fn run_flatpak(
        &self,
        app: &str,
        stage: &str,
        args: &[&str],
        emitter: &SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let _ = Self::progress(emitter, app, -2, stage).await;
        let mut child = tokio::process::Command::new("systemd-run")
            // stdbuf: flatpak's lines arrive as it prints them (outside a
            // terminal they would otherwise only come at the end).
            .args([
                "--wait",
                "--quiet",
                "--collect",
                "--pipe",
                &format!("--unit={JOB_UNIT}"),
                "--",
                "stdbuf",
                "-oL",
                "flatpak",
            ])
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(failed)?;
        let mut out = child.stdout.take();
        let mut err_text = String::new();
        let mut errors = child.stderr.take();
        let mut seen = String::new();
        let mut last = 0;
        let mut said = String::new();
        let mut buf = [0u8; 4096];
        if let Some(out) = out.as_mut() {
            loop {
                let n = out.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                seen.push_str(&String::from_utf8_lossy(&buf[..n]));
                if let Some(p) = percent_in(&seen) {
                    if p != last {
                        last = p;
                        let _ = Self::progress(emitter, app, p, stage).await;
                    }
                }
                // Each new line saying what flatpak works on: shown with a
                // "working" bar (-2: no percentage known).
                if let Some(now) = seen.lines().filter_map(stage_in).next_back() {
                    if now != said {
                        let _ = Self::progress(emitter, app, -2, &now).await;
                        said = now;
                    }
                }
                if seen.len() > 8192 {
                    seen = seen[seen.len() - 1024..].to_string();
                }
            }
        }
        if let Some(e) = errors.as_mut() {
            let _ = e.read_to_string(&mut err_text).await;
        }
        let status = child.wait().await.map_err(failed)?;
        if status.success() {
            let _ = Self::progress(emitter, app, 100, "Done").await;
            Ok(())
        } else {
            let why = err_text
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("flatpak failed")
                .trim()
                .to_string();
            warn!(%app, %why, "app center job failed");
            let _ = Self::progress(emitter, app, -1, "Failed").await;
            Err(failed(why))
        }
    }

    /// Install's work: Flathub, then the app.
    async fn install_steps(&self, app: &str, emitter: &SignalEmitter<'_>) -> zbus::fdo::Result<()> {
        // Flathub is added at first start; add it here too if that failed.
        let _ = self
            .run_flatpak(
                app,
                "Preparing",
                &[
                    "remote-add",
                    "--system",
                    "--if-not-exists",
                    "flathub",
                    FLATHUB_FILE,
                ],
                emitter,
            )
            .await;
        if self.cancelled.load(Ordering::SeqCst) {
            return Ok(());
        }
        self.run_flatpak(
            app,
            "Installing",
            &[
                "install",
                "--system",
                "--noninteractive",
                "-y",
                meridian_appcenter::REMOTE,
                app,
            ],
            emitter,
        )
        .await
    }

    async fn record(&self, caller: &Caller, event: Event) {
        if let Err(e) = self
            .audit
            .add(&daemon_sender(&caller.user, caller.uid), event)
            .await
        {
            warn!("app center audit: {e}");
        }
    }
}

#[zbus::interface(name = "org.meridian.Apps1")]
impl AppsService {
    /// Installs a Flathub app for the whole computer.
    async fn install(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        app: String,
    ) -> zbus::fdo::Result<()> {
        if !is_app_id(&app) {
            return Err(zbus::fdo::Error::InvalidArgs(format!(
                "not an app ID: {app}"
            )));
        }
        let caller = self.check(conn, &header).await?;
        let Ok(_job) = self.busy.try_lock() else {
            return Err(failed(
                "App Center is busy with another app; try again in a moment",
            ));
        };
        self.cancelled.store(false, Ordering::SeqCst);
        self.installer.store(caller.uid, Ordering::SeqCst);
        let result = self.install_steps(&app, &emitter).await;
        self.installer.store(NOBODY, Ordering::SeqCst);
        if self.cancelled.swap(false, Ordering::SeqCst) {
            // Stopped halfway: take away what came already and nothing
            // uses (the shared parts); the app itself was not installed.
            let _ = self
                .run_flatpak(
                    &app,
                    "Cancelling",
                    &[
                        "uninstall",
                        "--system",
                        "--noninteractive",
                        "-y",
                        "--unused",
                    ],
                    &emitter,
                )
                .await;
            let _ = Self::progress(&emitter, &app, -1, "Cancelled").await;
            info!(%app, by = %caller.user, "install cancelled");
            return Err(failed(CANCELLED));
        }
        result?;
        info!(%app, by = %caller.user, "app installed");
        self.record(&caller, Event::AppInstalled { app }).await;
        Ok(())
    }

    /// Stops the install that is running, if the same person started it
    /// (anyone else needs the same permission as for installing).
    async fn cancel(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> zbus::fdo::Result<()> {
        let running = self.installer.load(Ordering::SeqCst);
        if running == NOBODY {
            return Err(failed("Nothing is being installed."));
        }
        let caller = identify(conn, &header).await?;
        if caller.uid != running {
            self.check(conn, &header).await?;
        }
        self.cancelled.store(true, Ordering::SeqCst);
        let _ = tokio::process::Command::new("systemctl")
            .args(["stop", &format!("{JOB_UNIT}.service")])
            .status()
            .await;
        Ok(())
    }

    /// Removes an installed Flathub app (and runtimes nothing else uses).
    async fn remove(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        app: String,
    ) -> zbus::fdo::Result<()> {
        if !is_app_id(&app) {
            return Err(zbus::fdo::Error::InvalidArgs(format!(
                "not an app ID: {app}"
            )));
        }
        let caller = self.check(conn, &header).await?;
        let Ok(_job) = self.busy.try_lock() else {
            return Err(failed(
                "App Center is busy with another app; try again in a moment",
            ));
        };
        self.run_flatpak(
            &app,
            "Removing",
            &["uninstall", "--system", "--noninteractive", "-y", &app],
            &emitter,
        )
        .await?;
        let _ = self
            .run_flatpak(
                &app,
                "Tidying up",
                &[
                    "uninstall",
                    "--system",
                    "--noninteractive",
                    "-y",
                    "--unused",
                ],
                &emitter,
            )
            .await;
        info!(%app, by = %caller.user, "app removed");
        self.record(&caller, Event::AppRemoved { app }).await;
        Ok(())
    }

    /// Updates one app, or every app and what they use (empty `app`).
    async fn update(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        app: String,
    ) -> zbus::fdo::Result<()> {
        if !app.is_empty() && !is_app_id(&app) {
            return Err(zbus::fdo::Error::InvalidArgs(format!(
                "not an app ID: {app}"
            )));
        }
        let caller = self.check(conn, &header).await?;
        let Ok(_job) = self.busy.try_lock() else {
            return Err(failed(
                "App Center is busy with another app; try again in a moment",
            ));
        };
        let mut args = vec!["update", "--system", "--noninteractive", "-y"];
        if !app.is_empty() {
            args.push(&app);
        }
        let label = if app.is_empty() { "all" } else { app.as_str() };
        self.run_flatpak(label, "Updating", &args, &emitter).await?;
        info!(apps = %label, by = %caller.user, "apps updated");
        self.record(
            &caller,
            Event::AppsUpdated {
                apps: label.to_string(),
            },
        )
        .await;
        Ok(())
    }

    /// While a job runs: the app (or "all"), 0 to 100 (-1 when it failed,
    /// -2 while working without a known percentage),
    /// and what is happening ("Installing", "Removing", "Updating",
    /// "Done", "Failed").
    #[zbus(signal)]
    async fn progress(
        emitter: &SignalEmitter<'_>,
        app: &str,
        percent: i32,
        stage: &str,
    ) -> zbus::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_may_install() {
        assert_eq!(rule(false, true, false), Rule::Allow);
        assert_eq!(rule(false, false, false), Rule::Refuse);
        assert_eq!(rule(false, false, true), Rule::Allow);
        assert_eq!(rule(true, true, false), Rule::AskAdministrator);
        assert_eq!(rule(true, false, true), Rule::AskAdministrator);
    }

    #[test]
    fn stages_from_flatpak_lines() {
        assert_eq!(
            stage_in("Installing runtime/org.freedesktop.Platform/x86_64/24.08").as_deref(),
            Some("Downloading shared parts")
        );
        assert_eq!(
            stage_in("Installing runtime/org.luanti.luanti.Locale/x86_64/stable").as_deref(),
            Some("Downloading translations")
        );
        assert_eq!(
            stage_in("Installing app/org.luanti.luanti/x86_64/stable").as_deref(),
            Some("Downloading the app")
        );
        assert_eq!(
            stage_in("Uninstalling app/org.luanti.luanti/x86_64/stable").as_deref(),
            Some("Removing the app")
        );
        assert_eq!(stage_in("Looking for matches…"), None);
    }

    #[test]
    fn progress_from_flatpak_output() {
        assert_eq!(
            percent_in("Installing 1/2… 12%\rInstalling 1/2… 45%"),
            Some(45)
        );
        assert_eq!(percent_in("Looking for matches…\n"), None);
        assert_eq!(percent_in("Downloading 250%"), None);
    }
}
