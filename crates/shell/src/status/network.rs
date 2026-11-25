//! Network, from NetworkManager over D-Bus, checked every 5 s.

use std::time::Duration;

use zbus::zvariant::OwnedObjectPath;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetState {
    /// Connected by Wi-Fi; signal 0 to 3.
    Wifi(u8),
    /// Connected by cable.
    Wired,
    Offline,
}

/// NetworkManager's "connected" states (local, site, global).
const CONNECTED_STATES: [u32; 3] = [50, 60, 70];

/// Signal strength (0-100) to the number of arcs.
pub fn arcs(strength: u8) -> u8 {
    match strength {
        0..=24 => 0,
        25..=49 => 1,
        50..=74 => 2,
        _ => 3,
    }
}

/// What the bar shows for NetworkManager's state, connection type and (for
/// Wi-Fi) signal strength.
pub fn classify(state: u32, kind: &str, strength: Option<u8>) -> NetState {
    if !CONNECTED_STATES.contains(&state) {
        return NetState::Offline;
    }
    match kind {
        "802-11-wireless" => NetState::Wifi(arcs(strength.unwrap_or(0))),
        "" => NetState::Offline,
        // Only a real cable shows the cable symbol.
        "802-3-ethernet" => NetState::Wired,
        // Wi-Fi is the default symbol: anything else that connects (phone
        // tethering, mobile data, VPN) shows Wi-Fi at full strength.
        _ => NetState::Wifi(3),
    }
}

const NM: &str = "org.freedesktop.NetworkManager";

async fn proxy(
    conn: &zbus::Connection,
    path: OwnedObjectPath,
    interface: &'static str,
) -> Option<zbus::Proxy<'static>> {
    zbus::Proxy::new(conn, NM, path, interface).await.ok()
}

async fn wifi_strength(conn: &zbus::Connection, primary: OwnedObjectPath) -> Option<u8> {
    let active = proxy(
        conn,
        primary,
        "org.freedesktop.NetworkManager.Connection.Active",
    )
    .await?;
    let devices: Vec<OwnedObjectPath> = active.get_property("Devices").await.ok()?;
    let device = proxy(
        conn,
        devices.into_iter().next()?,
        "org.freedesktop.NetworkManager.Device.Wireless",
    )
    .await?;
    let ap: OwnedObjectPath = device.get_property("ActiveAccessPoint").await.ok()?;
    let ap = proxy(conn, ap, "org.freedesktop.NetworkManager.AccessPoint").await?;
    ap.get_property("Strength").await.ok()
}

pub async fn read(conn: &zbus::Connection) -> NetState {
    let root = OwnedObjectPath::try_from("/org/freedesktop/NetworkManager").ok();
    let Some(nm) = (match root {
        Some(path) => proxy(conn, path, NM).await,
        None => None,
    }) else {
        return NetState::Offline;
    };
    let state: u32 = nm.get_property("State").await.unwrap_or(0);
    let kind: String = nm
        .get_property("PrimaryConnectionType")
        .await
        .unwrap_or_default();
    let strength = if kind == "802-11-wireless" {
        match nm
            .get_property::<OwnedObjectPath>("PrimaryConnection")
            .await
        {
            Ok(primary) => wifi_strength(conn, primary).await,
            Err(_) => None,
        }
    } else {
        None
    };
    classify(state, &kind, strength)
}

pub const EVERY: Duration = Duration::from_secs(5);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_map_to_symbols() {
        assert_eq!(classify(70, "802-11-wireless", Some(80)), NetState::Wifi(3));
        assert_eq!(classify(70, "802-11-wireless", Some(30)), NetState::Wifi(1));
        assert_eq!(classify(70, "802-11-wireless", None), NetState::Wifi(0));
        assert_eq!(classify(70, "802-3-ethernet", None), NetState::Wired);
        assert_eq!(classify(20, "802-3-ethernet", None), NetState::Offline);
        assert_eq!(classify(70, "", None), NetState::Offline);
        // Wi-Fi is the default symbol for other connection types.
        assert_eq!(classify(70, "vpn", None), NetState::Wifi(3));
        assert_eq!(classify(70, "gsm", None), NetState::Wifi(3));
    }

    #[test]
    fn strength_to_arcs() {
        assert_eq!(
            [0, 24, 25, 49, 50, 74, 75, 100].map(arcs),
            [0, 0, 1, 1, 2, 2, 3, 3]
        );
    }
}
