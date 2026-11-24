//! Records storage devices being plugged in and removed (Milestone 11, your
//! answer in decision D35), on organization computers: USB sticks, memory
//! cards, portable drives. Watches udisks2, the standard drive service.

use std::collections::HashMap;

use meridian_audit::{AuditClient, Event};
use meridian_config::read_purpose;
use tracing::warn;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

type Props = HashMap<String, OwnedValue>;
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";

/// A drive people plug in, and its name; None for internal drives.
pub fn plugged_name(drive: &Props) -> Option<String> {
    let get = |k: &str| drive.get(k).map(|v| &**v);
    let text = |k: &str| match get(k) {
        Some(Value::Str(s)) => s.trim().to_string(),
        _ => String::new(),
    };
    let removable = matches!(get("Removable"), Some(Value::Bool(true)))
        || matches!(get("MediaRemovable"), Some(Value::Bool(true)));
    let bus = text("ConnectionBus");
    if !removable && !matches!(bus.as_str(), "usb" | "sdio" | "ieee1394") {
        return None;
    }
    let name = format!("{} {}", text("Vendor"), text("Model"))
        .trim()
        .to_string();
    Some(if name.is_empty() {
        "Storage device".to_string()
    } else {
        name
    })
}

async fn record(event: Event) {
    let (purpose, _) = read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    if !purpose.is_organization() {
        return;
    }
    let result = match AuditClient::connect().await {
        Ok(client) => client.record(&event).await,
        Err(err) => Err(err),
    };
    if let Err(err) = result {
        warn!("could not record a storage device: {err}");
    }
}

/// Runs until the session ends. Quietly does nothing without udisks.
pub async fn watch() {
    use futures_util::StreamExt;
    let Ok(conn) = zbus::Connection::system().await else {
        return;
    };
    // The drives there already (not recorded: they were plugged in before
    // this sign-in), so their removal can be named.
    let mut known: HashMap<String, String> = HashMap::new();
    if let Ok(reply) = conn
        .call_method(
            Some("org.freedesktop.UDisks2"),
            "/org/freedesktop/UDisks2",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .await
    {
        if let Ok(objects) = reply
            .body()
            .deserialize::<HashMap<OwnedObjectPath, HashMap<String, Props>>>()
        {
            for (path, ifaces) in objects {
                if let Some(name) = ifaces.get(DRIVE).and_then(plugged_name) {
                    known.insert(path.to_string(), name);
                }
            }
        }
    }
    let Ok(rule) = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.UDisks2")
        .and_then(|b| b.interface("org.freedesktop.DBus.ObjectManager"))
        .map(|b| b.build())
    else {
        return;
    };
    let Ok(mut signals) = zbus::MessageStream::for_match_rule(rule, &conn, Some(32)).await else {
        return;
    };
    while let Some(Ok(message)) = signals.next().await {
        let header = message.header();
        match header.member().map(|m| m.as_str()) {
            Some("InterfacesAdded") => {
                let Ok((path, ifaces)) = message
                    .body()
                    .deserialize::<(OwnedObjectPath, HashMap<String, Props>)>()
                else {
                    continue;
                };
                if let Some(name) = ifaces.get(DRIVE).and_then(plugged_name) {
                    known.insert(path.to_string(), name.clone());
                    record(Event::StorageConnected { device: name }).await;
                }
            }
            Some("InterfacesRemoved") => {
                let Ok((path, ifaces)) = message
                    .body()
                    .deserialize::<(OwnedObjectPath, Vec<String>)>()
                else {
                    continue;
                };
                if ifaces.iter().any(|i| i == DRIVE) {
                    if let Some(name) = known.remove(path.as_str()) {
                        record(Event::StorageRemoved { device: name }).await;
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(pairs: &[(&str, Value<'static>)]) -> Props {
        pairs
            .iter()
            .filter_map(|(k, v)| Some((k.to_string(), OwnedValue::try_from(v.clone()).ok()?)))
            .collect()
    }

    #[test]
    fn only_plugged_in_drives_are_named() {
        let stick = props(&[
            ("ConnectionBus", Value::from("usb")),
            ("Vendor", Value::from("SanDisk")),
            ("Model", Value::from("Ultra")),
        ]);
        assert_eq!(plugged_name(&stick).as_deref(), Some("SanDisk Ultra"));
        let card = props(&[("Removable", Value::from(true))]);
        assert_eq!(plugged_name(&card).as_deref(), Some("Storage device"));
        let internal = props(&[("ConnectionBus", Value::from("sata"))]);
        assert_eq!(plugged_name(&internal), None);
    }
}
