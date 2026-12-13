//! Talking to Amana's services over D-Bus, and loading what a page shows.

use super::*;
use meridian_config::words::{t};

pub(super) fn detail(e: zbus::Error) -> String {
    match e {
        zbus::Error::MethodError(_, Some(detail), _) => detail,
        other => other.to_string(),
    }
}

pub(super) async fn call<B>(
    system: bool,
    (name, path, iface): (&str, &str, &str),
    method: &str,
    body: B,
) -> Result<zbus::Message, String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    let conn = if system {
        zbus::Connection::system().await
    } else {
        zbus::Connection::session().await
    }
    .map_err(|e| e.to_string())?;
    conn.call_method(Some(name), path, Some(iface), method, &body)
        .await
        .map_err(detail)
}

pub(super) const AUDIT: (&str, &str, &str) = (
    meridian_audit::client::BUS_NAME,
    meridian_audit::client::AUDIT_PATH,
    meridian_audit::client::AUDIT_INTERFACE,
);
pub(super) const REMOTE: (&str, &str, &str) = (
    meridian_audit::client::BUS_NAME,
    "/org/meridian/RemoteHelp",
    "org.meridian.RemoteHelp1",
);
pub(super) const FIREWALL: (&str, &str, &str) = (
    meridian_audit::client::BUS_NAME,
    "/org/meridian/Firewall",
    "org.meridian.Firewall1",
);
pub(super) const DISK: (&str, &str, &str) = (
    meridian_audit::client::BUS_NAME,
    "/org/meridian/Disk",
    "org.meridian.Disk1",
);
pub(super) const TIMEDATE: (&str, &str, &str) = (
    "org.freedesktop.timedate1",
    "/org/freedesktop/timedate1",
    "org.freedesktop.timedate1",
);
/// Saving the language and keyboard layouts (Meridian's system service:
/// Debian switches off saving them through the system's locale service).
pub(super) const LANGUAGE: (&str, &str, &str) = (
    meridian_audit::client::BUS_NAME,
    "/org/meridian/Language",
    "org.meridian.Language1",
);

pub(super) async fn system_unit<B>(target: (&str, &str, &str), method: &str, body: B) -> Result<(), String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    call(true, target, method, body).await.map(|_| ())
}

/// How the disk unlocks, whether there is a security chip, whether the
/// PIN needs setting up again (D90), and the recovery key's state (D93).
pub(super) async fn disk_state() -> (String, bool, bool, String) {
    let Ok(conn) = zbus::Connection::system().await else {
        return (String::new(), false, false, String::new());
    };
    let Ok(proxy) = zbus::Proxy::new(&conn, DISK.0, DISK.1, DISK.2).await else {
        return (String::new(), false, false, String::new());
    };
    (
        proxy
            .get_property::<String>("Unlocking")
            .await
            .unwrap_or_default(),
        proxy.get_property::<bool>("Chip").await.unwrap_or(false),
        proxy.get_property::<bool>("PinAgain").await.unwrap_or(false),
        proxy
            .get_property::<String>("RecoveryKey")
            .await
            .unwrap_or_default(),
    )
}

/// Asks the disk service for a recovery key (D93): the one made when Amana
/// was installed, or a new one.
pub(super) async fn recovery_key(method: &'static str, passphrase: Option<String>) -> Result<String, String> {
    let reply = match passphrase {
        Some(p) => call(true, DISK, method, (p,)).await?,
        None => call(true, DISK, method, ()).await?,
    };
    reply.body().deserialize::<String>().map_err(|e| e.to_string())
}

/// Whether the firewall is on; None when its service can't be asked.
pub(super) async fn firewall_on() -> Option<bool> {
    let conn = zbus::Connection::system().await.ok()?;
    zbus::Proxy::new(&conn, FIREWALL.0, FIREWALL.1, FIREWALL.2)
        .await
        .ok()?
        .get_property::<bool>("Enabled")
        .await
        .ok()
}

pub(super) async fn load(page: Page) -> Option<Loaded> {
    Some(match page {
        Page::Account => {
            let user = settings_sys::user_name();
            let organization_address = match call(true, AUDIT, t("Organization"), ()).await {
                Ok(r) => r.body().deserialize().unwrap_or_default(),
                Err(_) => String::new(),
            };
            let auditors = match call(true, AUDIT, t("Auditors"), ()).await {
                Ok(r) => r.body().deserialize().unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            let people = match call(true, AUDIT, t("People"), ()).await {
                Ok(r) => r.body().deserialize().unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            Loaded::Account(Account {
                people,
                fingerprints: fprint::enrolled(&user).await,
                name: settings_sys::real_name(&user),
                user,
                organization_address,
                auditors,
            })
        }
        Page::Network => Loaded::Network(
            settings_sys::network().await,
            tokio::task::spawn_blocking(meridian_shell::home_source::status)
                .await
                .ok()
                .flatten(),
        ),
        Page::Sound => Loaded::Sound(sound::devices().await),
        Page::Power => {
            let conn = zbus::Connection::system().await.ok()?;
            Loaded::Power(battery::modes(&conn).await)
        }
        Page::DateTime => Loaded::Clock(settings_sys::clock().await),
        Page::Language | Page::Keyboard => Loaded::Language(settings_sys::language().await),
        Page::Security => {
            let sign_ins = match call(true, AUDIT, "SignIns", ()).await {
                Ok(r) => r.body().deserialize().unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            let remote: Vec<String> = match call(true, REMOTE, t("History"), ()).await {
                Ok(r) => r.body().deserialize().unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            let about = settings_sys::about().await;
            let firewall = firewall_on().await;
            let (disk, chip, pin_again, recovery) = disk_state().await;
            Loaded::Security(Security {
                firewall,
                disk,
                chip,
                pin_again,
                recovery,
                sign_ins,
                remote: remote
                    .iter()
                    .filter_map(|l| serde_json::from_str(l).ok())
                    .take(10)
                    .collect(),
                lost: settings_sys::lost_device_details(&about),
            })
        }
        Page::About => Loaded::About(settings_sys::about().await),
        Page::Display | Page::Touchpad | Page::Desktops | Page::OnlineAccounts => return None,
    })
}

pub(super) fn load_page(page: Page) -> Task<Message> {
    Task::perform(load(page), |l| match l {
        Some(l) => Message::Loaded(l),
        None => Message::SettingsChanged,
    })
}
