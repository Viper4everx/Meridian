//! Remote help, the service (Milestone 13, decision D41): one session for
//! the whole computer, kept by the system part of meridian-daemon, on the
//! system bus as `org.meridian.RemoteHelp1` at `/org/meridian/RemoteHelp`.
//!
//! - **Only the management system may ask** (blueprint: connections only
//!   from verified IT staff through the management system, never from
//!   codes read over the phone). Until it exists, "the management system"
//!   is the administrator account: `sudo meridianctl remote-help request`.
//! - **Only the person at the screen may answer**: the user of the active
//!   session on the computer's seat (logind says who that is).
//! - Organization computers only.
//! - Every move goes to the audit log; finished sessions are kept in
//!   `/var/lib/meridian/remote-help.jsonl` for Settings → Security.
//!
//! The rules themselves are in the `meridian-remote` library.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use meridian_audit::Event;
use meridian_remote::{Action, By, Phase, RemoteHelp, Request, Summary};
use tokio::sync::Mutex;
use tracing::{info, warn};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedObjectPath;

use crate::caller::identify;
use crate::system::{daemon_sender, Audit};

pub const PATH: &str = "/org/meridian/RemoteHelp";

#[derive(Clone)]
pub struct RemoteService {
    audit: Audit,
    help: Arc<Mutex<RemoteHelp>>,
    history: PathBuf,
}

fn failed(e: impl std::fmt::Display) -> zbus::fdo::Error {
    zbus::fdo::Error::Failed(e.to_string())
}

fn denied(why: &str) -> zbus::fdo::Error {
    zbus::fdo::Error::AccessDenied(why.to_string())
}

fn now() -> u64 {
    // Seconds since 1970 (never negative on a working clock).
    u64::try_from(meridian_audit::time::now_secs()).unwrap_or(0)
}

/// The user of the active session on the computer's seat: the person at
/// the screen.
pub(crate) async fn person_at_screen(conn: &zbus::Connection) -> Option<u32> {
    let seat = zbus::Proxy::new(
        conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1/seat/seat0",
        "org.freedesktop.login1.Seat",
    )
    .await
    .ok()?;
    let (_, session): (String, OwnedObjectPath) = seat.get_property("ActiveSession").await.ok()?;
    let session = zbus::Proxy::new(
        conn,
        "org.freedesktop.login1",
        session,
        "org.freedesktop.login1.Session",
    )
    .await
    .ok()?;
    let (uid, _): (u32, OwnedObjectPath) = session.get_property("User").await.ok()?;
    Some(uid)
}

/// Keeps a finished session for Settings → Security.
fn keep(history: &Path, summary: &Summary) {
    use std::os::unix::fs::OpenOptionsExt;
    let result = (|| -> std::io::Result<()> {
        if let Some(dir) = history.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let line = serde_json::to_string(summary).map_err(std::io::Error::other)?;
        // Only the service itself may read the file (D90, from the
        // review); Settings gets the history by asking the service. A file
        // made by an older version is made private too.
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(history)?;
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        writeln!(f, "{line}")
    })();
    if let Err(e) = result {
        warn!("remote help history: {e}");
    }
}

/// Where the RustDesk connection (D41) will be started, paused and
/// stopped, once the IT management system exists. Today nothing leaves the
/// computer; this only notes what would happen.
fn connection_follows(phase: Phase) {
    // INTEGRATION POINT (D41): start RustDesk sharing the screen when
    // `phase.sees()`, allow its input when `phase.controls()`, stop sharing
    // otherwise.
    info!(
        sees = phase.sees(),
        controls = phase.controls(),
        "remote help: connection would follow"
    );
}

impl RemoteService {
    pub fn new(audit: Audit, state_dir: &Path) -> Self {
        Self {
            audit,
            help: Arc::new(Mutex::new(RemoteHelp::default())),
            history: state_dir.join("remote-help.jsonl"),
        }
    }

    /// Applies an action, then records, keeps and announces the result.
    async fn act(
        &self,
        action: Action,
        who: (&str, u32),
        emitter: &SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let mut help = self.help.lock().await;
        let before = help.phase();
        let (records, summary) = help.apply(action, now()).map_err(failed)?;
        let after = help.phase();
        let status = help.status(now());
        drop(help);
        self.finish(records, summary, who).await;
        if before != after {
            connection_follows(after);
        }
        Self::changed(emitter, &json(&status)).await?;
        Ok(())
    }

    async fn finish(&self, records: Vec<String>, summary: Option<Summary>, who: (&str, u32)) {
        for stage in records {
            if let Err(e) = self
                .audit
                .add(&daemon_sender(who.0, who.1), Event::RemoteHelp { stage })
                .await
            {
                warn!("remote help audit: {e}");
            }
        }
        if let Some(s) = summary {
            keep(&self.history, &s);
        }
    }

    /// For the management system only (today: the administrator account).
    async fn check_management(
        &self,
        header: &Header<'_>,
        conn: &zbus::Connection,
    ) -> zbus::fdo::Result<crate::caller::Caller> {
        let caller = identify(conn, header).await?;
        if caller.uid != 0 {
            return Err(denied(
                "only the IT management system can start remote help",
            ));
        }
        if !self.audit.is_organization().await {
            return Err(denied(
                "remote help exists only on computers connected to an organization",
            ));
        }
        Ok(caller)
    }

    /// For the person at the screen only.
    async fn check_person(
        &self,
        header: &Header<'_>,
        conn: &zbus::Connection,
    ) -> zbus::fdo::Result<crate::caller::Caller> {
        let caller = identify(conn, header).await?;
        match person_at_screen(conn).await {
            Some(uid) if uid == caller.uid => Ok(caller),
            _ => Err(denied(
                "only the person at the screen can answer remote help",
            )),
        }
    }
}

fn json(status: &meridian_remote::Status) -> String {
    serde_json::to_string(status).unwrap_or_default()
}

#[zbus::interface(name = "org.meridian.RemoteHelp1")]
impl RemoteService {
    /// The management system: IT asks to see the screen. (Four of the
    /// arguments are filled in by D-Bus itself: who is calling, the
    /// connection, and where to announce the change.)
    #[allow(clippy::too_many_arguments)]
    async fn request(
        &self,
        staff: String,
        team: String,
        ticket: String,
        problem: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let caller = self.check_management(&header, conn).await?;
        let request = Request {
            staff,
            team,
            ticket,
            problem,
        };
        self.act(
            Action::RequestView(request),
            (&caller.user, caller.uid),
            &emitter,
        )
        .await
    }

    /// The management system: IT asks to control (while viewing).
    async fn request_control(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let caller = self.check_management(&header, conn).await?;
        self.act(Action::RequestControl, (&caller.user, caller.uid), &emitter)
            .await
    }

    /// The management system: IT ends the session (or withdraws a request).
    async fn end_by_it(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let caller = self.check_management(&header, conn).await?;
        self.act(Action::End(By::It), (&caller.user, caller.uid), &emitter)
            .await
    }

    /// The person at the screen: "allow", "decline", "pause",
    /// "resume" or "end".
    async fn answer(
        &self,
        what: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let caller = self.check_person(&header, conn).await?;
        let action = match what.as_str() {
            "allow" => Action::Allow,
            "decline" => Action::Decline,
            "pause" => Action::Pause,
            "resume" => Action::Resume,
            "end" => Action::End(By::You),
            other => {
                return Err(zbus::fdo::Error::InvalidArgs(format!(
                    "unknown answer {other}"
                )))
            }
        };
        self.act(action, (&caller.user, caller.uid), &emitter).await
    }

    /// The person at the screen closed the summary.
    async fn close_summary(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        self.check_person(&header, conn).await?;
        let mut help = self.help.lock().await;
        help.close_summary();
        let status = help.status(now());
        drop(help);
        Self::changed(&emitter, &json(&status)).await?;
        Ok(())
    }

    /// The session as JSON (`meridian_remote::Status`). Anyone may ask: it
    /// holds no secrets, and the desktop needs it to draw the pill.
    async fn status(&self) -> String {
        json(&self.help.lock().await.status(now()))
    }

    /// Finished sessions, newest first, as JSON lines (Settings →
    /// Security).
    async fn history(&self) -> zbus::fdo::Result<Vec<String>> {
        let text = std::fs::read_to_string(&self.history).unwrap_or_default();
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        lines.reverse();
        lines.truncate(50);
        Ok(lines)
    }

    /// Sent after every change, and every second during a session (the
    /// countdown and the timer).
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>, status: &str) -> zbus::Result<()>;
}

/// Every second: unanswered questions decline themselves after 60 seconds,
/// and the screens get the countdown and timer.
pub async fn tick_forever(connection: zbus::Connection) {
    let iface = match connection
        .object_server()
        .interface::<_, RemoteService>(PATH)
        .await
    {
        Ok(i) => i,
        Err(e) => {
            warn!("remote help ticker: {e}");
            return;
        }
    };
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let service = iface.get().await.clone();
        let mut help = service.help.lock().await;
        if help.phase() == Phase::Idle {
            continue;
        }
        let before = help.phase();
        let (records, summary) = help.tick(now());
        let after = help.phase();
        let status = help.status(now());
        drop(help);
        service.finish(records, summary, ("root", 0)).await;
        if before != after {
            connection_follows(after);
        }
        if let Err(e) = RemoteService::changed(iface.signal_emitter(), &json(&status)).await {
            warn!("remote help signal: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn summary() -> Summary {
        Summary {
            request: meridian_remote::Request {
                staff: "Sam Patel".into(),
                team: "IT Service Desk".into(),
                ticket: "T-1".into(),
                problem: "Printer".into(),
            },
            outcome: meridian_remote::Outcome::Declined,
            asked: 1,
            ended: 2,
            viewed: 0,
            controlled: 0,
            paused: 0,
            ended_by: None,
        }
    }

    #[test]
    fn the_history_is_private_even_if_it_was_not() {
        let dir = std::env::temp_dir().join(format!("meridian-remote-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let history = dir.join("remote-help.jsonl");
        // A file from before, readable by everyone.
        std::fs::create_dir_all(&dir).unwrap_or_default();
        std::fs::write(&history, "").unwrap_or_default();
        std::fs::set_permissions(&history, std::fs::Permissions::from_mode(0o644))
            .unwrap_or_default();
        keep(&history, &summary());
        let mode = std::fs::metadata(&history)
            .map(|m| m.permissions().mode() & 0o777)
            .unwrap_or(0);
        let text = std::fs::read_to_string(&history).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(mode, 0o600);
        assert!(text.contains("Sam Patel"));
    }
}
