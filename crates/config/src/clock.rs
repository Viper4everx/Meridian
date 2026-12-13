//! How times are shown everywhere (D98): Settings → Date & time → 24-hour
//! clock. **12-hour is the default** ("2:05 PM", your answer); people who
//! want "14:05" turn the setting on. The top bar's clock, the lock screen,
//! Messages, Nexus, the Calendar, Settings and the Audit Log all follow it.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::settings::{Layers, SettingsDirs};

/// How long a reading of the setting is trusted. Lists (Nexus) show many
/// times at once; reading the settings files for each would be slow.
const FRESH: Duration = Duration::from_secs(3);

static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

/// Is the 24-hour clock chosen? (Read again every few seconds, so a change
/// in Settings shows quickly.)
pub fn clock_24h() -> bool {
    if let Ok(last) = LAST.lock() {
        if let Some((when, value)) = *last {
            if when.elapsed() < FRESH {
                return value;
            }
        }
    }
    let (purpose, _) = crate::read_purpose(std::path::Path::new(crate::PURPOSE_FILE));
    let value = Layers::load(&SettingsDirs::installed(true), purpose)
        .get("datetime", "clock_24h")
        .and_then(|e| e.value.as_bool())
        .unwrap_or(false);
    if let Ok(mut last) = LAST.lock() {
        *last = Some((Instant::now(), value));
    }
    value
}

/// A time of day: "14:05" (24-hour) or "2:05 PM" (12-hour).
pub fn time_text(hour: u32, minute: u32, h24: bool) -> String {
    if h24 {
        return format!("{hour:02}:{minute:02}");
    }
    let (h, half) = match hour % 24 {
        0 => (12, "AM"),
        h @ 1..=11 => (h, "AM"),
        12 => (12, "PM"),
        h => (h - 12, "PM"),
    };
    format!("{h}:{minute:02} {half}")
}

/// The same with seconds ("14:05:09" or "2:05:09 PM"), for the Audit Log.
pub fn time_text_seconds(hour: u32, minute: u32, second: u32, h24: bool) -> String {
    let hm = time_text(hour, minute, h24);
    match hm.split_once(' ') {
        Some((clock, half)) => format!("{clock}:{second:02} {half}"),
        None => format!("{hm}:{second:02}"),
    }
}

/// A time of day, the way this person chose.
pub fn time(hour: u32, minute: u32) -> String {
    time_text(hour, minute, clock_24h())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_and_twenty_four_hours() {
        assert_eq!(time_text(14, 5, true), "14:05");
        assert_eq!(time_text(14, 5, false), "2:05 PM");
        assert_eq!(time_text(0, 30, false), "12:30 AM");
        assert_eq!(time_text(12, 0, false), "12:00 PM");
        assert_eq!(time_text(9, 7, false), "9:07 AM");
        assert_eq!(time_text(23, 59, false), "11:59 PM");
        assert_eq!(time_text_seconds(14, 5, 9, false), "2:05:09 PM");
        assert_eq!(time_text_seconds(14, 5, 9, true), "14:05:09");
    }
}
