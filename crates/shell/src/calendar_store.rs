//! Calendar events (Milestone 14, decision D42): kept on this computer in
//! `~/.local/share/meridian/calendar.toml`, and shared by the Calendar app
//! and the top bar's Clock panel (blueprint: the panel "shares its events
//! with the Calendar app"). Online calendars come later.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::dates::Day;
use meridian_config::words::t;

/// A time of day, hours and minutes (24-hour).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
}

impl Time {
    /// "9:30", "09:30", "930", "14:30", and with AM or PM ("2:30 PM",
    /// "2pm", "12 am", D98) → the time. None for anything else.
    pub fn parse(text: &str) -> Option<Time> {
        let lower = text.trim().to_ascii_lowercase().replace('.', "");
        let (t, half) = if let Some(rest) = lower.strip_suffix("am") {
            (rest.trim(), Some(false))
        } else if let Some(rest) = lower.strip_suffix("pm") {
            (rest.trim(), Some(true))
        } else {
            (lower.as_str(), None)
        };
        let time = Self::parse_24(t)?;
        match half {
            None => Some(time),
            // With AM/PM the hour is 1 to 12.
            Some(_) if time.hour == 0 || time.hour > 12 => None,
            Some(pm) => Some(Time {
                hour: (time.hour % 12) + if pm { 12 } else { 0 },
                minute: time.minute,
            }),
        }
    }

    fn parse_24(t: &str) -> Option<Time> {
        let (h, m) = match t.split_once(':') {
            Some((h, m)) => (h, m),
            None if (3..=4).contains(&t.len()) => t.split_at(t.len() - 2),
            None if (1..=2).contains(&t.len()) => (t, "0"),
            None => return None,
        };
        let hour: u8 = h.parse().ok()?;
        let minute: u8 = m.parse().ok()?;
        (hour < 24 && minute < 60).then_some(Time { hour, minute })
    }

    /// As saved in the calendar file: always "09:00" (24-hour), whatever
    /// the clock setting, so the file reads the same everywhere.
    pub fn stored(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// As the clock shows times (12-hour unless Settings says 24, D98).
    pub fn text(self) -> String {
        meridian_config::clock::time(u32::from(self.hour), u32::from(self.minute))
    }
}

/// One event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: u64,
    pub title: String,
    pub day: Day,
    /// None: all day.
    pub start: Option<Time>,
    pub end: Option<Time>,
    pub note: String,
}

impl Event {
    /// "All day" or "09:00 – 10:30".
    pub fn when(&self) -> String {
        match (self.start, self.end) {
            (Some(s), Some(e)) => format!("{} – {}", s.text(), e.text()),
            (Some(s), None) => s.text(),
            _ => t("All day").into(),
        }
    }
}

/// Why an event can't be saved.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EventError {
    #[error("Give the event a title.")]
    NoTitle,
    #[error("Write times like 09:30.")]
    BadTime,
    #[error("The event ends before it starts.")]
    EndsBeforeStart,
}

/// What the form gives: checked and turned into an event.
pub fn check(
    title: &str,
    day: Day,
    all_day: bool,
    start: &str,
    end: &str,
    note: &str,
) -> Result<Event, EventError> {
    let title = title.trim();
    if title.is_empty() {
        return Err(EventError::NoTitle);
    }
    let (start, end) = if all_day {
        (None, None)
    } else {
        let s = Time::parse(start).ok_or(EventError::BadTime)?;
        let e = if end.trim().is_empty() {
            None
        } else {
            Some(Time::parse(end).ok_or(EventError::BadTime)?)
        };
        if e.is_some_and(|e| e < s) {
            return Err(EventError::EndsBeforeStart);
        }
        (Some(s), e)
    };
    Ok(Event {
        id: 0,
        title: title.to_string(),
        day,
        start,
        end,
        note: note.trim().to_string(),
    })
}

#[derive(Serialize, Deserialize)]
struct Stored {
    id: u64,
    title: String,
    /// "2026-11-24".
    date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    end: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    note: String,
}

#[derive(Serialize, Deserialize, Default)]
struct File {
    #[serde(default)]
    event: Vec<Stored>,
}

fn parse_date(s: &str) -> Option<Day> {
    let mut parts = s.split('-');
    let year = parts.next()?.parse().ok()?;
    let month: u8 = parts.next()?.parse().ok()?;
    let day: u8 = parts.next()?.parse().ok()?;
    ((1..=12).contains(&month) && day >= 1 && day <= crate::dates::days_in_month(year, month))
        .then_some(Day { year, month, day })
}

fn date_text(d: Day) -> String {
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

/// The person's calendar file.
pub fn location() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(data.join("meridian/calendar.toml"))
}

/// All events, by day and time. Unreadable entries are skipped.
pub fn load(file: &Path) -> Vec<Event> {
    let stored: File = std::fs::read_to_string(file)
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default();
    let mut events: Vec<Event> = stored
        .event
        .into_iter()
        .filter_map(|s| {
            Some(Event {
                id: s.id,
                title: s.title,
                day: parse_date(&s.date)?,
                start: s.start.as_deref().and_then(Time::parse),
                end: s.end.as_deref().and_then(Time::parse),
                note: s.note,
            })
        })
        .collect();
    events.sort_by_key(|e| (e.day, e.start, e.id));
    events
}

fn save(file: &Path, events: &[Event]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let stored = File {
        event: events
            .iter()
            .map(|e| Stored {
                id: e.id,
                title: e.title.clone(),
                date: date_text(e.day),
                start: e.start.map(Time::stored),
                end: e.end.map(Time::stored),
                note: e.note.clone(),
            })
            .collect(),
    };
    let text = toml::to_string(&stored).map_err(std::io::Error::other)?;
    let tmp = file.with_extension("toml.new");
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(tmp, file)
}

/// Adds an event (its id is chosen here). Returns the new id.
pub fn add(file: &Path, mut event: Event) -> std::io::Result<u64> {
    let mut events = load(file);
    event.id = events.iter().map(|e| e.id).max().unwrap_or(0) + 1;
    let id = event.id;
    events.push(event);
    save(file, &events)?;
    Ok(id)
}

pub fn delete(file: &Path, id: u64) -> std::io::Result<()> {
    let mut events = load(file);
    events.retain(|e| e.id != id);
    save(file, &events)
}

/// The events on one day, all-day ones first, then by time.
pub fn on(events: &[Event], day: Day) -> Vec<&Event> {
    events.iter().filter(|e| e.day == day).collect()
}

/// The days of a month that have events (for the dots on the calendar).
pub fn busy_days(events: &[Event], year: i32, month: u8) -> BTreeSet<u8> {
    events
        .iter()
        .filter(|e| e.day.year == year && e.day.month == month)
        .map(|e| e.day.day)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u8, d: u8) -> Day {
        Day {
            year: y,
            month: m,
            day: d,
        }
    }

    #[test]
    fn times() {
        assert_eq!(
            Time::parse("9:30"),
            Some(Time {
                hour: 9,
                minute: 30
            })
        );
        assert_eq!(Time::parse("0930"), Time::parse("9:30"));
        assert_eq!(Time::parse("930"), Time::parse("9:30"));
        assert_eq!(
            Time::parse("14"),
            Some(Time {
                hour: 14,
                minute: 0
            })
        );
        assert_eq!(Time::parse("24:00"), None);
        assert_eq!(Time::parse("9:60"), None);
        assert_eq!(Time::parse("noon"), None);
    }

    #[test]
    fn times_with_am_and_pm() {
        let t = |s: &str| Time::parse(s).map(|t| (t.hour, t.minute));
        assert_eq!(t("2:30 PM"), Some((14, 30)));
        assert_eq!(t("2pm"), Some((14, 0)));
        assert_eq!(t("12 am"), Some((0, 0)));
        assert_eq!(t("12:15 p.m."), Some((12, 15)));
        assert_eq!(t("9:05am"), Some((9, 5)));
        assert_eq!(t("14:30"), Some((14, 30)));
        assert_eq!(t("13 pm"), None);
        assert_eq!(t("0 am"), None);
    }

    #[test]
    fn the_form_is_checked() {
        let d = day(2026, 11, 24);
        assert_eq!(check(" ", d, true, "", "", ""), Err(EventError::NoTitle));
        assert_eq!(
            check("Meeting", d, false, "x", "", ""),
            Err(EventError::BadTime)
        );
        assert_eq!(
            check("Meeting", d, false, "10:00", "9:00", ""),
            Err(EventError::EndsBeforeStart)
        );
        let e = check("Meeting", d, false, "9:00", "10:30", " Room 2B ")
            .unwrap_or_else(|e| panic!("{e}"));
        // 12-hour, the default (D98).
        assert_eq!(e.when(), "9:00 AM – 10:30 AM");
        assert_eq!(e.note, "Room 2B");
        let all = check("Holiday", d, true, "9", "", "").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(all.when(), "All day");
    }

    #[test]
    fn add_delete_and_two_programs_agree() {
        let dir = std::env::temp_dir().join(format!("meridian-cal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("calendar.toml");
        assert!(load(&file).is_empty());
        let d = day(2026, 11, 24);
        let late = check("Review", d, false, "15:00", "", "").unwrap_or_else(|e| panic!("{e}"));
        let early =
            check("Standup", d, false, "09:00", "09:15", "").unwrap_or_else(|e| panic!("{e}"));
        let other =
            check("Trip", day(2026, 12, 2), true, "", "", "").unwrap_or_else(|e| panic!("{e}"));
        let id_late = add(&file, late).unwrap_or_else(|e| panic!("{e}"));
        add(&file, early).unwrap_or_else(|e| panic!("{e}"));
        add(&file, other).unwrap_or_else(|e| panic!("{e}"));
        // What another program reads back: sorted by day and time.
        let events = load(&file);
        let titles: Vec<&str> = on(&events, d).iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["Standup", "Review"]);
        assert_eq!(
            busy_days(&events, 2026, 11).into_iter().collect::<Vec<_>>(),
            [24]
        );
        assert_eq!(
            busy_days(&events, 2026, 12).into_iter().collect::<Vec<_>>(),
            [2]
        );
        delete(&file, id_late).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(on(&load(&file), d).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_entries_are_skipped() {
        let dir = std::env::temp_dir().join(format!("meridian-cal-bad-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("calendar.toml");
        std::fs::write(
            &file,
            "[[event]]\nid = 1\ntitle = \"ok\"\ndate = \"2026-02-28\"\n\n[[event]]\nid = 2\ntitle = \"bad\"\ndate = \"2026-02-30\"\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let events = load(&file);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].title, "ok");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
