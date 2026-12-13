//! `meridian-daemon system`: the audit log and the computer's purpose.
//!
//! Runs as root, from boot. Other programs send events over the system bus;
//! on an organization computer each one is added to the log and sent on to
//! the central log server. On a personal computer events are dropped
//! without being stored (decision D15).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use meridian_audit::{Event, Integrity, Record, Sender, Store};
use meridian_config::settings::{Layers, SettingsDirs};
use meridian_config::{read_purpose, write_purpose, Purpose, PurposeNote};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Mutex, Notify};
use tracing::{info, warn};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;

use crate::caller::{
    authorize, identify, ACTION_CHANGE_PURPOSE, ACTION_MANAGE_AUDITORS, ACTION_READ_LOG,
};

/// The group IT puts auditors in (decision D32).
pub const AUDITORS_GROUP: &str = "meridian-auditors";
/// IT's administrator accounts (Milestone 16): on organization computers
/// only they are administrators (password prompts and `sudo`).
pub const IT_GROUP: &str = "meridian-it";
/// Making an account one of IT's administrators.
const ACTION_MANAGE_IT: &str = "org.meridian.it.manage";

/// Whether `user` looks like an account name (and can't be read as an
/// option by the account tools).
pub fn is_account_name(user: &str) -> bool {
    !user.is_empty()
        && user.len() <= 32
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !user.starts_with('-')
}

/// How often the forwarder retries an unreachable server.
const RETRY: Duration = Duration::from_secs(30);
/// How long to wait for the server's answer to one record.
const ANSWER_WAIT: Duration = Duration::from_secs(10);
/// The most records `Recent` returns at once.
const MAX_RECENT: u32 = 10_000;

/// Where things live; the installed locations, changeable for tests.
#[derive(Debug, Clone)]
pub struct Paths {
    pub purpose_file: PathBuf,
    pub audit_dir: PathBuf,
    pub settings: SettingsDirs,
    /// The service's own folder (/var/lib/meridian).
    pub state_dir: PathBuf,
}

impl Paths {
    pub fn installed() -> Self {
        Self {
            purpose_file: PathBuf::from(meridian_config::PURPOSE_FILE),
            audit_dir: PathBuf::from(meridian_audit::AUDIT_DIR),
            settings: SettingsDirs::installed(false),
            state_dir: PathBuf::from("/var/lib/meridian"),
        }
    }
}

/// The audit settings, from `[audit]` in the settings files.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditSettings {
    pub server: String,
    /// The authority that signed the server's certificate (PEM file);
    /// empty: the computer's trusted authorities.
    pub ca_file: String,
    pub retention_days: u32,
}

impl AuditSettings {
    fn load(paths: &Paths, purpose: Purpose) -> Self {
        let layers = Layers::load(&paths.settings, purpose);
        for problem in &layers.problems {
            warn!(path = %problem.path.display(), "settings file: {}", problem.problem);
        }
        let server = layers
            .get("audit", "server")
            .and_then(|e| e.value.as_str().map(String::from))
            .unwrap_or_else(|| "127.0.0.1:5140".to_string());
        let retention_days = layers
            .get("audit", "retention_days")
            .and_then(|e| e.value.as_integer())
            .and_then(|d| u32::try_from(d).ok())
            .unwrap_or(1825);
        let ca_file = layers
            .get("audit", "ca_file")
            .and_then(|e| e.value.as_str().map(String::from))
            .unwrap_or_default();
        Self {
            server,
            ca_file,
            retention_days,
        }
    }
}

/// Everything the service keeps, behind one lock.
#[derive(Debug)]
struct State {
    purpose: Purpose,
    /// Open on organization computers.
    store: Option<Store>,
    settings: AuditSettings,
}

impl State {
    /// Are there records the central server has not confirmed yet?
    fn has_unsent(&self) -> bool {
        self.store
            .as_ref()
            .is_some_and(|s| s.forwarded().map_or(true, |f| f < s.last_seq()))
    }
}

/// The D-Bus object.
#[derive(Debug, Clone)]
pub struct Audit {
    state: Arc<Mutex<State>>,
    paths: Paths,
    /// Wakes the forwarder when a record was added.
    added: Arc<Notify>,
    /// Tells open Audit Log windows a record was added (the `RecordAdded`
    /// signal, D100), so they don't check every few seconds.
    news: Arc<tokio::sync::watch::Sender<()>>,
    /// Audit Log windows an auditor unlocked (their D-Bus connection
    /// names). Each is forgotten when the window closes.
    viewers: Arc<Mutex<std::collections::HashSet<String>>>,
    /// People who unlocked Appearance Studio with the administrator
    /// password, and when (it relocks after `APPEARANCE_UNLOCK`).
    appearance_unlocked: Arc<Mutex<std::collections::HashMap<u32, std::time::Instant>>>,
}

/// How long Appearance Studio stays unlocked without the Lock button.
const APPEARANCE_UNLOCK: Duration = Duration::from_secs(30 * 60);

/// The daemon's own identity in records it writes itself.
pub(crate) fn daemon_sender(caller_user: &str, uid: u32) -> Sender {
    Sender {
        user: caller_user.to_string(),
        uid,
        source: "meridian-daemon".to_string(),
    }
}

fn failed(e: impl std::fmt::Display) -> zbus::fdo::Error {
    zbus::fdo::Error::Failed(e.to_string())
}

impl Audit {
    /// Reads the purpose and opens the log if needed.
    pub fn start(paths: Paths) -> Self {
        let (purpose, note) = read_purpose(&paths.purpose_file);
        match note {
            PurposeNote::Read => info!(%purpose, "computer purpose"),
            PurposeNote::NoFile => info!("no purpose file: personal computer"),
            PurposeNote::Unreadable(why) => {
                warn!("purpose file unreadable ({why}); treating as personal")
            }
        }
        let settings = AuditSettings::load(&paths, purpose);
        // Organization computers always open the log. A personal computer opens
        // an existing one (from when it was an organization computer) so any
        // records the server has not confirmed are still sent; it never
        // creates one or adds to it.
        let store = if purpose.is_organization() || paths.audit_dir.exists() {
            open_store(&paths)
        } else {
            None
        };
        Self {
            state: Arc::new(Mutex::new(State {
                purpose,
                store,
                settings,
            })),
            paths,
            added: Arc::new(Notify::new()),
            news: Arc::new(tokio::sync::watch::channel(()).0),
            viewers: Arc::new(Mutex::new(std::collections::HashSet::new())),
            appearance_unlocked: Arc::new(Mutex::new(std::collections::HashMap::new())),
        }
    }

    /// Is this connection an unlocked Audit Log window?
    async fn is_viewer(&self, bus_name: &str) -> bool {
        self.viewers.lock().await.contains(bus_name)
    }

    /// Forgets unlocked windows once they close (their connection goes).
    pub async fn forget_closed_viewers(self, conn: zbus::Connection) {
        use futures_util::StreamExt;
        let Ok(dbus) = zbus::fdo::DBusProxy::new(&conn).await else {
            return;
        };
        let Ok(mut changes) = dbus.receive_name_owner_changed().await else {
            return;
        };
        while let Some(change) = changes.next().await {
            if let Ok(args) = change.args() {
                if args.new_owner().is_none() {
                    self.viewers.lock().await.remove(args.name().as_str());
                }
            }
        }
    }

    /// Adds an event (organization computers only). Returns the record, or
    /// `None` if nothing was stored because the computer is personal.
    pub(crate) async fn add(
        &self,
        sender: &Sender,
        event: Event,
    ) -> zbus::fdo::Result<Option<Record>> {
        let event = event.redacted();
        event
            .validate()
            .map_err(|e| zbus::fdo::Error::InvalidArgs(e.to_string()))?;
        let mut state = self.state.lock().await;
        if !state.purpose.is_organization() {
            return Ok(None);
        }
        let store = state
            .store
            .as_mut()
            .ok_or_else(|| failed("the audit log could not be opened; see the system journal"))?;
        let record = store
            .append(sender, event, meridian_audit::time::now_secs())
            .map_err(failed)?;
        drop(state);
        self.added.notify_one();
        self.news.send_replace(());
        Ok(Some(record))
    }

    /// Whether this computer belongs to an organization (remote help
    /// exists only then).
    pub(crate) async fn is_organization(&self) -> bool {
        self.state.lock().await.purpose.is_organization()
    }

    /// Sends records to the central server, forever. Started once.
    pub async fn forward_forever(self) {
        loop {
            let (server, ca_file, unsent) = {
                let state = self.state.lock().await;
                (
                    state.settings.server.clone(),
                    state.settings.ca_file.clone(),
                    state.has_unsent(),
                )
            };
            // Keep sending while there are records the server has not
            // confirmed, also after the computer became personal (the
            // record saying so must reach the server too).
            if !unsent {
                // Wait until something changes (a purpose change notifies).
                self.added.notified().await;
                continue;
            }
            match self.forward_once(&server, &ca_file).await {
                Ok(()) => {}
                Err(err) => {
                    warn!(%server, "central log server: {err}; retrying in {}s", RETRY.as_secs());
                    tokio::time::sleep(RETRY).await;
                }
            }
        }
    }

    /// One encrypted connection (Syslog over TLS, D72): sends everything
    /// not sent yet, then each new record as it comes. A record counts as
    /// sent once the encrypted connection took it (the standard has no
    /// receipts). Returns on any error.
    async fn forward_once(&self, server: &str, ca_file: &str) -> anyhow::Result<()> {
        let tcp =
            tokio::time::timeout(ANSWER_WAIT, tokio::net::TcpStream::connect(server)).await??;
        let connector = crate::tls::connector(ca_file)?;
        let name = crate::tls::server_name(server)?;
        let mut stream = tokio::time::timeout(ANSWER_WAIT, connector.connect(name, tcp)).await??;
        let hostname = crate::tls::hostname();
        info!(%server, "connected to the central log server (encrypted)");
        loop {
            let pending = {
                let state = self.state.lock().await;
                let Some(store) = state.store.as_ref() else {
                    return Ok(());
                };
                store.records_after(store.forwarded()?)?
            };
            for record in pending {
                let message = meridian_audit::syslog::message(&record, &hostname);
                let framed = meridian_audit::syslog::frame(&message);
                tokio::time::timeout(ANSWER_WAIT, async {
                    stream.write_all(framed.as_bytes()).await?;
                    stream.flush().await
                })
                .await??;
                let state = self.state.lock().await;
                if let Some(store) = state.store.as_ref() {
                    store.set_forwarded(record.seq)?;
                }
            }
            // Wait for the next record (or check again now and then, so a
            // dropped connection is noticed: an empty write fails then).
            let _ = tokio::time::timeout(RETRY, self.added.notified()).await;
            stream.flush().await?;
            let state = self.state.lock().await;
            if !state.purpose.is_organization() && !state.has_unsent() {
                let _ = stream.shutdown().await;
                return Ok(());
            }
        }
    }

    /// Notices IT changing the protection of Terminal or Appearance Studio
    /// (policy files are edited by IT, not through this service) and
    /// records each change. Checks at start and every 30 seconds.
    pub async fn watch_protection(self) {
        let file = self.paths.state_dir.join("protected-apps.toml");
        loop {
            let purpose = self.state.lock().await.purpose;
            let layers = Layers::load(&self.paths.settings, purpose);
            let now = meridian_config::protected::snapshot(&layers, purpose);
            let before = std::fs::read_to_string(&file)
                .map(|t| meridian_config::protected::parse_snapshot(&t))
                .unwrap_or_default();
            for (app, from, to) in meridian_config::protected::changes(&before, &now) {
                let sender = Sender {
                    user: "root".into(),
                    uid: 0,
                    source: "meridian-daemon".into(),
                };
                let event = Event::SettingChanged {
                    section: "protected_apps".into(),
                    key: app,
                    from,
                    to,
                };
                if let Err(err) = self.add(&sender, event).await {
                    warn!("protection change not recorded: {err}");
                }
            }
            if now != before {
                let text = meridian_config::protected::snapshot_text(&now);
                if let Err(err) = std::fs::write(&file, text) {
                    warn!("cannot keep the protection settings: {err}");
                }
            }
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    }

    /// Removes records older than the retention time, once a day.
    pub async fn prune_daily(self) {
        loop {
            {
                let state = self.state.lock().await;
                if let Some(store) = state.store.as_ref() {
                    match store.prune(
                        state.settings.retention_days,
                        meridian_audit::time::now_secs(),
                    ) {
                        Ok(removed) if !removed.is_empty() => {
                            info!(
                                files = removed.len(),
                                "removed audit records past the retention time"
                            )
                        }
                        Ok(_) => {}
                        Err(err) => warn!("retention: {err}"),
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(24 * 3600)).await;
        }
    }
}

/// Runs an account command (groupadd, gpasswd) as a separate systemd job,
/// outside this service's sandbox, and waits for it. True if it worked.
async fn outside_sandbox(command: &[&str]) -> std::io::Result<bool> {
    let status = tokio::process::Command::new("systemd-run")
        .args([
            "--wait",
            "--quiet",
            "--collect",
            "--service-type=oneshot",
            "--",
        ])
        .args(command)
        .status()
        .await?;
    Ok(status.success())
}

/// The polkit action for connecting network drives.
const ACTION_CONNECT_DRIVE: &str = "org.meridian.drives.connect";
/// Settings → Account: your own name and password (your own password).
const ACTION_ACCOUNT_CHANGE: &str = "org.meridian.account.change";
/// Settings → Account → People on this computer: adding a person (D74).
const ACTION_ACCOUNTS: &str = "org.meridian.accounts.manage";

/// The folder a person's drive is connected at, made if needed: the
/// person's own folder is theirs alone (0700).
fn drive_dir(uid: u32, name: &str) -> zbus::fdo::Result<std::path::PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let mine = std::path::Path::new(meridian_config::drives::MOUNT_ROOT).join(uid.to_string());
    std::fs::create_dir_all(&mine).map_err(failed)?;
    std::os::unix::fs::chown(&mine, Some(uid), Some(primary_gid(uid))).map_err(failed)?;
    std::fs::set_permissions(&mine, std::fs::Permissions::from_mode(0o700)).map_err(failed)?;
    let dir = mine.join(name);
    std::fs::create_dir_all(&dir).map_err(failed)?;
    std::os::unix::fs::chown(&dir, Some(uid), Some(primary_gid(uid))).map_err(failed)?;
    Ok(dir)
}

/// A person's main group, from /etc/passwd (their user id if unknown).
fn primary_gid(uid: u32) -> u32 {
    std::fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let f: Vec<&str> = line.split(':').collect();
                (f.get(2)?.parse::<u32>().ok()? == uid).then(|| f.get(3)?.parse().ok())?
            })
        })
        .unwrap_or(uid)
}

/// Whether something is mounted exactly at `dir`.
fn is_mounted(dir: &std::path::Path) -> bool {
    let want = dir.to_string_lossy();
    std::fs::read_to_string("/proc/self/mounts")
        .map(|m| {
            m.lines().any(|l| {
                // Spaces in mount points are written as \040.
                l.split(' ')
                    .nth(1)
                    .is_some_and(|p| p.replace("\\040", " ") == want)
            })
        })
        .unwrap_or(false)
}

/// Writes a secret to a new private file in the service's runtime folder.
fn write_secret(text: &str) -> zbus::fdo::Result<std::path::PathBuf> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let nonce: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ u64::from(std::process::id());
    let path = std::path::PathBuf::from(format!("/run/meridian/drive-{nonce:x}.secret"));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(failed)?;
    f.write_all(text.as_bytes()).map_err(failed)?;
    Ok(path)
}

/// Runs mount or umount as a separate job outside this service's sandbox
/// (as group changes are), with a time limit for drives that don't answer.
async fn mount_job(command: &[&str]) -> std::io::Result<bool> {
    let status = tokio::process::Command::new("systemd-run")
        .args([
            "--wait",
            "--quiet",
            "--collect",
            "--service-type=oneshot",
            "--property=TimeoutStartSec=40",
            "--",
        ])
        .args(command)
        .status()
        .await?;
    Ok(status.success())
}

/// The members of a group, from /etc/group.
pub fn group_members(group: &str) -> Vec<String> {
    std::fs::read_to_string("/etc/group")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let mut fields = line.split(':');
                (fields.next()? == group).then(|| {
                    fields
                        .nth(2)
                        .unwrap_or("")
                        .split(',')
                        .filter(|n| !n.is_empty())
                        .map(String::from)
                        .collect()
                })
            })
        })
        .unwrap_or_default()
}

fn open_store(paths: &Paths) -> Option<Store> {
    match Store::open(&paths.audit_dir) {
        Ok(store) => {
            info!(records = store.last_seq(), "audit log open");
            Some(store)
        }
        Err(err) => {
            warn!("cannot open the audit log: {err}");
            None
        }
    }
}

#[derive(serde::Serialize)]
struct Status {
    purpose: Purpose,
    records: u64,
    server: String,
    waiting_for_server: u64,
    retention_days: u32,
}

#[derive(serde::Serialize)]
struct RecentRecord<'a> {
    #[serde(flatten)]
    record: &'a Record,
    category: meridian_audit::Category,
    description: String,
}

/// Sends `RecordAdded` after records are added (a burst gives one).
async fn announce_records(conn: zbus::Connection, mut news: tokio::sync::watch::Receiver<()>) {
    while news.changed().await.is_ok() {
        if let Ok(iface) = conn
            .object_server()
            .interface::<_, Audit>(meridian_audit::client::AUDIT_PATH)
            .await
        {
            let _ = Audit::record_added(iface.signal_emitter()).await;
        }
    }
}

#[zbus::interface(name = "org.meridian.Audit1")]
impl Audit {
    /// A record was added: open Audit Log windows ask for the new count.
    /// It says nothing about the record itself.
    #[zbus(signal)]
    async fn record_added(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    /// Records one event (JSON, see `meridian_audit::Event`).
    async fn record(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        event: String,
    ) -> zbus::fdo::Result<()> {
        let event =
            Event::from_json(&event).map_err(|e| zbus::fdo::Error::InvalidArgs(e.to_string()))?;
        // Changing the purpose and reading the log are recorded by the
        // daemon itself; nobody may send those events.
        if matches!(
            event,
            Event::PurposeChanged { .. }
                | Event::LogViewed
                | Event::IntegrityChecked { .. }
                | Event::SignInReported { .. }
        ) {
            return Err(zbus::fdo::Error::AccessDenied(
                "only the audit service records this kind of event".into(),
            ));
        }
        let caller = identify(conn, &header).await?;
        if matches!(event, Event::SignedIn) {
            keep_sign_in(&self.paths.state_dir.join(SIGN_INS_FILE), &caller.user);
        }
        let sender = Sender {
            user: caller.user,
            uid: caller.uid,
            source: caller.program,
        };
        self.add(&sender, event).await.map(|_| ())
    }

    /// "personal" or "organization".
    #[zbus(property)]
    async fn purpose(&self) -> String {
        self.state.lock().await.purpose.to_string()
    }

    /// Changes the computer's purpose (administrator password).
    async fn set_purpose(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        purpose: String,
    ) -> zbus::fdo::Result<()> {
        let to: Purpose = purpose.parse().map_err(|e: meridian_config::BadPurpose| {
            zbus::fdo::Error::InvalidArgs(e.to_string())
        })?;
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_CHANGE_PURPOSE).await?;
        self.apply_purpose(&caller, to, &emitter).await
    }

    /// Settings → Account → Work or school → Connect (Milestone 14):
    /// the organization's address and the administrator password; the
    /// computer becomes an organization computer (made-up organization
    /// until a real management system exists, D42).
    async fn connect_organization(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        address: String,
    ) -> zbus::fdo::Result<()> {
        let address = meridian_config::organization::check_address(&address)
            .map_err(|e| zbus::fdo::Error::InvalidArgs(e.to_string()))?;
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_CHANGE_PURPOSE).await?;
        meridian_config::organization::write(
            std::path::Path::new(meridian_config::organization::ORGANIZATION_FILE),
            &address,
        )
        .map_err(failed)?;
        info!(%address, by = %caller.user, "connected to an organization");
        self.apply_purpose(&caller, Purpose::Organization, &emitter)
            .await
    }

    /// Work or school → Disconnect (administrator password).
    async fn disconnect_organization(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_CHANGE_PURPOSE).await?;
        self.apply_purpose(&caller, Purpose::Personal, &emitter)
            .await?;
        meridian_config::organization::forget(std::path::Path::new(
            meridian_config::organization::ORGANIZATION_FILE,
        ))
        .map_err(failed)
    }

    /// Settings → Security: your own recent sign-ins, newest first, as
    /// seconds since 1970 (kept on every computer, the last 100 in all).
    async fn sign_ins(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> zbus::fdo::Result<Vec<i64>> {
        let caller = identify(conn, &header).await?;
        let text =
            std::fs::read_to_string(self.paths.state_dir.join(SIGN_INS_FILE)).unwrap_or_default();
        Ok(own_sign_ins(&text, &caller.user, 10))
    }

    /// Settings → Security → Report to IT (organization computers): the
    /// person says a sign-in was not them. Recorded for IT.
    async fn report_sign_in(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        when: String,
    ) -> zbus::fdo::Result<()> {
        let caller = identify(conn, &header).await?;
        if !self.is_organization().await {
            return Err(zbus::fdo::Error::AccessDenied(
                "only organization computers report to IT".into(),
            ));
        }
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::SignInReported { when },
        )
        .await?;
        Ok(())
    }

    /// The connected organization's address ("" on personal computers).
    async fn organization(&self) -> String {
        if !self.state.lock().await.purpose.is_organization() {
            return String::new();
        }
        meridian_config::organization::read(std::path::Path::new(
            meridian_config::organization::ORGANIZATION_FILE,
        ))
        .unwrap_or_default()
    }

    /// Settings → Account: your name as others see it. Your own password
    /// is asked (polkit `auth_self`).
    async fn set_real_name(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        name: String,
    ) -> zbus::fdo::Result<()> {
        let name = check_real_name(&name).map_err(zbus::fdo::Error::InvalidArgs)?;
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_ACCOUNT_CHANGE).await?;
        let ok = outside_sandbox(&["usermod", "-c", &name, &caller.user])
            .await
            .map_err(failed)?;
        if !ok {
            return Err(failed("your name could not be changed"));
        }
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::SettingChanged {
                section: "account".into(),
                key: "name".into(),
                from: String::new(),
                to: name,
            },
        )
        .await?;
        Ok(())
    }

    /// Settings → Account → People on this computer (D74): everyone's
    /// account name, name, and whether they are an administrator.
    async fn people(&self) -> Vec<(String, String, bool)> {
        let read = |p| std::fs::read_to_string(p).unwrap_or_default();
        crate::people::people_in(&read("/etc/passwd"), &read("/etc/group"))
    }

    /// Adds a person (D74): personal computers only, with the
    /// administrator password; recorded. The password is never logged.
    async fn add_person(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        name: String,
        user: String,
        password: String,
        admin: bool,
    ) -> zbus::fdo::Result<()> {
        let caller = identify(conn, &header).await?;
        if self.is_organization().await {
            return Err(zbus::fdo::Error::AccessDenied(
                "Your organization manages the accounts on this computer.".into(),
            ));
        }
        if std::fs::read_to_string("/proc/cmdline")
            .is_ok_and(|c| c.split_whitespace().any(|w| w == "boot=live"))
        {
            return Err(zbus::fdo::Error::AccessDenied(
                "Install Amana first: nothing is kept in Try Amana.".into(),
            ));
        }
        let name = check_real_name(&name).map_err(zbus::fdo::Error::InvalidArgs)?;
        check_password(&password).map_err(zbus::fdo::Error::InvalidArgs)?;
        let read = |p| std::fs::read_to_string(p).unwrap_or_default();
        let (passwd, group) = (read("/etc/passwd"), read("/etc/group"));
        crate::people::check_account_name(&user, &passwd, &group)
            .map_err(zbus::fdo::Error::InvalidArgs)?;
        authorize(conn, &caller, ACTION_ACCOUNTS).await?;
        let groups = crate::people::groups_for(admin, &group).join(",");
        let mut add = vec!["useradd", "-m", "-U", "-s", "/bin/bash", "-c", &name];
        if !groups.is_empty() {
            add.extend(["-G", &groups]);
        }
        add.push(&user);
        if !outside_sandbox(&add).await.map_err(failed)? {
            return Err(failed("the account could not be made"));
        }
        if !change_password(&user, &password).await.map_err(failed)? {
            let _ = outside_sandbox(&["userdel", "-r", &user]).await;
            return Err(failed("the password could not be set"));
        }
        info!(by = %caller.user, %user, admin, "person added");
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::SettingChanged {
                section: "accounts".into(),
                key: "added".into(),
                from: String::new(),
                to: if admin {
                    format!("{user} (administrator)")
                } else {
                    user.clone()
                },
            },
        )
        .await?;
        Ok(())
    }

    /// Settings → Account: a new password. The current one is asked first
    /// (polkit `auth_self`); the new one is never logged.
    async fn set_password(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        password: String,
    ) -> zbus::fdo::Result<()> {
        check_password(&password).map_err(zbus::fdo::Error::InvalidArgs)?;
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_ACCOUNT_CHANGE).await?;
        if !change_password(&caller.user, &password)
            .await
            .map_err(failed)?
        {
            return Err(failed("the password could not be changed"));
        }
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::SettingChanged {
                section: "account".into(),
                key: "password".into(),
                from: String::new(),
                to: "changed".into(),
            },
        )
        .await?;
        Ok(())
    }

    /// The newest records as JSON, newest first (administrator password).
    async fn recent(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        count: u32,
    ) -> zbus::fdo::Result<String> {
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_READ_LOG).await?;
        // Viewing the log is itself recorded, before the records are read,
        // so it is part of what the viewer sees.
        self.add(&daemon_sender(&caller.user, caller.uid), Event::LogViewed)
            .await?;
        let state = self.state.lock().await;
        let Some(store) = state.store.as_ref() else {
            return Ok("[]".to_string());
        };
        let records = store
            .recent(count.min(MAX_RECENT) as usize)
            .map_err(failed)?;
        let shown: Vec<RecentRecord<'_>> = records
            .iter()
            .map(|record| RecentRecord {
                record,
                category: record.event.category(),
                description: record.event.describe(),
            })
            .collect();
        serde_json::to_string(&shown).map_err(failed)
    }

    /// Checks the chain (administrator password). Returns the result as
    /// JSON and records that the check was made.
    async fn verify(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> zbus::fdo::Result<String> {
        let caller = identify(conn, &header).await?;
        // An unlocked Audit Log window does not ask again.
        if !self.is_viewer(&caller.bus_name).await {
            authorize(conn, &caller, ACTION_READ_LOG).await?;
        }
        let integrity = {
            let state = self.state.lock().await;
            match state.store.as_ref() {
                Some(store) => store.verify().map_err(failed)?,
                None => Integrity::Intact { records: 0 },
            }
        };
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::IntegrityChecked {
                result: integrity.describe(),
            },
        )
        .await?;
        serde_json::to_string(&integrity).map_err(failed)
    }

    /// The Audit Log app opens: an auditor's password (polkit asks for one
    /// of the auditors, decision D32). Opening is recorded before anything
    /// is shown. The window stays unlocked until it closes.
    async fn open(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> zbus::fdo::Result<()> {
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_READ_LOG).await?;
        self.add(&daemon_sender(&caller.user, caller.uid), Event::LogViewed)
            .await?;
        self.viewers.lock().await.insert(caller.bus_name);
        Ok(())
    }

    /// Records for an unlocked window, newest first, as JSON: the newest
    /// `max` when `after` is 0, otherwise those after record `after`.
    async fn records(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        after: u64,
        max: u32,
    ) -> zbus::fdo::Result<String> {
        let caller = identify(conn, &header).await?;
        if !self.is_viewer(&caller.bus_name).await {
            return Err(zbus::fdo::Error::AccessDenied(
                "unlock the audit log first".into(),
            ));
        }
        let state = self.state.lock().await;
        let Some(store) = state.store.as_ref() else {
            return Ok("[]".to_string());
        };
        let mut records = if after == 0 {
            store.recent(max.min(MAX_RECENT) as usize).map_err(failed)?
        } else {
            let mut newer = store.records_after(after).map_err(failed)?;
            newer.reverse();
            newer.truncate(max.min(MAX_RECENT) as usize);
            newer
        };
        records.sort_by_key(|r| std::cmp::Reverse(r.seq));
        serde_json::to_string(&records).map_err(failed)
    }

    /// The whole log as CSV for an unlocked window, which saves it as
    /// `file` in Downloads. The export is recorded.
    async fn export_csv(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        file: String,
    ) -> zbus::fdo::Result<String> {
        let caller = identify(conn, &header).await?;
        if !self.is_viewer(&caller.bus_name).await {
            return Err(zbus::fdo::Error::AccessDenied(
                "unlock the audit log first".into(),
            ));
        }
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::LogExported { file },
        )
        .await?;
        let state = self.state.lock().await;
        let Some(store) = state.store.as_ref() else {
            return Ok(meridian_audit::table::to_csv(&[]));
        };
        let all = store.records_after(0).map_err(failed)?;
        Ok(meridian_audit::table::to_csv(&all))
    }

    /// A protected app is about to open (Terminal, Appearance Studio,
    /// decision D32 / blueprint 7.2-7.3). Refused when IT hides the app;
    /// asks for the administrator password when IT protects it. Answers
    /// whether a password was asked. Terminal sessions are recorded either
    /// way, with that answer.
    async fn authorize_app(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        app: String,
    ) -> zbus::fdo::Result<bool> {
        use meridian_config::protected::{access, Access, ProtectedApp};
        let which = ProtectedApp::parse(&app)
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("not a protected app: {app}")))?;
        let caller = identify(conn, &header).await?;
        let purpose = self.state.lock().await.purpose;
        let layers = Layers::load(&self.paths.settings, purpose);
        let password = match access(&layers, purpose, which) {
            Access::Hidden => {
                return Err(zbus::fdo::Error::AccessDenied(
                    "your organization has turned this app off".into(),
                ))
            }
            Access::Password => {
                authorize(conn, &caller, which.polkit_action()).await?;
                if which == ProtectedApp::AppearanceStudio {
                    self.appearance_unlocked
                        .lock()
                        .await
                        .insert(caller.uid, std::time::Instant::now());
                }
                true
            }
            Access::Open => false,
        };
        if which == ProtectedApp::Terminal {
            let sender = Sender {
                user: caller.user.clone(),
                uid: caller.uid,
                source: caller.program.clone(),
            };
            self.add(
                &sender,
                Event::TerminalOpened {
                    password_required: password,
                },
            )
            .await?;
        }
        Ok(password)
    }

    /// May the caller change the look now? "open", "unlocked" (password
    /// given in the last 30 minutes), "locked" or "hidden". The settings
    /// service asks before saving an appearance change.
    async fn appearance_access(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> zbus::fdo::Result<String> {
        use meridian_config::protected::{access, Access, ProtectedApp};
        let caller = identify(conn, &header).await?;
        let purpose = self.state.lock().await.purpose;
        let layers = Layers::load(&self.paths.settings, purpose);
        Ok(
            match access(&layers, purpose, ProtectedApp::AppearanceStudio) {
                Access::Open => "open",
                Access::Hidden => "hidden",
                Access::Password => {
                    let unlocked = self
                        .appearance_unlocked
                        .lock()
                        .await
                        .get(&caller.uid)
                        .is_some_and(|t| t.elapsed() < APPEARANCE_UNLOCK);
                    if unlocked {
                        "unlocked"
                    } else {
                        "locked"
                    }
                }
            }
            .to_string(),
        )
    }

    /// Appearance Studio's Lock button.
    async fn lock_appearance(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> zbus::fdo::Result<()> {
        let caller = identify(conn, &header).await?;
        self.appearance_unlocked.lock().await.remove(&caller.uid);
        Ok(())
    }

    /// How each protected app may open now: {"terminal": "password", ...}.
    /// Anyone may ask (the drawer hides hidden apps).
    async fn protected_apps(&self) -> std::collections::BTreeMap<String, String> {
        let purpose = self.state.lock().await.purpose;
        let layers = Layers::load(&self.paths.settings, purpose);
        meridian_config::protected::snapshot(&layers, purpose)
    }

    /// Connects a network drive for the caller (Nexus's Shared Drives,
    /// decision D35) and answers where it is. Only the person signed in at
    /// the computer may (polkit). The password is handed to the mount in a
    /// private file that is deleted at once, and is never logged.
    async fn connect_drive(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        address: String,
        user: String,
        password: String,
    ) -> zbus::fdo::Result<String> {
        use meridian_config::drives;
        let share = drives::parse(&address)
            .map_err(|why| zbus::fdo::Error::InvalidArgs(why.to_string()))?;
        if !drives::user_ok(&user) || password.contains(['\n', '\r', '\0']) || password.len() > 256
        {
            return Err(zbus::fdo::Error::InvalidArgs(
                "That user name or password can't be used.".into(),
            ));
        }
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_CONNECT_DRIVE).await?;
        let dir = drive_dir(caller.uid, &drives::folder_name(&share.label()))?;
        if is_mounted(&dir) {
            return Ok(dir.to_string_lossy().into_owned());
        }
        let owner = format!(
            "uid={uid},gid={gid}",
            uid = caller.uid,
            gid = primary_gid(caller.uid)
        );
        let safe = "nosuid,nodev,noexec";
        let result = match share.protocol {
            drives::Protocol::Smb => {
                let creds = if user.is_empty() {
                    None
                } else {
                    Some(write_secret(&format!(
                        "username={user}\npassword={password}\n"
                    ))?)
                };
                let auth = match &creds {
                    Some(f) => format!("credentials={}", f.display()),
                    None => "guest".to_string(),
                };
                let options = format!(
                    "{auth},{owner},forceuid,forcegid,file_mode=0600,dir_mode=0700,{safe},iocharset=utf8"
                );
                let r = mount_job(&[
                    "mount",
                    "-t",
                    "cifs",
                    &share.source(),
                    &dir.to_string_lossy(),
                    "-o",
                    &options,
                ])
                .await;
                if let Some(f) = creds {
                    let _ = std::fs::remove_file(f);
                }
                r
            }
            drives::Protocol::Nfs => {
                let options = format!("{safe},soft,timeo=100,retrans=2");
                mount_job(&[
                    "mount",
                    "-t",
                    "nfs",
                    &share.source(),
                    &dir.to_string_lossy(),
                    "-o",
                    &options,
                ])
                .await
            }
        };
        match result {
            Ok(true) if is_mounted(&dir) => {
                info!(uid = caller.uid, drive = %share.address(), "network drive connected");
                Ok(dir.to_string_lossy().into_owned())
            }
            _ => {
                let _ = std::fs::remove_dir(&dir);
                Err(zbus::fdo::Error::Failed(
                    "Could not connect. Check the address, user name and password, and that the drive is switched on.".into(),
                ))
            }
        }
    }

    /// Disconnects one of the caller's network drives.
    async fn disconnect_drive(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        name: String,
    ) -> zbus::fdo::Result<()> {
        if name != meridian_config::drives::folder_name(&name) {
            return Err(zbus::fdo::Error::InvalidArgs("no such drive".into()));
        }
        let caller = identify(conn, &header).await?;
        let dir = std::path::Path::new(meridian_config::drives::MOUNT_ROOT)
            .join(caller.uid.to_string())
            .join(&name);
        if is_mounted(&dir) {
            let ok = mount_job(&["umount", &dir.to_string_lossy()])
                .await
                .unwrap_or(false);
            if !ok {
                return Err(zbus::fdo::Error::Failed(
                    "The drive is in use. Close what is open on it and try again.".into(),
                ));
            }
        }
        let _ = std::fs::remove_dir(&dir);
        Ok(())
    }

    /// A person's wallpaper choice, for the sign-in and lock screens (see
    /// meridian_config::login_wallpaper). `picture`: for "own", the
    /// person's picture as a JPEG; empty otherwise. Only for the caller.
    async fn set_login_wallpaper(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        choice: String,
        picture: Vec<u8>,
    ) -> zbus::fdo::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        meridian_config::login_wallpaper::check(&choice, &picture)
            .map_err(zbus::fdo::Error::InvalidArgs)?;
        let caller = identify(conn, &header).await?;
        let dir = self.paths.state_dir.join("login");
        std::fs::create_dir_all(&dir).map_err(failed)?;
        // Everyone may read these (the sign-in screen); only this service
        // writes them. The parent folder only lets people pass through.
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
        let _ = std::fs::set_permissions(
            &self.paths.state_dir,
            std::fs::Permissions::from_mode(0o711),
        );
        let (choice_file, picture_file) = meridian_config::login_wallpaper::files(&dir, caller.uid);
        let write = |path: &std::path::Path, bytes: &[u8]| -> std::io::Result<()> {
            // Each file has its own temporary name ("1000.jpg.new"): the
            // colours are often written at the same moment (found in VM
            // testing, when both shared "1000.new").
            let tmp = new_name(path);
            std::fs::write(&tmp, bytes)?;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644))?;
            std::fs::rename(tmp, path)
        };
        if choice == "own" {
            write(&picture_file, &picture).map_err(failed)?;
        } else {
            let _ = std::fs::remove_file(&picture_file);
        }
        write(&choice_file, choice.as_bytes()).map_err(failed)?;
        Ok(())
    }

    /// A person's theme colours, for the sign-in, lock and password screens
    /// (meridian_config::login_wallpaper::LoginColors). Only for the caller.
    async fn set_login_colors(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        colors: String,
    ) -> zbus::fdo::Result<()> {
        use meridian_config::login_wallpaper::{colors_file, LoginColors};
        use std::os::unix::fs::PermissionsExt;
        let colors = LoginColors::parse(&colors)
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs("not a list of colours".into()))?;
        let caller = identify(conn, &header).await?;
        let dir = self.paths.state_dir.join("login");
        std::fs::create_dir_all(&dir).map_err(failed)?;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
        let _ = std::fs::set_permissions(
            &self.paths.state_dir,
            std::fs::Permissions::from_mode(0o711),
        );
        let path = colors_file(&dir, caller.uid);
        let tmp = new_name(&path);
        // Written from the checked colours, never the caller's own text.
        std::fs::write(&tmp, colors.to_line() + "\n").map_err(failed)?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).map_err(failed)?;
        std::fs::rename(tmp, path).map_err(failed)?;
        Ok(())
    }

    /// IT's administrator accounts. Group membership is public anyway.
    async fn it_admins(&self) -> Vec<String> {
        group_members(IT_GROUP)
    }

    /// Makes an account one of IT's administrators, or stops it being one
    /// (administrator password). Also adds it to (or removes it from) the
    /// `sudo` group, which the computer's own tools check. Recorded.
    async fn set_it_admin(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        user: String,
        admin: bool,
    ) -> zbus::fdo::Result<()> {
        if !is_account_name(&user) {
            return Err(zbus::fdo::Error::InvalidArgs(format!(
                "not an account name: {user}"
            )));
        }
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_MANAGE_IT).await?;
        let _ = outside_sandbox(&["groupadd", "--system", "--force", IT_GROUP]).await;
        let flag = if admin { "--add" } else { "--delete" };
        let changed = outside_sandbox(&["gpasswd", flag, &user, IT_GROUP])
            .await
            .map_err(failed)?;
        if !changed {
            return Err(failed(format!(
                "could not change {user} (is it an account on this computer?)"
            )));
        }
        let _ = outside_sandbox(&["gpasswd", flag, &user, "sudo"]).await;
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::ItAdminChanged { user, added: admin },
        )
        .await?;
        Ok(())
    }

    /// The auditors (account names). Group membership is public anyway.
    async fn auditors(&self) -> Vec<String> {
        group_members(AUDITORS_GROUP)
    }

    /// IT makes an account an auditor, or stops it being one
    /// (administrator password). Recorded.
    async fn set_auditor(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        user: String,
        auditor: bool,
    ) -> zbus::fdo::Result<()> {
        if !is_account_name(&user) {
            return Err(zbus::fdo::Error::InvalidArgs(format!(
                "not an account name: {user}"
            )));
        }
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_MANAGE_AUDITORS).await?;
        // This service is sandboxed (it may not write /etc/group), so the
        // group change runs as its own short systemd job.
        let _ = outside_sandbox(&["groupadd", "--system", "--force", AUDITORS_GROUP]).await;
        let changed = outside_sandbox(&[
            "gpasswd",
            if auditor { "--add" } else { "--delete" },
            &user,
            AUDITORS_GROUP,
        ])
        .await
        .map_err(failed)?;
        if !changed {
            return Err(failed(format!(
                "could not change {user} (is it an account on this computer?)"
            )));
        }
        self.add(
            &daemon_sender(&caller.user, caller.uid),
            Event::AuditorChanged {
                user,
                added: auditor,
            },
        )
        .await?;
        Ok(())
    }

    /// Purpose, record count, server and backlog. No record contents, so
    /// anyone may ask.
    async fn status(&self) -> zbus::fdo::Result<String> {
        let state = self.state.lock().await;
        let (records, forwarded) = match state.store.as_ref() {
            Some(store) => (store.last_seq(), store.forwarded().map_err(failed)?),
            None => (0, 0),
        };
        let status = Status {
            purpose: state.purpose,
            records,
            server: state.settings.server.clone(),
            waiting_for_server: records.saturating_sub(forwarded),
            retention_days: state.settings.retention_days,
        };
        serde_json::to_string(&status).map_err(failed)
    }
}

/// Runs the system service until stopped.
pub async fn run(paths: Paths) -> anyhow::Result<()> {
    let paths_for_remote = paths.state_dir.clone();
    let state_dir = paths.state_dir.clone();
    let audit = Audit::start(paths);
    // Home-network chat (Milestone 17): its background work starts now.
    let (homenet, homenet_changes) = crate::homenet::start(audit.clone());
    let connection = zbus::connection::Builder::system()?
        .name(meridian_audit::client::BUS_NAME)?
        .serve_at(meridian_audit::client::AUDIT_PATH, audit.clone())?
        .serve_at(
            crate::remote::PATH,
            crate::remote::RemoteService::new(audit.clone(), &paths_for_remote),
        )?
        .serve_at(
            crate::apps::PATH,
            crate::apps::AppsService::new(audit.clone()),
        )?
        .serve_at(crate::disk::PATH, crate::disk::DiskService::default())?
        .serve_at(
            crate::drivers::PATH,
            crate::drivers::DriversService::new(audit.clone()),
        )?
        .serve_at(crate::homenet::PATH, homenet)?
        .serve_at(
            crate::firewall::PATH,
            crate::firewall::FirewallService::new(audit.clone()),
        )?
        .serve_at(crate::language::PATH, crate::language::LanguageService)?
        .build()
        .await?;
    info!("audit, remote help, app and firewall services ready");
    tokio::spawn(crate::homenet::forward_changes(
        connection.clone(),
        homenet_changes,
    ));
    tokio::spawn(crate::firewall::keep_on_for_organization(
        connection.clone(),
        audit.clone(),
    ));
    tokio::spawn(crate::remote::tick_forever(connection.clone()));
    // IT's Bluetooth limit for the whole computer (D72; the USB rule is
    // applied by meridian-device-rules.service).
    tokio::spawn(crate::devices::keep_bluetooth_limited(
        connection.clone(),
        state_dir,
    ));
    tokio::spawn(announce_records(connection.clone(), audit.news.subscribe()));
    tokio::spawn(audit.clone().forget_closed_viewers(connection.clone()));
    tokio::spawn(audit.clone().watch_protection());
    tokio::spawn(audit.clone().forward_forever());
    tokio::spawn(audit.prune_daily());
    crate::wait_for_stop().await
}

/// The temporary name a file is written under before it replaces `path`:
/// the whole name plus ".new", so no two files share one.
fn new_name(path: &std::path::Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".new");
    std::path::PathBuf::from(name)
}

const SIGN_INS_FILE: &str = "sign-ins.txt";

/// Notes a sign-in: one line "seconds user", the last 100 kept.
fn keep_sign_in(file: &std::path::Path, user: &str) {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let line = format!("{} {user}", meridian_audit::time::now_secs());
    let mut lines: Vec<&str> = text.lines().collect();
    lines.push(&line);
    let start = lines.len().saturating_sub(100);
    let out = lines[start..].join("\n") + "\n";
    if let Err(e) = std::fs::write(file, out) {
        tracing::warn!("sign-ins: {e}");
    }
}

/// `user`'s sign-ins in the file's text, newest first, at most `count`.
pub fn own_sign_ins(text: &str, user: &str, count: usize) -> Vec<i64> {
    text.lines()
        .rev()
        .filter_map(|l| {
            let (secs, who) = l.split_once(' ')?;
            (who == user).then(|| secs.parse().ok())?
        })
        .take(count)
        .collect()
}

/// A person's display name: one line, no ':' or ',' (they separate the
/// account database's fields), at most 64 characters.
pub fn check_real_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("Type your name.".into());
    }
    if n.chars().count() > 64 {
        return Err("That name is too long (64 characters at most).".into());
    }
    if n.chars().any(|c| c == ':' || c == ',' || c.is_control()) {
        return Err("A name can't contain : or , .".into());
    }
    Ok(n.to_string())
}

/// New passwords: at least 8 characters, one line (D42, my choice).
pub fn check_password(p: &str) -> Result<(), String> {
    if p.chars().count() < 8 {
        return Err("Use at least 8 characters.".into());
    }
    if p.chars().any(char::is_control) {
        return Err("A password can't contain line breaks.".into());
    }
    Ok(())
}

/// Sets `user`'s password with chpasswd, outside this service's sandbox;
/// the password goes through a pipe, never on a command line.
async fn change_password(user: &str, password: &str) -> std::io::Result<bool> {
    use tokio::io::AsyncWriteExt;
    let mut child = tokio::process::Command::new("systemd-run")
        .args(["--wait", "--quiet", "--collect", "--pipe", "--", "chpasswd"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(format!("{user}:{password}\n").as_bytes())
            .await?;
    }
    Ok(child.wait().await?.success())
}

impl Audit {
    /// Changes the purpose (the caller was already authorized).
    async fn apply_purpose(
        &self,
        caller: &crate::caller::Caller,
        to: Purpose,
        emitter: &SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let from = self.state.lock().await.purpose;
        if from == to {
            return Ok(());
        }
        let sender = daemon_sender(&caller.user, caller.uid);
        let event = Event::PurposeChanged { from, to };
        if to == Purpose::Personal {
            // The last record, written while still an organization computer.
            self.add(&sender, event.clone()).await?;
        }
        write_purpose(&self.paths.purpose_file, to).map_err(failed)?;
        if to.is_organization() {
            start_organization_services();
        }
        {
            let mut state = self.state.lock().await;
            state.purpose = to;
            state.settings = AuditSettings::load(&self.paths, to);
            if to.is_organization() && state.store.is_none() {
                state.store = open_store(&self.paths);
            }
        }
        if to == Purpose::Organization {
            // The first record of the newly connected computer.
            self.add(&sender, event).await?;
        }
        info!(%from, %to, by = %caller.user, "computer purpose changed");
        self.added.notify_one();
        self.purpose_changed(emitter).await?;
        Ok(())
    }
}

/// When a computer becomes an organization computer: the stand-in central
/// log server (organization computers only, D71) starts, and IT's USB rule
/// is applied (D72). On a computer that becomes personal both go at the
/// next start-up.
fn start_organization_services() {
    std::thread::spawn(|| {
        let _ = std::process::Command::new("systemctl")
            .args(["--no-block", "start", "meridian-mock-logserver.service"])
            .status();
        let _ = std::process::Command::new("systemctl")
            .args(["--no-block", "restart", "meridian-device-rules.service"])
            .status();
    });
}

#[cfg(test)]
mod account_tests {
    use super::{check_password, check_real_name, own_sign_ins};

    #[test]
    fn only_your_own_sign_ins_newest_first() {
        let text = "100 ana\n200 lee\n300 ana\nbroken\n400 ana\n";
        assert_eq!(own_sign_ins(text, "ana", 2), vec![400, 300]);
        assert_eq!(own_sign_ins(text, "lee", 10), vec![200]);
    }

    #[test]
    fn names_and_passwords() {
        assert_eq!(check_real_name("  Ana Lopez "), Ok("Ana Lopez".to_string()));
        assert!(check_real_name("").is_err());
        assert!(check_real_name("a:b").is_err());
        assert!(check_real_name("a,b").is_err());
        assert!(check_password("short").is_err());
        assert!(check_password("long enough").is_ok());
        assert!(check_password("two\nlines!").is_err());
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn files_written_together_never_share_a_temporary_name() {
        use std::path::Path;
        let a = super::new_name(Path::new("/var/lib/meridian/login/1000.wallpaper"));
        let b = super::new_name(Path::new("/var/lib/meridian/login/1000.colors"));
        let c = super::new_name(Path::new("/var/lib/meridian/login/1000.jpg"));
        assert!(a != b && b != c && a != c);
        assert!(a.ends_with("1000.wallpaper.new"));
    }
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("meridian-daemon-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn paths(dir: &std::path::Path, purpose: Purpose, server: &str) -> Paths {
        let defaults = dir.join("defaults");
        let _ = std::fs::create_dir_all(&defaults);
        let ca = dir.join("cert.pem");
        let _ = std::fs::write(
            defaults.join("audit.toml"),
            format!(
                "server = \"{server}\"\nca_file = \"{}\"\nretention_days = 1825\n",
                ca.display()
            ),
        );
        let purpose_file = dir.join("purpose.toml");
        let _ = write_purpose(&purpose_file, purpose);
        Paths {
            purpose_file,
            audit_dir: dir.join("audit"),
            state_dir: dir.to_path_buf(),
            settings: SettingsDirs {
                defaults,
                policy: dir.join("policy"),
                user: None,
            },
        }
    }

    fn someone() -> Sender {
        Sender {
            user: "samt".into(),
            uid: 1000,
            source: "test".into(),
        }
    }

    #[tokio::test]
    async fn personal_computers_store_nothing() {
        let dir = temp("personal");
        let audit = Audit::start(paths(&dir, Purpose::Personal, "127.0.0.1:9"));
        assert_eq!(audit.add(&someone(), Event::Locked).await.ok(), Some(None));
        assert!(!dir.join("audit").exists());
    }

    #[tokio::test]
    async fn records_wait_for_the_server_and_none_are_lost() {
        // Find a free port, then leave it closed: the server is "down".
        let probe = tokio::net::TcpListener::bind("127.0.0.1:0").await.ok();
        let address = probe
            .as_ref()
            .and_then(|l| l.local_addr().ok())
            .map(|a| a.to_string())
            .unwrap_or_default();
        drop(probe);

        let dir = temp("forward");
        let audit = Audit::start(paths(&dir, Purpose::Organization, &address));
        for _ in 0..3 {
            assert!(matches!(
                audit.add(&someone(), Event::Locked).await,
                Ok(Some(_))
            ));
        }
        // A certificate for 127.0.0.1, as the stand-in server makes one.
        let made = std::process::Command::new("openssl")
            .args([
                "req",
                "-x509",
                "-newkey",
                "ec",
                "-pkeyopt",
                "ec_paramgen_curve:P-256",
            ])
            .args(["-nodes", "-days", "1", "-subj", "/CN=127.0.0.1"])
            .args(["-addext", "subjectAltName=IP:127.0.0.1"])
            .args(["-addext", "basicConstraints=critical,CA:FALSE"])
            .args(["-addext", "extendedKeyUsage=serverAuth"])
            .arg("-keyout")
            .arg(dir.join("key.pem"))
            .arg("-out")
            .arg(dir.join("cert.pem"))
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(made, "openssl is needed for this test");
        let ca = dir.join("cert.pem").to_string_lossy().into_owned();

        // Down: one attempt fails, nothing is sent.
        assert!(audit.forward_once(&address, &ca).await.is_err());
        let confirmed = |a: &Audit| {
            let a = a.clone();
            async move {
                let state = a.state.lock().await;
                state
                    .store
                    .as_ref()
                    .and_then(|s| s.forwarded().ok())
                    .unwrap_or(0)
            }
        };
        assert_eq!(confirmed(&audit).await, 0);

        // The server comes up: Syslog over TLS with that certificate.
        let acceptor = {
            use rustls::pki_types::pem::PemObject;
            use rustls::pki_types::{CertificateDer, PrivateKeyDer};
            let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(&ca)
                .map(|i| i.filter_map(Result::ok).collect())
                .unwrap_or_default();
            let key = PrivateKeyDer::from_pem_file(dir.join("key.pem"));
            let config = key.ok().and_then(|key| {
                rustls::ServerConfig::builder_with_provider(Arc::new(
                    rustls::crypto::ring::default_provider(),
                ))
                .with_safe_default_protocol_versions()
                .ok()?
                .with_no_client_auth()
                .with_single_cert(certs, key)
                .ok()
            });
            match config {
                Some(c) => tokio_rustls::TlsAcceptor::from(Arc::new(c)),
                None => panic!("test server certificate"),
            }
        };
        let listener = match tokio::net::TcpListener::bind(&address).await {
            Ok(l) => l,
            Err(err) => panic!("{err}"),
        };
        let received = Arc::new(Mutex::new(Vec::<u64>::new()));
        let seen = Arc::clone(&received);
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let Ok(mut stream) = acceptor.accept(tcp).await else {
                return;
            };
            let mut frames = meridian_audit::syslog::Deframer::default();
            let mut buf = vec![0_u8; 4096];
            while let Ok(n) = stream.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                for message in frames.push(&buf[..n]).unwrap_or_default() {
                    let line = meridian_audit::syslog::record_line(&message).unwrap_or("");
                    if let Ok(record) = Record::from_line(line) {
                        seen.lock().await.push(record.seq);
                    }
                }
            }
        });
        let forwarder = tokio::spawn(audit.clone().forward_forever());
        let mut waited = 0;
        while confirmed(&audit).await < 3 && waited < 100 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            waited += 1;
        }
        assert_eq!(confirmed(&audit).await, 3);

        // A new record goes straight out.
        assert!(audit.add(&someone(), Event::Unlocked).await.is_ok());
        let mut waited = 0;
        while confirmed(&audit).await < 4 && waited < 100 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            waited += 1;
        }
        assert_eq!(*received.lock().await, vec![1, 2, 3, 4]);
        forwarder.abort();
    }

    #[tokio::test]
    async fn the_last_record_is_sent_after_switching_to_personal() {
        let dir = temp("last");
        let audit = Audit::start(paths(&dir, Purpose::Organization, "127.0.0.1:9"));
        assert!(audit.add(&someone(), Event::Locked).await.is_ok());
        audit.state.lock().await.purpose = Purpose::Personal;
        // Still one record the server has not confirmed: keep forwarding.
        assert!(audit.state.lock().await.has_unsent());
        if let Some(store) = audit.state.lock().await.store.as_ref() {
            assert!(store.set_forwarded(1).is_ok());
        }
        assert!(!audit.state.lock().await.has_unsent());
    }

    #[tokio::test]
    async fn secret_settings_are_hidden_and_invalid_events_refused() {
        let dir = temp("redact");
        let audit = Audit::start(paths(&dir, Purpose::Organization, "127.0.0.1:9"));
        let stored = audit
            .add(
                &someone(),
                Event::SettingChanged {
                    section: "network".into(),
                    key: "wifi_password".into(),
                    from: "a".into(),
                    to: "b".into(),
                },
            )
            .await;
        let Ok(Some(record)) = stored else {
            panic!("not stored")
        };
        assert!(!record.to_line().contains("\"b\""));
        assert!(audit
            .add(&someone(), Event::AppOpened { app: String::new() })
            .await
            .is_err());
    }

    #[tokio::test]
    async fn protection_changes_by_it_are_recorded() {
        let dir = temp("protection");
        let p = paths(&dir, Purpose::Organization, "127.0.0.1:9");
        let audit = Audit::start(p.clone());
        let _ = std::fs::create_dir_all(&p.settings.policy);
        let policy = p.settings.policy.join("it.toml");
        let _ = std::fs::write(&policy, "[security.protected_apps]\nterminal = true\n");
        let watcher = tokio::spawn(audit.clone().watch_protection());
        tokio::time::sleep(Duration::from_millis(200)).await;
        watcher.abort();
        // IT turns Terminal's protection off.
        let _ = std::fs::write(&policy, "[security.protected_apps]\nterminal = false\n");
        let watcher = tokio::spawn(audit.clone().watch_protection());
        tokio::time::sleep(Duration::from_millis(200)).await;
        watcher.abort();
        let state = audit.state.lock().await;
        let records = state
            .store
            .as_ref()
            .and_then(|s| s.recent(10).ok())
            .unwrap_or_default();
        assert!(records.iter().any(|r| r.event
            == Event::SettingChanged {
                section: "protected_apps".into(),
                key: "terminal".into(),
                from: "password".into(),
                to: "open".into(),
            }));
    }
}
