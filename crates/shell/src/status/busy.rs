//! "Using the most power" in the Battery panel (Milestone 9 part 4, your
//! answer D30): the apps that used the most processor time over the last
//! minute. Processor time is the main battery drain Linux can measure per
//! app.
//!
//! The top bar (always running) reads /proc every 20 seconds and keeps the
//! last four readings; the newest and the oldest give the last minute. The
//! result goes to a small file in the person's private runtime folder, which
//! the Battery panel reads when it opens. Only program names and amounts are
//! kept, nothing about what the programs do.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

/// How often the bar reads /proc.
pub const EVERY: Duration = Duration::from_secs(20);
/// Readings kept: 4 × 20 s = the last minute.
pub const KEEP: usize = 4;

/// One process at one moment: (process id, program name, processor time
/// so far in clock ticks).
pub type Sample = Vec<(u32, String, u64)>;

/// Processor time used between two readings, added up per program,
/// busiest first. Processes that started in between count from zero;
/// those that ended are left out.
pub fn busiest(old: &Sample, new: &Sample) -> Vec<(String, u64)> {
    let before: HashMap<u32, u64> = old.iter().map(|(pid, _, t)| (*pid, *t)).collect();
    let mut per_program: HashMap<String, u64> = HashMap::new();
    for (pid, name, ticks) in new {
        let used = ticks.saturating_sub(before.get(pid).copied().unwrap_or(0));
        if used > 0 {
            *per_program.entry(name.clone()).or_default() += used;
        }
    }
    let mut list: Vec<(String, u64)> = per_program.into_iter().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    list
}

/// Reads one process's `/proc/PID/stat`: the program name (between the
/// brackets) and user + system time (fields 14 and 15).
pub fn parse_stat(text: &str) -> Option<(String, u64)> {
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    let name = text.get(open + 1..close)?.to_string();
    let fields: Vec<&str> = text.get(close + 2..)?.split_whitespace().collect();
    // After the name: state is field 3, so utime (14) is index 11 here.
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    Some((name, utime + stime))
}

/// The person's own processes now.
pub fn sample() -> Sample {
    let uid = own_uid();
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return out;
    };
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        // Only the signed-in person's programs.
        let owner = std::fs::metadata(entry.path()).map(|m| {
            use std::os::unix::fs::MetadataExt;
            m.uid()
        });
        if owner.ok() != Some(uid) {
            continue;
        }
        if let Some((name, ticks)) = std::fs::read_to_string(entry.path().join("stat"))
            .ok()
            .and_then(|t| parse_stat(&t))
        {
            out.push((pid, name, ticks));
        }
    }
    out
}

/// This program's user id, from /proc/self (no unsafe code needed).
fn own_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self")
        .map(|m| m.uid())
        .unwrap_or(u32::MAX)
}

/// Where the bar leaves the result for the Battery panel.
pub fn file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("meridian-busy"))
}

/// The file's text: one "ticks name" line per program.
pub fn to_text(list: &[(String, u64)]) -> String {
    list.iter().map(|(n, t)| format!("{t} {n}\n")).collect()
}

pub fn from_text(text: &str) -> Vec<(String, u64)> {
    text.lines()
        .filter_map(|l| {
            let (t, n) = l.split_once(' ')?;
            Some((n.to_string(), t.parse().ok()?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processor_time_adds_up_per_program() {
        let old: Sample = vec![
            (10, "brave".into(), 1_000),
            (11, "brave".into(), 500),
            (20, "vlc".into(), 300),
            (30, "ended".into(), 50),
        ];
        let new: Sample = vec![
            (10, "brave".into(), 1_400),
            (11, "brave".into(), 600),
            (20, "vlc".into(), 1_200),
            (40, "foot".into(), 30), // started in between
        ];
        assert_eq!(
            busiest(&old, &new),
            vec![
                ("vlc".into(), 900),
                ("brave".into(), 500),
                ("foot".into(), 30)
            ]
        );
        // Nothing used: nothing listed.
        assert!(busiest(&new, &new).is_empty());
    }

    #[test]
    fn stat_lines_are_read() {
        let line =
            "1234 (Web Content) S 1 1234 1234 0 -1 4194560 100 0 0 0 250 75 0 0 20 0 1 0 100 0 0";
        assert_eq!(parse_stat(line), Some(("Web Content".into(), 325)));
        // A name with brackets and spaces.
        let odd = "7 (a (b) c) R 1 7 7 0 -1 0 0 0 0 0 1 2 0 0 20 0 1 0 1 0 0";
        assert_eq!(parse_stat(odd), Some(("a (b) c".into(), 3)));
        assert_eq!(parse_stat("garbage"), None);
    }

    #[test]
    fn the_file_round_trips() {
        let list = vec![("vlc".to_string(), 900), ("Web Content".to_string(), 5)];
        assert_eq!(from_text(&to_text(&list)), list);
        assert!(from_text("").is_empty());
    }
}
