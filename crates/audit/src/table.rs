//! The Audit Log app's table (blueprint 7.4, Milestone 10): one row per
//! record, filtering by category and search text, the colours of special
//! rows, and the CSV export.

use crate::{Category, Record};

/// How a row stands out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Plain,
    /// Administrator actions: amber.
    Admin,
    /// Permanent deletions: red.
    Deletion,
}

/// One row as the app shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub seq: u64,
    /// UTC, as stored (`2026-11-19T14:05:33Z`); the app shows local time.
    pub time: String,
    pub user: String,
    pub category: Category,
    pub action: String,
    pub details: String,
    pub mark: Mark,
    /// Hidden in the "Important" view (D79).
    pub everyday: bool,
}

impl Row {
    pub fn from_record(record: &Record) -> Self {
        let (action, details) = record.event.action_and_details();
        let mark = if record.event.is_permanent_deletion() {
            Mark::Deletion
        } else if record.event.is_admin_action() {
            Mark::Admin
        } else {
            Mark::Plain
        };
        Row {
            seq: record.seq,
            time: record.time.clone(),
            user: record.user.clone(),
            category: record.event.category(),
            action,
            details,
            mark,
            everyday: record.event.is_everyday(),
        }
    }

    /// Shown with the chosen category (`None`: all) and search text? The
    /// search looks at the user, category, action and details, ignoring
    /// letter case; every word typed must appear somewhere.
    pub fn shown(&self, category: Option<Category>, search: &str) -> bool {
        if category.is_some_and(|c| c != self.category) {
            return false;
        }
        let haystack = format!(
            "{} {} {} {}",
            self.user,
            self.category.label(),
            self.action,
            self.details
        )
        .to_lowercase();
        search
            .split_whitespace()
            .all(|word| haystack.contains(&word.to_lowercase()))
    }
}

/// One CSV field: quoted when it holds a comma, quote or line break
/// (quotes doubled), as spreadsheets expect. A field starting with = + - @
/// gets a leading apostrophe, so a spreadsheet never runs it as a formula.
fn csv_field(text: &str) -> String {
    let text = if text.starts_with(['=', '+', '-', '@']) {
        format!("'{text}")
    } else {
        text.to_string()
    };
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

/// The export: a header line, then one line per record, oldest first, with
/// each record's number and hash so the copy can be checked later.
pub fn to_csv(records: &[Record]) -> String {
    let mut out = String::from("Time,User,Category,Action,Details,Program,Number,Hash\r\n");
    let mut sorted: Vec<&Record> = records.iter().collect();
    sorted.sort_by_key(|r| r.seq);
    for record in sorted {
        let row = Row::from_record(record);
        let fields = [
            row.time.as_str(),
            row.user.as_str(),
            row.category.label(),
            row.action.as_str(),
            row.details.as_str(),
            record.source.as_str(),
            &record.seq.to_string(),
            record.hash.as_str(),
        ];
        let line: Vec<String> = fields.iter().map(|f| csv_field(f)).collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, GENESIS};

    fn record(seq: u64, event: Event) -> Record {
        Record::new(
            seq,
            "2026-11-19T14:05:33Z".into(),
            "samt".into(),
            1000,
            "meridian-comp".into(),
            event,
            GENESIS.into(),
        )
    }

    #[test]
    fn rows_have_an_action_and_details() {
        let row = Row::from_record(&record(
            1,
            Event::Screenshot {
                area: "window".into(),
            },
        ));
        assert_eq!(row.action, "Took a screenshot");
        assert_eq!(row.details, "window");
        assert_eq!(row.category, Category::Screenshots);
        assert_eq!(row.mark, Mark::Plain);
    }

    #[test]
    fn everyday_rows_are_marked_for_the_important_view() {
        let opened = Row::from_record(&record(1, Event::AppOpened { app: "foot".into() }));
        assert!(opened.everyday);
        let signed_in = Row::from_record(&record(2, Event::SignedIn));
        assert!(!signed_in.everyday);
        let deleted = Row::from_record(&record(3, Event::FileDeleted { path: "a.txt".into() }));
        assert!(!deleted.everyday);
    }

    #[test]
    fn admin_actions_are_amber_and_deletions_red() {
        let admin = Row::from_record(&record(
            1,
            Event::AuditorChanged {
                user: "lee".into(),
                added: true,
            },
        ));
        assert_eq!(admin.mark, Mark::Admin);
        let deleted = Row::from_record(&record(
            2,
            Event::FileDeleted {
                path: "~/Documents/Budget.ods".into(),
            },
        ));
        assert_eq!(deleted.mark, Mark::Deletion);
    }

    #[test]
    fn filters_and_search() {
        let row = Row::from_record(&record(
            1,
            Event::AppOpened {
                app: "brave".into(),
            },
        ));
        assert!(row.shown(None, ""));
        assert!(row.shown(Some(Category::Apps), "BRAVE"));
        assert!(row.shown(None, "samt opened"));
        assert!(!row.shown(Some(Category::Files), ""));
        assert!(!row.shown(None, "vlc"));
    }

    #[test]
    fn every_kind_has_an_action_and_every_category_a_label() {
        for category in Category::ALL {
            assert!(!category.label().is_empty());
        }
        let (action, _) = Event::LogViewed.action_and_details();
        assert_eq!(action, "Viewed the audit log");
    }

    #[test]
    fn csv_is_quoted_safely_and_oldest_first() {
        let records = [
            record(
                2,
                Event::TerminalCommand {
                    command: "echo \"a, b\"".into(),
                },
            ),
            record(
                1,
                Event::FileCreated {
                    path: "=HYPERLINK(1)".into(),
                },
            ),
        ];
        let csv = to_csv(&records);
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert_eq!(
            lines[0],
            "Time,User,Category,Action,Details,Program,Number,Hash"
        );
        assert!(lines[1].contains(",Created a file,'=HYPERLINK(1),"));
        assert!(lines[2].contains(",\"echo \"\"a, b\"\"\","));
        assert!(lines[2].contains(",2,"));
    }
}
