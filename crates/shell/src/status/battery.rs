//! Battery, from UPower over D-Bus, checked every 30 s.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryState {
    pub percent: u8,
    pub charging: bool,
}

/// UPower's device state numbers.
const CHARGING: u32 = 1;
const FULLY_CHARGED: u32 = 4;
const PENDING_CHARGE: u32 = 5;

/// Turns UPower's values into what the bar shows. `None`: no battery.
pub fn from_upower(present: bool, percentage: f64, state: u32) -> Option<BatteryState> {
    if !present {
        return None;
    }
    Some(BatteryState {
        percent: percentage.round().clamp(0.0, 100.0) as u8,
        charging: matches!(state, CHARGING | FULLY_CHARGED | PENDING_CHARGE),
    })
}

/// `None` when the computer has no battery (or UPower is not running): the
/// bar then hides the symbol.
pub async fn read(conn: &zbus::Connection) -> Option<BatteryState> {
    let device = zbus::Proxy::new(
        conn,
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower/devices/DisplayDevice",
        "org.freedesktop.UPower.Device",
    )
    .await
    .ok()?;
    let present: bool = device.get_property("IsPresent").await.ok()?;
    let percentage: f64 = device.get_property("Percentage").await.ok()?;
    let state: u32 = device.get_property("State").await.ok()?;
    from_upower(present, percentage, state)
}

pub const EVERY: Duration = Duration::from_secs(30);

/// What the Battery panel shows at the top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Details {
    pub percent: u8,
    pub state: u32,
    /// Seconds, 0 when UPower does not know yet.
    pub time_to_empty: i64,
    pub time_to_full: i64,
}

/// "2 h 10 min", "40 min", "Less than a minute".
pub fn duration_text(secs: i64) -> String {
    let minutes = secs / 60;
    match minutes {
        m if m < 1 => "Less than a minute".into(),
        m if m < 60 => format!("{m} min"),
        m if m % 60 == 0 => format!("{} h", m / 60),
        m => format!("{} h {} min", m / 60, m % 60),
    }
}

/// The line under the percentage.
pub fn summary(d: Details) -> String {
    match d.state {
        FULLY_CHARGED => "Fully charged".into(),
        PENDING_CHARGE => "Plugged in, not charging".into(),
        CHARGING if d.time_to_full > 0 => {
            format!("Charging, full in {}", duration_text(d.time_to_full))
        }
        CHARGING => "Charging".into(),
        _ if d.time_to_empty > 0 => format!("{} left", duration_text(d.time_to_empty)),
        _ => "On battery".into(),
    }
}

pub async fn details(conn: &zbus::Connection) -> Option<Details> {
    let device = zbus::Proxy::new(
        conn,
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower/devices/DisplayDevice",
        "org.freedesktop.UPower.Device",
    )
    .await
    .ok()?;
    let present: bool = device.get_property("IsPresent").await.ok()?;
    if !present {
        return None;
    }
    let percentage: f64 = device.get_property("Percentage").await.ok()?;
    Some(Details {
        percent: percentage.round().clamp(0.0, 100.0) as u8,
        state: device.get_property("State").await.ok()?,
        time_to_empty: device.get_property("TimeToEmpty").await.unwrap_or(0),
        time_to_full: device.get_property("TimeToFull").await.unwrap_or(0),
    })
}

// ----------------------------------------------------- power modes (D30)

/// The power modes the computer offers, in the panel's order, and the one
/// in use. Through power-profiles-daemon on D-Bus.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Modes {
    pub available: Vec<String>,
    pub active: String,
}

const PPD_NAME: &str = "org.freedesktop.UPower.PowerProfiles";
const PPD_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";

/// The order and names the panel uses.
pub const MODE_NAMES: [(&str, &str); 3] = [
    ("power-saver", "Saver"),
    ("balanced", "Balanced"),
    ("performance", "Performance"),
];

/// Keeps the modes the panel knows, in the panel's order.
pub fn order_modes(found: &[String]) -> Vec<String> {
    MODE_NAMES
        .iter()
        .filter(|(id, _)| found.iter().any(|f| f == id))
        .map(|(id, _)| (*id).to_string())
        .collect()
}

pub async fn modes(conn: &zbus::Connection) -> Modes {
    let result = async {
        let p = zbus::Proxy::new(conn, PPD_NAME, PPD_PATH, PPD_NAME).await?;
        let active: String = p.get_property("ActiveProfile").await?;
        let list: Vec<std::collections::HashMap<String, zbus::zvariant::OwnedValue>> =
            p.get_property("Profiles").await?;
        let found: Vec<String> = list
            .iter()
            .filter_map(|m| String::try_from(m.get("Profile")?.try_clone().ok()?).ok())
            .collect();
        zbus::Result::Ok(Modes {
            available: order_modes(&found),
            active,
        })
    }
    .await;
    result.unwrap_or_default()
}

pub async fn set_mode(conn: &zbus::Connection, mode: String) -> Result<(), String> {
    let p = zbus::Proxy::new(conn, PPD_NAME, PPD_PATH, PPD_NAME)
        .await
        .map_err(|e| e.to_string())?;
    p.set_property("ActiveProfile", mode)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_times_read_naturally() {
        assert_eq!(duration_text(30), "Less than a minute");
        assert_eq!(duration_text(40 * 60), "40 min");
        assert_eq!(duration_text(2 * 3600), "2 h");
        assert_eq!(duration_text(2 * 3600 + 10 * 60 + 30), "2 h 10 min");
        let d = Details {
            percent: 50,
            state: 2,
            time_to_empty: 7800,
            time_to_full: 0,
        };
        assert_eq!(summary(d), "2 h 10 min left");
        assert_eq!(
            summary(Details {
                time_to_empty: 0,
                ..d
            }),
            "On battery"
        );
        assert_eq!(
            summary(Details {
                state: 1,
                time_to_full: 2400,
                ..d
            }),
            "Charging, full in 40 min"
        );
        assert_eq!(
            summary(Details {
                state: 1,
                time_to_full: 0,
                ..d
            }),
            "Charging"
        );
        assert_eq!(summary(Details { state: 4, ..d }), "Fully charged");
        assert_eq!(
            summary(Details { state: 5, ..d }),
            "Plugged in, not charging"
        );
    }

    #[test]
    fn power_modes_keep_the_panels_order() {
        let found = vec![
            "performance".to_string(),
            "power-saver".into(),
            "balanced".into(),
            "other".into(),
        ];
        assert_eq!(
            order_modes(&found),
            ["power-saver", "balanced", "performance"]
        );
        // Computers without a performance mode show two tiles.
        assert_eq!(
            order_modes(&["balanced".into(), "power-saver".into()]),
            ["power-saver", "balanced"]
        );
    }

    #[test]
    fn upower_values_map_to_the_symbol() {
        assert_eq!(from_upower(false, 50.0, 2), None);
        assert_eq!(
            from_upower(true, 86.6, 2),
            Some(BatteryState {
                percent: 87,
                charging: false
            })
        );
        assert_eq!(
            from_upower(true, 100.0, 4),
            Some(BatteryState {
                percent: 100,
                charging: true
            })
        );
        assert_eq!(
            from_upower(true, 40.0, 1),
            Some(BatteryState {
                percent: 40,
                charging: true
            })
        );
        assert_eq!(from_upower(true, 140.0, 2).map(|b| b.percent), Some(100));
    }
}
