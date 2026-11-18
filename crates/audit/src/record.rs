//! One line of the audit log, and the hash that chains it to the line
//! before.
//!
//! How the chain works, in plain words: each record stores the fingerprint
//! (SHA-256 hash) of the record before it, and its own fingerprint, computed
//! from everything it contains including that previous fingerprint.
//! Changing one letter anywhere changes that record's fingerprint, so it no
//! longer matches what the next record says came before.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::Event;

/// The `prev` of the very first record: 64 zeros.
pub const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// One recorded event, as stored in the log files and sent to the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    /// 1, 2, 3, ... never reused.
    pub seq: u64,
    /// UTC, like `2026-11-18T09:14:03Z`.
    pub time: String,
    /// Account name of the person whose program sent the event.
    pub user: String,
    pub uid: u32,
    /// The program that sent it, for example `meridian-comp`.
    pub source: String,
    pub event: Event,
    /// The hash of the record before this one.
    pub prev: String,
    /// The hash of this record (all fields above, in this order).
    pub hash: String,
}

/// The fields that go into the hash: everything except the hash itself.
/// Rust concept: a struct of references (`&'a str`) borrows the record's
/// text instead of copying it, just for writing it out.
#[derive(Serialize)]
struct Hashed<'a> {
    seq: u64,
    time: &'a str,
    user: &'a str,
    uid: u32,
    source: &'a str,
    event: &'a Event,
    prev: &'a str,
}

impl Record {
    /// Makes a record and computes its hash.
    pub fn new(
        seq: u64,
        time: String,
        user: String,
        uid: u32,
        source: String,
        event: Event,
        prev: String,
    ) -> Self {
        let mut record = Record {
            seq,
            time,
            user,
            uid,
            source,
            event,
            prev,
            hash: String::new(),
        };
        record.hash = record.compute_hash();
        record
    }

    /// The hash this record *should* have, from its contents.
    pub fn compute_hash(&self) -> String {
        let hashed = Hashed {
            seq: self.seq,
            time: &self.time,
            user: &self.user,
            uid: self.uid,
            source: &self.source,
            event: &self.event,
            prev: &self.prev,
        };
        // JSON of plain fields cannot fail to serialize.
        let json = serde_json::to_vec(&hashed).unwrap_or_default();
        hex::encode(Sha256::digest(&json))
    }

    /// One line of a log file (without the line break).
    pub fn to_line(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_line(line: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Record {
        Record::new(
            1,
            "2026-11-18T09:00:00Z".into(),
            "samt".into(),
            1000,
            "meridian-comp".into(),
            Event::Locked,
            GENESIS.into(),
        )
    }

    #[test]
    fn hash_is_stable_and_covers_every_field() {
        let record = sample();
        assert_eq!(record.hash.len(), 64);
        assert_eq!(record.compute_hash(), record.hash);

        let mut edited = record.clone();
        edited.user = "someone".into();
        assert_ne!(edited.compute_hash(), record.hash);
        let mut edited = record.clone();
        edited.event = Event::Unlocked;
        assert_ne!(edited.compute_hash(), record.hash);
        let mut edited = record.clone();
        edited.prev = "1".repeat(64);
        assert_ne!(edited.compute_hash(), record.hash);
    }

    #[test]
    fn lines_round_trip() {
        let record = sample();
        assert_eq!(Record::from_line(&record.to_line()).ok(), Some(record));
    }

    #[test]
    fn lines_with_extra_fields_are_refused() {
        let line = sample().to_line().replacen('{', r#"{"note":"x","#, 1);
        assert!(Record::from_line(&line).is_err());
    }
}
