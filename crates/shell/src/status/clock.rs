//! The clock: `Tue 18 Nov 14:05`, 24-hour, in the computer's time zone and
//! language. Read with `date` (which knows the time zone and language) once
//! a minute, just after the minute changes.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The `date` format: short weekday, day, short month, hours:minutes.
pub const FORMAT: &str = "+%a %-d %b %H:%M";

/// How long until the next minute starts, plus a little margin so `date`
/// already shows the new minute. Time zones differ from UTC by whole
/// minutes (or quarter hours), so UTC seconds tell when local minutes change.
pub fn until_next_minute(now: SystemTime) -> Duration {
    let since = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let into_minute = Duration::from_millis((since.as_millis() % 60_000) as u64);
    Duration::from_secs(60) - into_minute + Duration::from_millis(50)
}

/// The same with a 12-hour clock ("2:05 PM"), Settings → Date & time.
pub const FORMAT_12H: &str = "+%a %-d %b %-I:%M %p";

/// `datetime.clock_24h` (read each minute, so a change shows within one).
fn clock_24h() -> bool {
    use meridian_config::settings::{Layers, SettingsDirs};
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    Layers::load(&SettingsDirs::installed(true), purpose)
        .get("datetime", "clock_24h")
        .and_then(|e| e.value.as_bool())
        .unwrap_or(true)
}

pub async fn read() -> String {
    let format = if clock_24h() { FORMAT } else { FORMAT_12H };
    let output = tokio::process::Command::new("date")
        .arg(format)
        .output()
        .await;
    match output {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_until_just_after_the_next_minute() {
        let at = |s: u64, ms: u64| UNIX_EPOCH + Duration::from_secs(s) + Duration::from_millis(ms);
        assert_eq!(until_next_minute(at(120, 0)), Duration::from_millis(60_050));
        assert_eq!(until_next_minute(at(179, 500)), Duration::from_millis(550));
        assert_eq!(until_next_minute(at(150, 0)), Duration::from_millis(30_050));
    }
}
