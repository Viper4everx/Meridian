//! The log files on disk.
//!
//! ```text
//! /var/lib/meridian/audit/      readable by root only
//!     2026-11.jsonl             one record per line, one file per month
//!     anchor.json               the last record removed by retention
//!     forwarded.json            the highest record the server confirmed
//! ```
//!
//! Only `meridian-daemon system` writes here, and only ever adds lines.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::record::GENESIS;
use crate::time::{format_utc, month_of};
use crate::verify::{verify_lines, ChainHead, Integrity};
use crate::{Event, Record};

/// Where the log lives on an installed computer.
pub const AUDIT_DIR: &str = "/var/lib/meridian/audit";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("audit log {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("audit log {path}: {problem}")]
    Damaged { path: PathBuf, problem: String },
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> StoreError + '_ {
    move |source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// A small JSON file holding a record number (and hash, for the anchor).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub seq: u64,
    #[serde(default)]
    pub hash: String,
}

/// Who sent an event, as the daemon found out from the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sender {
    pub user: String,
    pub uid: u32,
    pub source: String,
}

/// The open log.
#[derive(Debug)]
pub struct Store {
    dir: PathBuf,
    head: ChainHead,
    /// The month file the last record went into.
    last_month: Option<String>,
}

fn is_month_file(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "jsonl")
        && path
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.len() == 7 && s.as_bytes()[4] == b'-')
}

fn read_mark(path: &Path) -> Result<Option<Mark>, StoreError> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| StoreError::Damaged {
                path: path.to_path_buf(),
                problem: e.to_string(),
            }),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(io(path)(err)),
    }
}

fn write_mark(path: &Path, mark: &Mark) -> Result<(), StoreError> {
    let temp = path.with_extension("json.new");
    let text = serde_json::to_string(mark).unwrap_or_default();
    {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temp)
            .map_err(io(&temp))?;
        file.write_all(text.as_bytes()).map_err(io(&temp))?;
        file.sync_all().map_err(io(&temp))?;
    }
    std::fs::rename(&temp, path).map_err(io(path))
}

impl Store {
    /// Opens (and if needed creates) the log in `dir`, finding where the
    /// chain currently ends.
    pub fn open(dir: &Path) -> Result<Self, StoreError> {
        std::fs::create_dir_all(dir).map_err(io(dir))?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(io(dir))?;
        let mut store = Store {
            dir: dir.to_path_buf(),
            head: ChainHead {
                seq: 0,
                hash: GENESIS.to_string(),
            },
            last_month: None,
        };
        if let Some(anchor) = read_mark(&store.anchor_path())? {
            store.head = ChainHead {
                seq: anchor.seq,
                hash: anchor.hash,
            };
        }
        // The last line of the newest month file is where the chain ends.
        if let Some(path) = store.month_files()?.last() {
            store.last_month = path.file_stem().and_then(|s| s.to_str()).map(String::from);
            let file = File::open(path).map_err(io(path))?;
            let mut last = None;
            for line in BufReader::new(file).lines() {
                let line = line.map_err(io(path))?;
                if !line.trim().is_empty() {
                    last = Some(line);
                }
            }
            if let Some(line) = last {
                let record = Record::from_line(&line).map_err(|e| StoreError::Damaged {
                    path: path.clone(),
                    problem: format!("last line is not a record ({e})"),
                })?;
                store.head = ChainHead {
                    seq: record.seq,
                    hash: record.hash,
                };
            }
        }
        Ok(store)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn anchor_path(&self) -> PathBuf {
        self.dir.join("anchor.json")
    }

    fn forwarded_path(&self) -> PathBuf {
        self.dir.join("forwarded.json")
    }

    /// The month files, oldest first.
    pub fn month_files(&self) -> Result<Vec<PathBuf>, StoreError> {
        let entries = std::fs::read_dir(&self.dir).map_err(io(&self.dir))?;
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| is_month_file(p))
            .collect();
        files.sort();
        Ok(files)
    }

    /// The number of the last record (0 if there is none).
    pub fn last_seq(&self) -> u64 {
        self.head.seq
    }

    /// Adds one event to the log. The record is on disk when this returns.
    pub fn append(
        &mut self,
        sender: &Sender,
        event: Event,
        now: i64,
    ) -> Result<Record, StoreError> {
        let record = Record::new(
            self.head.seq + 1,
            format_utc(now),
            sender.user.clone(),
            sender.uid,
            sender.source.clone(),
            event,
            self.head.hash.clone(),
        );
        // Never write into an older month than the last record, even if the
        // clock was turned back, so the files stay in chain order.
        let mut month = month_of(now);
        if let Some(last) = &self.last_month {
            if *last > month {
                month = last.clone();
            }
        }
        let path = self.dir.join(format!("{month}.jsonl"));
        let mut file = OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&path)
            .map_err(io(&path))?;
        let mut line = record.to_line();
        line.push('\n');
        file.write_all(line.as_bytes()).map_err(io(&path))?;
        file.sync_data().map_err(io(&path))?;
        self.head = ChainHead {
            seq: record.seq,
            hash: record.hash.clone(),
        };
        self.last_month = Some(month);
        Ok(record)
    }

    /// Every line of every month file, oldest first.
    fn all_lines(&self) -> Result<Vec<String>, StoreError> {
        let mut lines = Vec::new();
        for path in self.month_files()? {
            let file = File::open(&path).map_err(io(&path))?;
            for line in BufReader::new(file).lines() {
                lines.push(line.map_err(io(&path))?);
            }
        }
        Ok(lines)
    }

    /// The newest `count` records, newest first. Lines that are not records
    /// are skipped here (`verify` reports them).
    pub fn recent(&self, count: usize) -> Result<Vec<Record>, StoreError> {
        let mut found = Vec::new();
        for path in self.month_files()?.iter().rev() {
            let file = File::open(path).map_err(io(path))?;
            let mut records: Vec<Record> = BufReader::new(file)
                .lines()
                .map_while(Result::ok)
                .filter_map(|l| Record::from_line(&l).ok())
                .collect();
            records.reverse();
            found.extend(records);
            if found.len() >= count {
                break;
            }
        }
        found.truncate(count);
        Ok(found)
    }

    /// Records after `seq`, oldest first (to send to the server).
    pub fn records_after(&self, seq: u64) -> Result<Vec<Record>, StoreError> {
        let mut found = Vec::new();
        for path in self.month_files()?.iter().rev() {
            let file = File::open(path).map_err(io(path))?;
            let records: Vec<Record> = BufReader::new(file)
                .lines()
                .map_while(Result::ok)
                .filter_map(|l| Record::from_line(&l).ok())
                .collect();
            let reached = records.first().is_some_and(|r| r.seq <= seq + 1);
            found.extend(records.into_iter().rev().filter(|r| r.seq > seq));
            if reached {
                break;
            }
        }
        found.reverse();
        Ok(found)
    }

    /// Checks the whole chain. Uses the server's confirmation to notice a
    /// cut-off end.
    pub fn verify(&self) -> Result<Integrity, StoreError> {
        let start = match read_mark(&self.anchor_path())? {
            Some(anchor) => ChainHead {
                seq: anchor.seq,
                hash: anchor.hash,
            },
            None => ChainHead {
                seq: 0,
                hash: GENESIS.to_string(),
            },
        };
        let confirmed = self.forwarded()?;
        let lines = self.all_lines()?;
        Ok(verify_lines(
            start,
            lines.iter().map(String::as_str),
            (confirmed > 0).then_some(confirmed),
        ))
    }

    /// The highest record the central server confirmed.
    pub fn forwarded(&self) -> Result<u64, StoreError> {
        Ok(read_mark(&self.forwarded_path())?.map_or(0, |m| m.seq))
    }

    pub fn set_forwarded(&self, seq: u64) -> Result<(), StoreError> {
        write_mark(
            &self.forwarded_path(),
            &Mark {
                seq,
                hash: String::new(),
            },
        )
    }

    /// Removes whole months older than `retention_days`, never the current
    /// month and never records the server has not confirmed yet. Returns
    /// the files removed.
    pub fn prune(&self, retention_days: u32, now: i64) -> Result<Vec<PathBuf>, StoreError> {
        let cutoff = month_of(now - i64::from(retention_days) * 86_400);
        let confirmed = self.forwarded()?;
        let files = self.month_files()?;
        let mut removed = Vec::new();
        // The newest file is never removed: the chain continues from it.
        let Some((_newest, older)) = files.split_last() else {
            return Ok(removed);
        };
        for path in older {
            let month = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if month >= cutoff.as_str() {
                break;
            }
            let file = File::open(path).map_err(io(path))?;
            let last = BufReader::new(file)
                .lines()
                .map_while(Result::ok)
                .filter_map(|l| Record::from_line(&l).ok())
                .last();
            let Some(last) = last else { continue };
            if last.seq > confirmed {
                // Not yet safe on the server: keep it.
                break;
            }
            // Remember where the chain continues before removing the file.
            write_mark(
                &self.anchor_path(),
                &Mark {
                    seq: last.seq,
                    hash: last.hash,
                },
            )?;
            std::fs::remove_file(path).map_err(io(path))?;
            removed.push(path.clone());
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verify::Problem;

    const NOV_2026: i64 = 1_794_960_000; // 2026-11-18
    const DAY: i64 = 86_400;

    fn dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("meridian-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn sender() -> Sender {
        Sender {
            user: "samt".into(),
            uid: 1000,
            source: "test".into(),
        }
    }

    fn open(dir: &Path) -> Store {
        match Store::open(dir) {
            Ok(store) => store,
            Err(err) => panic!("{err}"),
        }
    }

    fn add(store: &mut Store, event: Event, now: i64) -> Record {
        match store.append(&sender(), event, now) {
            Ok(record) => record,
            Err(err) => panic!("{err}"),
        }
    }

    #[test]
    fn records_chain_across_restarts_and_months() {
        let dir = dir("chain");
        let mut store = open(&dir);
        add(&mut store, Event::SignedIn, NOV_2026);
        add(&mut store, Event::Locked, NOV_2026 + 60);
        drop(store);

        // The daemon restarts: the chain continues where it ended.
        let mut store = open(&dir);
        assert_eq!(store.last_seq(), 2);
        let third = add(&mut store, Event::Unlocked, NOV_2026 + 20 * DAY); // December
        assert_eq!(third.seq, 3);
        assert_eq!(store.month_files().map(|f| f.len()).ok(), Some(2));
        assert_eq!(store.verify().ok(), Some(Integrity::Intact { records: 3 }));

        let newest: Vec<u64> = store
            .recent(2)
            .unwrap_or_default()
            .iter()
            .map(|r| r.seq)
            .collect();
        assert_eq!(newest, vec![3, 2]);
        let after: Vec<u64> = store
            .records_after(1)
            .unwrap_or_default()
            .iter()
            .map(|r| r.seq)
            .collect();
        assert_eq!(after, vec![2, 3]);
    }

    #[test]
    fn the_folder_and_files_are_private() {
        let dir = dir("private");
        let mut store = open(&dir);
        add(&mut store, Event::SignedIn, NOV_2026);
        let mode = |p: &Path| {
            std::fs::metadata(p)
                .map(|m| m.permissions().mode() & 0o777)
                .ok()
        };
        assert_eq!(mode(&dir), Some(0o700));
        assert_eq!(mode(&dir.join("2026-11.jsonl")), Some(0o600));
    }

    #[test]
    fn a_turned_back_clock_does_not_reorder_files() {
        let dir = dir("clock");
        let mut store = open(&dir);
        add(&mut store, Event::SignedIn, NOV_2026 + 20 * DAY); // December
        add(&mut store, Event::Locked, NOV_2026); // clock turned back to November
        assert_eq!(store.month_files().map(|f| f.len()).ok(), Some(1));
        assert!(store.verify().map(|i| i.is_intact()).unwrap_or(false));
    }

    #[test]
    fn editing_a_file_is_found() {
        let dir = dir("edit");
        let mut store = open(&dir);
        for _ in 0..3 {
            add(&mut store, Event::Locked, NOV_2026);
        }
        let path = dir.join("2026-11.jsonl");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::write(&path, text.replacen("\"locked\"", "\"unlocked\"", 2));
        assert_eq!(
            store.verify().ok(),
            Some(Integrity::Altered {
                seq: 1,
                problem: Problem::HashMismatch
            })
        );
    }

    #[test]
    fn a_cut_off_end_is_found_once_the_server_confirmed_it() {
        let dir = dir("cut");
        let mut store = open(&dir);
        for _ in 0..4 {
            add(&mut store, Event::Locked, NOV_2026);
        }
        assert!(store.set_forwarded(4).is_ok());
        let path = dir.join("2026-11.jsonl");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let kept: Vec<&str> = text.lines().take(2).collect();
        let _ = std::fs::write(&path, kept.join("\n") + "\n");
        assert!(matches!(
            store.verify().ok(),
            Some(Integrity::Altered {
                problem: Problem::MissingAtEnd {
                    last: 2,
                    confirmed: 4
                },
                ..
            })
        ));
    }

    #[test]
    fn retention_removes_old_confirmed_months_and_the_chain_still_verifies() {
        let dir = dir("retention");
        let mut store = open(&dir);
        let year_ago = NOV_2026 - 400 * DAY;
        add(&mut store, Event::SignedIn, year_ago);
        add(&mut store, Event::Locked, year_ago + 60);
        add(&mut store, Event::Unlocked, NOV_2026);

        // Not yet confirmed by the server: nothing is removed.
        assert_eq!(store.prune(365, NOV_2026).map(|r| r.len()).ok(), Some(0));

        assert!(store.set_forwarded(3).is_ok());
        assert_eq!(store.prune(365, NOV_2026).map(|r| r.len()).ok(), Some(1));
        assert_eq!(store.verify().ok(), Some(Integrity::Intact { records: 1 }));

        // After a restart the chain continues from the remaining file.
        let mut store = open(&dir);
        assert_eq!(add(&mut store, Event::Locked, NOV_2026 + 60).seq, 4);
        assert!(store.verify().map(|i| i.is_intact()).unwrap_or(false));
    }

    #[test]
    fn an_edited_anchor_is_found() {
        let dir = dir("anchor");
        let mut store = open(&dir);
        add(&mut store, Event::SignedIn, NOV_2026 - 400 * DAY);
        add(&mut store, Event::Locked, NOV_2026);
        assert!(store.set_forwarded(2).is_ok());
        assert_eq!(store.prune(365, NOV_2026).map(|r| r.len()).ok(), Some(1));
        let _ = std::fs::write(
            dir.join("anchor.json"),
            format!(r#"{{"seq":1,"hash":"{}"}}"#, "f".repeat(64)),
        );
        assert_eq!(
            store.verify().ok(),
            Some(Integrity::Altered {
                seq: 2,
                problem: Problem::BrokenLink
            })
        );
    }

    #[test]
    fn the_newest_file_is_never_pruned() {
        let dir = dir("newest");
        let mut store = open(&dir);
        add(&mut store, Event::SignedIn, NOV_2026 - 400 * DAY);
        assert!(store.set_forwarded(1).is_ok());
        assert_eq!(store.prune(30, NOV_2026).map(|r| r.len()).ok(), Some(0));
    }
}
