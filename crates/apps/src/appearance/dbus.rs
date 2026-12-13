//! Talking to the settings service and the system service, and checking
//! whether this app is locked.

use super::*;

pub(super) async fn settings_call<B>(method: &'static str, body: B) -> Result<(), String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    let conn = zbus::Connection::session()
        .await
        .map_err(|e| e.to_string())?;
    conn.call_method(
        Some(SETTINGS_NAME),
        SETTINGS_PATH,
        Some(SETTINGS_IFACE),
        method,
        &body,
    )
    .await
    .map(|_| ())
    .map_err(|e| match e {
        zbus::Error::MethodError(_, Some(detail), _) => detail,
        other => other.to_string(),
    })
}

pub(super) async fn system_call<B>(method: &'static str, body: B) -> Result<zbus::Message, String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    let conn = zbus::Connection::system()
        .await
        .map_err(|e| e.to_string())?;
    conn.call_method(
        Some(meridian_audit::client::BUS_NAME),
        meridian_audit::client::AUDIT_PATH,
        Some(meridian_audit::client::AUDIT_INTERFACE),
        method,
        &body,
    )
    .await
    .map_err(|e| match e {
        zbus::Error::MethodError(_, Some(detail), _) => detail,
        other => other.to_string(),
    })
}

/// "open", "locked", "unlocked", "hidden" (personal computers: open), or
/// "view-only" for a User in an organization (Milestone 19).
pub(super) async fn check_access() -> String {
    let answer: String = match system_call("AppearanceAccess", ()).await {
        Ok(reply) => reply.body().deserialize().unwrap_or_else(|_| "open".into()),
        Err(_) => "open".into(),
    };
    if answer == "hidden" {
        return answer;
    }
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    if purpose.is_organization() {
        let role = tokio::task::spawn_blocking(|| {
            meridian_shell::home_source::work_status().and_then(|s| s.role)
        })
        .await
        .ok()
        .flatten();
        if role.as_deref() == Some("user") {
            return "view-only".into();
        }
    }
    answer
}
