//! Words for names and dates: shortened names, "Today at 4:15 PM".

use super::*;
use meridian_config::words::tf;

pub(super) fn shorten(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_string();
    }
    let keep: String = name.chars().take(max.saturating_sub(1)).collect();
    format!("{keep}…")
}

pub(super) fn when(t: Option<SystemTime>, offset: i64) -> String {
    use meridian_shell::dates::local;
    let Some(secs) = t
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
    else {
        return String::new();
    };
    let (day, minutes) = local(secs, offset);
    day_and_time(day, minutes / 60, minutes % 60, offset)
}

/// As in your theme pictures (D95): "Today at", "Yesterday at", then
/// "Dec 7, 2026 at"; the time as the clock shows it (12-hour unless
/// Settings says 24, D98).
pub(super) fn day_and_time(
    day: meridian_shell::dates::Day,
    hour: u32,
    minute: u32,
    offset: i64,
) -> String {
    use meridian_shell::dates::{days_from_civil, local};
    let (today, _) = local(meridian_shell::dates::now_secs(), offset);
    let time = meridian_config::clock::time(hour, minute);
    match days_from_civil(today) - days_from_civil(day) {
        0 => tf("Today at {time}", &[("time", &time)]),
        1 => tf("Yesterday at {time}", &[("time", &time)]),
        _ => tf(
            "{month} {day}, {year} at {time}",
            &[
                ("month", &meridian_shell::dates::short_month(day.month)),
                ("day", &day.day),
                ("year", &day.year),
                ("time", &time),
            ],
        ),
    }
}

/// When something went to the Trash ("2026-12-12T12:59:47", local time,
/// as the Trash notes it), in the same words as the other dates (D99).
pub(super) fn deleted_when(stamp: &str, offset: i64) -> String {
    let parse = || -> Option<(meridian_shell::dates::Day, u32, u32)> {
        let (date, time) = stamp.split_once('T')?;
        let mut d = date.split('-');
        let day = meridian_shell::dates::Day {
            year: d.next()?.parse().ok()?,
            month: d.next()?.parse().ok()?,
            day: d.next()?.parse().ok()?,
        };
        let mut t = time.split(':');
        Some((day, t.next()?.parse().ok()?, t.next()?.parse().ok()?))
    };
    match parse() {
        Some((day, hour, minute)) => day_and_time(day, hour, minute, offset),
        None => stamp.replace('T', " "),
    }
}
