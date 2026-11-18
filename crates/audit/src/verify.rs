//! Checking the chain: is every record unchanged and in its place?

use serde::{Deserialize, Serialize};

use crate::Record;

/// The result of a check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Integrity {
    /// Every record checked out.
    Intact { records: u64 },
    /// The first problem found, at record `seq`.
    Altered { seq: u64, problem: Problem },
}

/// What went wrong.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "problem", rename_all = "snake_case")]
pub enum Problem {
    /// The record's contents do not match its hash: it was edited.
    HashMismatch,
    /// The record does not point at the one before it: a record before it
    /// was edited (and re-hashed), removed, or one was added.
    BrokenLink,
    /// Record numbers skip or repeat: records were removed, added or swapped.
    OutOfOrder { expected: u64, found: u64 },
    /// A line is not a record at all.
    Unreadable,
    /// The central server confirmed more records than this computer still
    /// has: the end of the log was cut off.
    MissingAtEnd { last: u64, confirmed: u64 },
}

impl Integrity {
    /// One plain sentence, for `meridianctl` and the log itself.
    pub fn describe(&self) -> String {
        match self {
            Integrity::Intact { records } => format!("intact ({records} records)"),
            Integrity::Altered { seq, problem } => {
                let what = match problem {
                    Problem::HashMismatch => "its contents were changed".to_string(),
                    Problem::BrokenLink => {
                        "it does not follow the record before it (a record was changed, removed or added)"
                            .to_string()
                    }
                    Problem::OutOfOrder { expected, found } => {
                        format!("expected record {expected}, found {found} (records removed, added or swapped)")
                    }
                    Problem::Unreadable => "the line is not a valid record".to_string(),
                    Problem::MissingAtEnd { last, confirmed } => format!(
                        "the log ends at record {last}, but the central server confirmed {confirmed} (the end was removed)"
                    ),
                };
                format!("ALTERED at record {seq}: {what}")
            }
        }
    }

    pub fn is_intact(&self) -> bool {
        matches!(self, Integrity::Intact { .. })
    }
}

/// Where the chain stands: the last good record's number and hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainHead {
    pub seq: u64,
    pub hash: String,
}

/// Checks that `record` correctly follows `head`. Used both for the files on
/// this computer and by the central server for each record it receives.
pub fn check_next(head: &ChainHead, record: &Record) -> Result<(), Problem> {
    let expected = head.seq + 1;
    if record.seq != expected {
        return Err(Problem::OutOfOrder {
            expected,
            found: record.seq,
        });
    }
    if record.compute_hash() != record.hash {
        return Err(Problem::HashMismatch);
    }
    if record.prev != head.hash {
        return Err(Problem::BrokenLink);
    }
    Ok(())
}

/// Checks a whole run of log lines, starting after `start`.
/// `confirmed` is the highest record the central server confirmed, if known.
pub fn verify_lines<'a>(
    start: ChainHead,
    lines: impl IntoIterator<Item = &'a str>,
    confirmed: Option<u64>,
) -> Integrity {
    let mut head = start;
    let mut count = 0u64;
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(record) = Record::from_line(line) else {
            return Integrity::Altered {
                seq: head.seq + 1,
                problem: Problem::Unreadable,
            };
        };
        if let Err(problem) = check_next(&head, &record) {
            return Integrity::Altered {
                seq: head.seq + 1,
                problem,
            };
        }
        head = ChainHead {
            seq: record.seq,
            hash: record.hash,
        };
        count += 1;
    }
    if let Some(confirmed) = confirmed {
        if confirmed > head.seq {
            return Integrity::Altered {
                seq: head.seq + 1,
                problem: Problem::MissingAtEnd {
                    last: head.seq,
                    confirmed,
                },
            };
        }
    }
    Integrity::Intact { records: count }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::GENESIS;
    use crate::Event;

    fn start() -> ChainHead {
        ChainHead {
            seq: 0,
            hash: GENESIS.into(),
        }
    }

    /// A chain of `n` good records, as lines.
    fn chain(n: u64) -> Vec<String> {
        let mut prev = GENESIS.to_string();
        (1..=n)
            .map(|seq| {
                let record = Record::new(
                    seq,
                    format!("2026-11-18T09:00:{seq:02}Z"),
                    "samt".into(),
                    1000,
                    "test".into(),
                    Event::DesktopSwitched {
                        to: (seq % 3 + 1) as u8,
                    },
                    prev.clone(),
                );
                prev = record.hash.clone();
                record.to_line()
            })
            .collect()
    }

    fn check(lines: &[String], confirmed: Option<u64>) -> Integrity {
        verify_lines(start(), lines.iter().map(String::as_str), confirmed)
    }

    #[test]
    fn an_untouched_chain_is_intact() {
        assert_eq!(check(&chain(10), None), Integrity::Intact { records: 10 });
        assert_eq!(check(&[], None), Integrity::Intact { records: 0 });
    }

    #[test]
    fn an_edited_record_is_found() {
        let mut lines = chain(5);
        lines[2] = lines[2].replace("\"samt\"", "\"other\"");
        assert_eq!(
            check(&lines, None),
            Integrity::Altered {
                seq: 3,
                problem: Problem::HashMismatch
            }
        );
    }

    #[test]
    fn an_edited_and_rehashed_record_is_found_at_the_next() {
        let mut lines = chain(5);
        let mut record = Record::from_line(&lines[2]).unwrap_or_else(|_| unreachable!());
        record.user = "other".into();
        record.hash = record.compute_hash();
        lines[2] = record.to_line();
        assert_eq!(
            check(&lines, None),
            Integrity::Altered {
                seq: 4,
                problem: Problem::BrokenLink
            }
        );
    }

    #[test]
    fn removed_added_and_swapped_records_are_found() {
        let mut removed = chain(5);
        removed.remove(1);
        assert_eq!(
            check(&removed, None),
            Integrity::Altered {
                seq: 2,
                problem: Problem::OutOfOrder {
                    expected: 2,
                    found: 3
                }
            }
        );

        let mut added = chain(5);
        let copy = added[1].clone();
        added.insert(2, copy);
        assert!(matches!(
            check(&added, None),
            Integrity::Altered {
                seq: 3,
                problem: Problem::OutOfOrder { .. }
            }
        ));

        let mut swapped = chain(5);
        swapped.swap(1, 2);
        assert!(matches!(
            check(&swapped, None),
            Integrity::Altered { seq: 2, .. }
        ));
    }

    #[test]
    fn garbage_is_found() {
        let mut lines = chain(3);
        lines[1] = "this is not a record".into();
        assert_eq!(
            check(&lines, None),
            Integrity::Altered {
                seq: 2,
                problem: Problem::Unreadable
            }
        );
    }

    #[test]
    fn a_cut_off_end_is_found_with_the_servers_help() {
        let mut lines = chain(5);
        lines.truncate(3);
        // Without the server, a shorter log looks fine...
        assert!(check(&lines, None).is_intact());
        assert!(check(&lines, Some(3)).is_intact());
        // ...but the server confirmed 5.
        assert_eq!(
            check(&lines, Some(5)),
            Integrity::Altered {
                seq: 4,
                problem: Problem::MissingAtEnd {
                    last: 3,
                    confirmed: 5
                }
            }
        );
    }

    #[test]
    fn descriptions_are_plain() {
        assert_eq!(
            Integrity::Intact { records: 2 }.describe(),
            "intact (2 records)"
        );
        let altered = Integrity::Altered {
            seq: 3,
            problem: Problem::HashMismatch,
        };
        assert!(altered.describe().starts_with("ALTERED at record 3"));
    }
}
