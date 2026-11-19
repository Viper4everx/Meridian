//! Who is calling: the system tells the daemon the caller's user id and
//! process, so programs cannot claim to be someone else.

use std::collections::HashMap;

use zbus::message::Header;
use zbus::zvariant::Value;

/// The caller of a D-Bus method, as the system reports it.
#[derive(Debug, Clone)]
pub struct Caller {
    /// The caller's connection name, like `:1.42` (for polkit).
    pub bus_name: String,
    pub uid: u32,
    pub user: String,
    /// The program's file name, like `meridian-comp`.
    pub program: String,
}

/// Account name for a user id, from `/etc/passwd`.
pub fn user_name(uid: u32) -> String {
    let found = std::fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let mut fields = line.split(':');
                let name = fields.next()?;
                let id = fields.nth(1)?.parse::<u32>().ok()?;
                (id == uid).then(|| name.to_string())
            })
        });
    found.unwrap_or_else(|| format!("uid {uid}"))
}

/// The file name of a running program.
pub fn program_name(pid: u32) -> String {
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .or_else(|| {
            std::fs::read_to_string(format!("/proc/{pid}/comm"))
                .ok()
                .map(|s| s.trim().to_string())
        })
        .unwrap_or_else(|| "unknown".to_string())
}

/// Finds out who sent the message being handled.
pub async fn identify(conn: &zbus::Connection, header: &Header<'_>) -> zbus::fdo::Result<Caller> {
    let sender = header
        .sender()
        .ok_or_else(|| zbus::fdo::Error::AccessDenied("caller unknown".into()))?
        .to_owned();
    let dbus = zbus::fdo::DBusProxy::new(conn).await?;
    let credentials = dbus
        .get_connection_credentials(zbus::names::BusName::Unique(sender.clone()))
        .await?;
    let uid = credentials
        .unix_user_id()
        .ok_or_else(|| zbus::fdo::Error::AccessDenied("caller's user unknown".into()))?;
    let program = credentials
        .process_id()
        .map_or_else(|| "unknown".to_string(), program_name);
    Ok(Caller {
        bus_name: sender.to_string(),
        uid,
        user: user_name(uid),
        program,
    })
}

/// polkit actions this daemon checks (see system/polkit/org.meridian.policy).
pub const ACTION_READ_LOG: &str = "org.meridian.audit.read";
pub const ACTION_CHANGE_PURPOSE: &str = "org.meridian.purpose.change";
pub const ACTION_MANAGE_AUDITORS: &str = "org.meridian.auditors.manage";

/// Asks polkit whether the caller may do `action`. polkit shows the
/// administrator password prompt if needed, and this waits for the answer.
pub async fn authorize(
    conn: &zbus::Connection,
    caller: &Caller,
    action: &str,
) -> zbus::fdo::Result<()> {
    let mut subject_details: HashMap<&str, Value<'_>> = HashMap::new();
    subject_details.insert("name", Value::from(caller.bus_name.as_str()));
    let subject = ("system-bus-name", subject_details);
    let details: HashMap<&str, &str> = HashMap::new();
    // 1 = the person may be asked for a password.
    let flags: u32 = 1;
    let reply = conn
        .call_method(
            Some("org.freedesktop.PolicyKit1"),
            "/org/freedesktop/PolicyKit1/Authority",
            Some("org.freedesktop.PolicyKit1.Authority"),
            "CheckAuthorization",
            &(subject, action, details, flags, ""),
        )
        .await?;
    let (authorized, _challenge, _details): (bool, bool, HashMap<String, String>) =
        reply.body().deserialize()?;
    if authorized {
        Ok(())
    } else {
        Err(zbus::fdo::Error::AccessDenied(
            "the administrator password is needed for this".into(),
        ))
    }
}
