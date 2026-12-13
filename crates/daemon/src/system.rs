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

// Each part lives in its own file (named after it).
mod service;
mod drives;
mod accounts;
mod interface;

use drives::*;
pub(crate) use accounts::*;
use interface::*;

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
