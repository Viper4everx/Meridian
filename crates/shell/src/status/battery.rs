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

#[cfg(test)]
mod tests {
    use super::*;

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
