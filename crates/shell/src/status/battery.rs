//! Battery, from UPower over D-Bus, checked every 30 s.

use std::time::Duration;
use meridian_config::words::{t, tf, word};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryState {
    pub percent: u8,
    pub charging: bool,
}

/// UPower's device state numbers.
const CHARGING: u32 = 1;
const DISCHARGING: u32 = 2;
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
        m if m < 1 => t("Less than a minute").into(),
        m if m < 60 => tf("{n} min", &[("n", &m)]),
        m if m % 60 == 0 => tf("{n} h", &[("n", &(m / 60))]),
        m => tf("{v1} h {v2} min", &[("v1", &(m / 60)), ("v2", &(m % 60))]),
    }
}

/// The line under the percentage.
pub fn summary(d: Details) -> String {
    match d.state {
        FULLY_CHARGED => t("Fully charged").into(),
        PENDING_CHARGE => t("Plugged in, not charging").into(),
        CHARGING if d.time_to_full > 0 => {
            tf("Charging, full in {v1}", &[("v1", &(duration_text(d.time_to_full)))])
        }
        CHARGING => t("Charging").into(),
        _ if d.time_to_empty > 0 => {
            tf("{time} left", &[("time", &duration_text(d.time_to_empty))])
        }
        _ => t("On battery").into(),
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

// ------------------------------------------- laptop statistics (D66)

/// The numbers under the charge level, from the battery itself.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Stats {
    /// How much charge it holds compared with when new, in percent.
    pub health: Option<u8>,
    /// How many times it has been fully charged.
    pub cycles: Option<u32>,
    /// Power the computer draws now, in watts.
    pub watts: Option<f64>,
    /// Seconds since it was unplugged; `None` when plugged in.
    pub on_battery: Option<i64>,
}

/// Turns the battery's raw values into statistics; 0 or less means
/// "not known".
pub fn stats_from(capacity: f64, cycles: i32, energy_rate: f64) -> Stats {
    Stats {
        health: (capacity > 0.0).then(|| capacity.round().clamp(1.0, 100.0) as u8),
        cycles: u32::try_from(cycles).ok().filter(|c| *c > 0),
        watts: (energy_rate > 0.05).then_some(energy_rate),
        on_battery: None,
    }
}

/// When the computer was last unplugged, from the battery's history
/// (time, level, state), if it has been on battery ever since.
pub fn unplugged_at(history: &[(u32, f64, u32)]) -> Option<u32> {
    let mut entries: Vec<&(u32, f64, u32)> = history.iter().collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut since = None;
    for (time, _, state) in entries {
        if *state != DISCHARGING {
            break;
        }
        since = Some(*time);
    }
    since
}

/// "1 h 20 min", "40 min", "Under 1 min": short enough for a tile.
pub fn short_duration(secs: i64) -> String {
    if secs < 60 {
        t("Under 1 min").into()
    } else {
        duration_text(secs)
    }
}

/// Reads the statistics of the computer's battery (not the combined
/// "display device", which has no health or history).
pub async fn stats(conn: &zbus::Connection, state: u32) -> Option<Stats> {
    let upower = zbus::Proxy::new(
        conn,
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower",
        "org.freedesktop.UPower",
    )
    .await
    .ok()?;
    let devices: Vec<zbus::zvariant::OwnedObjectPath> =
        upower.call("EnumerateDevices", &()).await.ok()?;
    for path in devices {
        let Ok(device) = zbus::Proxy::new(
            conn,
            "org.freedesktop.UPower",
            path,
            "org.freedesktop.UPower.Device",
        )
        .await
        else {
            continue;
        };
        // 2: a battery; and one that powers this computer (not a mouse's).
        let kind: u32 = device.get_property("Type").await.unwrap_or(0);
        let powers: bool = device.get_property("PowerSupply").await.unwrap_or(false);
        if kind != 2 || !powers {
            continue;
        }
        let mut out = stats_from(
            device.get_property("Capacity").await.unwrap_or(0.0),
            device.get_property("ChargeCycles").await.unwrap_or(-1),
            device.get_property("EnergyRate").await.unwrap_or(0.0),
        );
        if state == DISCHARGING {
            let history: Vec<(u32, f64, u32)> = device
                .call("GetHistory", &("charge", 7 * 24 * 3600u32, 500u32))
                .await
                .unwrap_or_default();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            out.on_battery = unplugged_at(&history).map(|t| (now - i64::from(t)).max(0));
        }
        return Some(out);
    }
    None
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
    ("power-saver", word("Power Saver")),
    ("balanced", word("Balanced")),
    ("performance", word("Performance")),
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
    fn laptop_statistics() {
        let s = stats_from(91.6, 312, 8.4);
        assert_eq!(s.health, Some(92));
        assert_eq!(s.cycles, Some(312));
        assert_eq!(s.watts, Some(8.4));
        // Unknown values stay unknown.
        assert_eq!(stats_from(0.0, -1, 0.0), Stats::default());
        // On battery since the last time it was plugged in.
        let history = [
            (100, 90.0, 4),
            (200, 88.0, 2),
            (300, 80.0, 2),
            (150, 89.0, 1),
        ];
        assert_eq!(unplugged_at(&history), Some(200));
        assert_eq!(unplugged_at(&[(400, 80.0, 1), (300, 79.0, 2)]), None);
        assert_eq!(short_duration(20), "Under 1 min");
        assert_eq!(short_duration(4800), "1 h 20 min");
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
