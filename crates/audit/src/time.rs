//! Time stamps in UTC, like `2026-11-18T09:14:03Z`.
//!
//! Written by hand rather than with a date library: only one direction is
//! needed (seconds since 1970 → calendar date), and the method is short and
//! fully tested below.

use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds since 1 January 1970, UTC.
pub fn now_secs() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
        // A clock set before 1970: treat as 1970 rather than fail.
        Err(_) => 0,
    }
}

/// (year, month 1-12, day 1-31) for a count of days since 1970-01-01.
///
/// This is Howard Hinnant's "civil from days" method: it counts in 400-year
/// eras starting on 1 March, which puts the leap day at the end of the year
/// and makes the arithmetic regular.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097); // day of era, 0..=146096
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // 0..=399
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // day of year from 1 March
    let mp = (5 * doy + 2) / 153; // month from March, 0..=11
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    // The ranges above guarantee these fit.
    (year, month as u32, day as u32)
}

/// `2026-11-18T09:14:03Z`
pub fn format_utc(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// `2026-11`: the month a time falls in, used to name log files.
pub fn month_of(secs: i64) -> String {
    let (year, month, _) = civil_from_days(secs.div_euclid(86_400));
    format!("{year:04}-{month:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_moments() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc(951_782_400), "2000-02-29T00:00:00Z"); // leap day, divisible by 400
        assert_eq!(format_utc(1_709_164_800), "2024-02-29T00:00:00Z");
        assert_eq!(format_utc(1_735_689_599), "2024-12-31T23:59:59Z"); // last second of a year
        assert_eq!(format_utc(1_735_689_600), "2025-01-01T00:00:00Z");
        assert_eq!(format_utc(4_107_542_400), "2100-03-01T00:00:00Z"); // 2100 has no 29 Feb
        assert_eq!(format_utc(-1), "1969-12-31T23:59:59Z");
    }

    #[test]
    fn every_day_follows_the_one_before() {
        // Walk 600 years of days and check the calendar never skips or repeats.
        let mut previous = civil_from_days(-1);
        for day in 0..(600 * 366) {
            let current = civil_from_days(day);
            let (py, pm, pd) = previous;
            let next_in_month = (py, pm, pd + 1);
            let next_month = if pm == 12 {
                (py + 1, 1, 1)
            } else {
                (py, pm + 1, 1)
            };
            assert!(
                current == next_in_month || current == next_month,
                "{previous:?} -> {current:?}"
            );
            previous = current;
        }
    }

    #[test]
    fn months_name_log_files() {
        assert_eq!(month_of(1_735_689_599), "2024-12");
        assert_eq!(month_of(1_735_689_600), "2025-01");
    }
}
