//! Dates for the Clock panel (Milestone 9): the month grid of the mini
//! calendar and how old a notification is. Plain arithmetic on days, tested
//! below. The local time zone comes from `date +%z` (see `local_offset`).

use meridian_config::words::{t, tf, word};

/// A calendar day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

pub const MONTHS: [&str; 12] = [
    word("January"),
    word("February"),
    word("March"),
    word("April"),
    word("May"),
    word("June"),
    word("July"),
    word("August"),
    word("September"),
    word("October"),
    word("November"),
    word("December"),
];

/// The months' short names ("Jan"), as their own words: a translation
/// can't be made by cutting the long name.
pub const SHORT_MONTHS: [&str; 12] = [
    word("Jan"),
    word("Feb"),
    word("Mar"),
    word("Apr"),
    word("May"),
    word("Jun"),
    word("Jul"),
    word("Aug"),
    word("Sep"),
    word("Oct"),
    word("Nov"),
    word("Dec"),
];

/// A month's short name in the person's language (1 = "Jan").
pub fn short_month(month: u8) -> &'static str {
    t(SHORT_MONTHS[usize::from(month.clamp(1, 12) - 1)])
}

/// Monday first (ISO 8601, as most of the world).
pub const WEEKDAYS: [&str; 7] = [
    word("Mo"),
    word("Tu"),
    word("We"),
    word("Th"),
    word("Fr"),
    word("Sa"),
    word("Su"),
];

pub fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 (Howard Hinnant's method).
pub fn days_from_civil(d: Day) -> i64 {
    let y = i64::from(d.year) - i64::from(d.month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(d.month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d.day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(z: i64) -> Day {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    Day {
        year: (y + i64::from(month <= 2)) as i32,
        month,
        day,
    }
}

/// 0 = Monday … 6 = Sunday.
pub fn weekday(d: Day) -> u8 {
    // 1970-01-01 was a Thursday (3).
    ((days_from_civil(d) + 3).rem_euclid(7)) as u8
}

/// The month before or after (`step` months away).
pub fn add_months(year: i32, month: u8, step: i32) -> (i32, u8) {
    let index = year * 12 + i32::from(month) - 1 + step;
    (index.div_euclid(12), (index.rem_euclid(12) + 1) as u8)
}

/// The mini calendar: whole weeks (Monday first) covering the month. Days of
/// the neighbouring months fill the first and last week (`None` = shown
/// faint). Always 6 rows, so the panel never changes height.
pub fn month_grid(year: i32, month: u8) -> Vec<[(Day, bool); 7]> {
    let first = Day {
        year,
        month,
        day: 1,
    };
    let start = days_from_civil(first) - i64::from(weekday(first));
    (0..6)
        .map(|week| {
            std::array::from_fn(|i| {
                let d = civil_from_days(start + week * 7 + i as i64);
                (d, d.month == month)
            })
        })
        .collect()
}

/// Local day and minutes since midnight for a UTC time (`secs`), given the
/// time zone's offset in seconds.
pub fn local(secs: u64, offset: i64) -> (Day, u32) {
    let t = i64::try_from(secs).unwrap_or(0) + offset;
    let day = civil_from_days(t.div_euclid(86_400));
    let minutes = (t.rem_euclid(86_400) / 60) as u32;
    (day, minutes)
}

/// How a notification's time reads: "Now", "5 min ago", "14:05" (earlier
/// today), "Yesterday 14:05", "18 Nov".
pub fn ago(then: u64, now: u64, offset: i64) -> String {
    ago_with(then, now, offset, meridian_config::clock::clock_24h())
}

/// [`ago`] with the clock style given (`h24`: 24-hour).
pub fn ago_with(then: u64, now: u64, offset: i64, h24: bool) -> String {
    let diff = now.saturating_sub(then);
    if diff < 60 {
        return t("Now").into();
    }
    if diff < 3600 {
        return tf("{v1} min ago", &[("v1", &(diff / 60))]);
    }
    let (day, minutes) = local(then, offset);
    let (today, _) = local(now, offset);
    let hm = meridian_config::clock::time_text(minutes / 60, minutes % 60, h24);
    let gap = days_from_civil(today) - days_from_civil(day);
    match gap {
        0 => hm,
        1 => tf("Yesterday {hm}", &[("hm", &hm)]),
        _ => format!("{} {}", day.day, short_month(day.month)),
    }
}

/// Reads `date +%z` output ("+0100", "-0530") as seconds.
pub fn parse_offset(text: &str) -> Option<i64> {
    let t = text.trim();
    let (sign, rest) = match t.as_bytes().first()? {
        b'+' => (1, &t[1..]),
        b'-' => (-1, &t[1..]),
        _ => return None,
    };
    if rest.len() != 4 || !rest.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let h: i64 = rest[..2].parse().ok()?;
    let m: i64 = rest[2..].parse().ok()?;
    Some(sign * (h * 3600 + m * 60))
}

/// The computer's time zone offset now (0 if it cannot be read).
pub fn local_offset() -> i64 {
    std::process::Command::new("date")
        .arg("+%z")
        .output()
        .ok()
        .and_then(|o| parse_offset(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or(0)
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(year: i32, month: u8, day: u8) -> Day {
        Day { year, month, day }
    }

    #[test]
    fn days_round_trip() {
        assert_eq!(days_from_civil(d(1970, 1, 1)), 0);
        assert_eq!(days_from_civil(d(2000, 3, 1)), 11_017);
        for z in [-800_000, -1, 0, 1, 19_000, 20_411, 400_000] {
            assert_eq!(days_from_civil(civil_from_days(z)), z);
        }
        assert_eq!(civil_from_days(20_411), d(2025, 11, 19));
    }

    #[test]
    fn weekdays_and_month_lengths() {
        assert_eq!(weekday(d(2026, 11, 19)), 3, "a Thursday");
        assert_eq!(weekday(d(2024, 1, 1)), 0, "a Monday");
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2100, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(add_months(2026, 1, -1), (2025, 12));
        assert_eq!(add_months(2026, 12, 1), (2027, 1));
        assert_eq!(add_months(2026, 11, 0), (2026, 11));
    }

    #[test]
    fn the_month_grid_starts_on_monday_and_has_six_weeks() {
        let grid = month_grid(2026, 11);
        assert_eq!(grid.len(), 6);
        // 1 November 2026 is a Sunday: the first row is 26–31 October, 1 Nov.
        assert_eq!(grid[0][0], (d(2026, 10, 26), false));
        assert_eq!(grid[0][6], (d(2026, 11, 1), true));
        let in_month = grid.iter().flatten().filter(|(_, m)| *m).count();
        assert_eq!(in_month, 30);
        // Every row starts on a Monday.
        assert!(grid.iter().all(|w| weekday(w[0].0) == 0));
    }

    #[test]
    fn notification_times_read_naturally() {
        let now = 1_795_100_000; // a moment in November 2026 (UTC)
        assert_eq!(ago(now - 10, now, 0), "Now");
        assert_eq!(ago(now - 300, now, 0), "5 min ago");
        let (day, minutes) = local(now - 7_200, 0);
        assert_eq!(
            ago_with(now - 7_200, now, 0, true),
            format!("{:02}:{:02}", minutes / 60, minutes % 60)
        );
        let _ = day;
        assert!(ago(now - 86_400 - 60, now, 0).starts_with("Yesterday"));
        assert!(ago(now - 5 * 86_400, now, 0).ends_with("Nov"));
    }

    #[test]
    fn time_zone_offsets() {
        assert_eq!(parse_offset("+0100\n"), Some(3600));
        assert_eq!(parse_offset("-0530"), Some(-(5 * 3600 + 30 * 60)));
        assert_eq!(parse_offset("UTC"), None);
        // Just after midnight in UTC+1 is still the previous day in UTC.
        let secs = days_from_civil(d(2026, 11, 19)) as u64 * 86_400 - 1800;
        assert_eq!(local(secs, 3600).0, d(2026, 11, 19));
        assert_eq!(local(secs, 0).0, d(2026, 11, 18));
    }
}
