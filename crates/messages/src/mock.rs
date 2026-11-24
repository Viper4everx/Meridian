//! The made-up (mock) message source (blueprint section 5: "a local mock
//! data source with a clearly defined interface"). The organization and
//! its conversations come from the mock directory; messages are kept in
//! `~/.local/share/meridian/messages/`, private to the person:
//!
//! - `messages.jsonl`: one message per line (conversation, author, time,
//!   text), starting with the made-up messages of [`crate::seed`];
//! - `cards.jsonl`: files shared from Nexus (written by its share sheet);
//! - `read.json`: up to when each conversation has been read;
//! - `presence.json`: Active or Away.
//!
//! The drop-down panel and the expanded window are separate programs; both
//! read and write these files, so they always agree.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use meridian_access::directory::Directory;
use meridian_access::{Grant, Label};
use serde::{Deserialize, Serialize};

use crate::{
    can_post, counts_unread, now_ms, Body, Conversation, FileCard, Message, MessageSource, Person,
    Presence, SendError,
};

const MESSAGES: &str = "messages.jsonl";
const CARDS: &str = "cards.jsonl";
const READ: &str = "read.json";
const PRESENCE: &str = "presence.json";

#[derive(Serialize, Deserialize)]
struct Line {
    conversation: String,
    author: String,
    sent: u64,
    text: String,
}

/// A card as Nexus's share sheet saves it (seconds, not milliseconds).
#[derive(Deserialize)]
struct CardLine {
    conversation: String,
    path: PathBuf,
    name: String,
    label: Label,
    department: String,
    grant: Option<Grant>,
    sent: u64,
}

pub struct MockSource {
    dir: PathBuf,
    directory: Directory,
    me: Person,
    messages: Vec<Message>,
    read: BTreeMap<String, u64>,
    presence: Presence,
    /// When the files were last read (to notice changes).
    stamp: Vec<Option<SystemTime>>,
}

/// The mock's folder (the same one Nexus's share sheet writes cards to).
pub fn store_dir() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(data.join("meridian/messages"))
}

fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(tmp, path)
}

fn append_private(path: &Path, line: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    writeln!(f, "{line}")
}

impl MockSource {
    /// Opens the mock in `dir` with the installed (or built-in) directory,
    /// writing the made-up starting messages the first time.
    pub fn open(dir: &Path) -> std::io::Result<Self> {
        Self::open_with(dir, Directory::load(), now_ms())
    }

    /// The same with a given directory and "now" (for tests).
    pub fn open_with(dir: &Path, directory: Directory, now: u64) -> std::io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let me = directory.me().cloned().unwrap_or(Person {
            id: directory.me.clone(),
            name: directory.me.clone(),
            department: String::new(),
            director: false,
            external: false,
        });
        if !dir.join(MESSAGES).exists() {
            seed(dir, &directory, now)?;
        }
        let mut source = Self {
            dir: dir.to_path_buf(),
            directory,
            me,
            messages: Vec::new(),
            read: BTreeMap::new(),
            presence: Presence::Active,
            stamp: Vec::new(),
        };
        source.reload();
        Ok(source)
    }

    fn files(&self) -> [PathBuf; 4] {
        [MESSAGES, CARDS, READ, PRESENCE].map(|f| self.dir.join(f))
    }

    fn stamps(&self) -> Vec<Option<SystemTime>> {
        self.files()
            .iter()
            .map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok())
            .collect()
    }

    fn reload(&mut self) {
        self.stamp = self.stamps();
        let mut messages: Vec<Message> = Vec::new();
        if let Ok(text) = std::fs::read_to_string(self.dir.join(MESSAGES)) {
            messages.extend(text.lines().filter_map(|l| {
                let l: Line = serde_json::from_str(l).ok()?;
                Some(Message {
                    conversation: l.conversation,
                    author: l.author,
                    sent: l.sent,
                    body: Body::Text(l.text),
                })
            }));
        }
        if let Ok(text) = std::fs::read_to_string(self.dir.join(CARDS)) {
            let me = self.me.id.clone();
            messages.extend(text.lines().filter_map(|l| {
                let c: CardLine = serde_json::from_str(l).ok()?;
                Some(Message {
                    conversation: c.conversation,
                    author: me.clone(),
                    sent: c.sent.saturating_mul(1000),
                    body: Body::File(FileCard {
                        path: c.path,
                        name: c.name,
                        label: c.label,
                        department: c.department,
                        grant: c.grant,
                    }),
                })
            }));
        }
        messages.sort_by_key(|m| m.sent);
        self.messages = messages;
        self.read = std::fs::read_to_string(self.dir.join(READ))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        self.presence = std::fs::read_to_string(self.dir.join(PRESENCE))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Presence::Active);
    }

    fn save_read(&self) {
        if let Ok(text) = serde_json::to_string(&self.read) {
            let _ = write_private(&self.dir.join(READ), &text);
        }
    }

    /// Adds a made-up person's reply to `conversation` (pretend replies
    /// while testing, D40). Announcements get none. Returns the reply.
    pub fn pretend_reply(&mut self, conversation: &str) -> Option<Message> {
        let c = self.directory.conversation(conversation)?.clone();
        if !counts_unread(c.kind) {
            return None;
        }
        let others: Vec<&String> = c.members.iter().filter(|m| **m != self.me.id).collect();
        if others.is_empty() {
            return None;
        }
        let n = self.messages.len();
        let author = others[n % others.len()].clone();
        let text = crate::seed::REPLIES[n % crate::seed::REPLIES.len()];
        let line = Line {
            conversation: conversation.to_string(),
            author: author.clone(),
            sent: now_ms(),
            text: text.to_string(),
        };
        let json = serde_json::to_string(&line).ok()?;
        append_private(&self.dir.join(MESSAGES), &json).ok()?;
        self.reload();
        Some(Message {
            conversation: line.conversation,
            author,
            sent: line.sent,
            body: Body::Text(line.text),
        })
    }
}

/// Writes the made-up starting messages and read marks.
fn seed(dir: &Path, directory: &Directory, now: u64) -> std::io::Result<()> {
    let ago = |minutes: u64| now.saturating_sub(minutes * 60_000);
    let mut text = String::new();
    for (conversation, author, minutes, body) in crate::seed::START {
        if directory.conversation(conversation).is_none() {
            continue;
        }
        let line = Line {
            conversation: (*conversation).into(),
            author: (*author).into(),
            sent: ago(*minutes),
            text: (*body).into(),
        };
        text.push_str(&serde_json::to_string(&line).map_err(std::io::Error::other)?);
        text.push('\n');
    }
    // Everything read, except what READ_UNTIL leaves unread.
    let mut read: BTreeMap<String, u64> = directory
        .conversations
        .iter()
        .map(|c| (c.id.clone(), now))
        .collect();
    for (conversation, minutes) in crate::seed::READ_UNTIL {
        read.insert((*conversation).into(), ago(*minutes));
    }
    write_private(
        &dir.join(READ),
        &serde_json::to_string(&read).map_err(std::io::Error::other)?,
    )?;
    write_private(&dir.join(MESSAGES), &text)
}

impl MessageSource for MockSource {
    fn network_name(&self) -> &str {
        &self.directory.organization
    }

    fn me(&self) -> &Person {
        &self.me
    }

    fn person(&self, id: &str) -> Option<&Person> {
        self.directory.person(id)
    }

    fn conversations(&self) -> &[Conversation] {
        &self.directory.conversations
    }

    fn messages(&self, conversation: &str) -> Vec<Message> {
        self.messages
            .iter()
            .filter(|m| m.conversation == conversation)
            .cloned()
            .collect()
    }

    fn send(&mut self, conversation: &str, text: &str) -> Result<Message, SendError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(SendError::Empty);
        }
        let c = self
            .directory
            .conversation(conversation)
            .ok_or(SendError::NoSuchConversation)?;
        can_post(c, &self.me)?;
        let line = Line {
            conversation: conversation.to_string(),
            author: self.me.id.clone(),
            // Never earlier than the newest message (clocks can jump).
            sent: now_ms().max(self.messages.last().map_or(0, |m| m.sent + 1)),
            text: text.to_string(),
        };
        let json = serde_json::to_string(&line).map_err(|e| SendError::Saving(e.to_string()))?;
        append_private(&self.dir.join(MESSAGES), &json)
            .map_err(|e| SendError::Saving(e.to_string()))?;
        self.reload();
        // Sending means you have seen the conversation.
        self.mark_read(conversation);
        Ok(Message {
            conversation: line.conversation,
            author: line.author,
            sent: line.sent,
            body: Body::Text(line.text),
        })
    }

    fn mark_read(&mut self, conversation: &str) {
        let newest = self
            .messages
            .iter()
            .filter(|m| m.conversation == conversation)
            .map(|m| m.sent)
            .max()
            .unwrap_or(0);
        let mark = self.read.entry(conversation.to_string()).or_insert(0);
        if *mark < newest {
            *mark = newest;
            self.save_read();
            self.stamp = self.stamps();
        }
    }

    fn unread(&self, conversation: &str) -> usize {
        let Some(c) = self.directory.conversation(conversation) else {
            return 0;
        };
        if !counts_unread(c.kind) {
            return 0;
        }
        let mark = self.read.get(conversation).copied().unwrap_or(0);
        self.messages
            .iter()
            .filter(|m| m.conversation == conversation && m.sent > mark && m.author != self.me.id)
            .count()
    }

    fn presence(&self, person: &str) -> Presence {
        if person == self.me.id {
            self.presence
        } else if crate::seed::AWAY.contains(&person) {
            Presence::Away
        } else {
            Presence::Active
        }
    }

    fn set_presence(&mut self, presence: Presence) {
        self.presence = presence;
        if let Ok(text) = serde_json::to_string(&presence) {
            let _ = write_private(&self.dir.join(PRESENCE), &text);
        }
        self.stamp = self.stamps();
    }

    fn refresh(&mut self) -> bool {
        if self.stamps() == self.stamp {
            return false;
        }
        self.reload();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::badge;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("meridian-msg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn open(dir: &Path) -> MockSource {
        MockSource::open_with(dir, Directory::built_in(), now_ms())
            .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn starts_with_made_up_messages_and_some_unread() {
        let d = temp("start");
        let s = open(&d);
        assert_eq!(s.network_name(), "Northwind City Council");
        assert!(!s.messages("budget-team").is_empty());
        // Two new in Budget team, one in the direct message from Ravi.
        assert_eq!(s.unread("budget-team"), 2);
        assert_eq!(s.unread("dm-ravi"), 1);
        assert_eq!(s.unread("dm-lena"), 0);
        // The badge counts direct messages only.
        assert_eq!(badge(&s), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn announcements_never_count_even_when_new() {
        let d = temp("ann");
        let mut s = open(&d);
        // A new announcement arrives from the leadership office.
        let line = Line {
            conversation: "announcements".into(),
            author: "dana".into(),
            sent: now_ms() + 10_000,
            text: "Office closed Friday.".into(),
        };
        append_private(
            &d.join(MESSAGES),
            &serde_json::to_string(&line).unwrap_or_default(),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(s.refresh());
        assert_eq!(s.unread("announcements"), 0);
        assert_eq!(badge(&s), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn reading_clears_counts_and_the_badge() {
        let d = temp("read");
        let mut s = open(&d);
        s.mark_read("dm-ravi");
        assert_eq!(s.unread("dm-ravi"), 0);
        assert_eq!(badge(&s), 0);
        // Another program sees the same.
        let other = open(&d);
        assert_eq!(other.unread("dm-ravi"), 0);
        assert_eq!(other.unread("budget-team"), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sending_follows_the_rules_and_is_seen_elsewhere() {
        let d = temp("send");
        let mut s = open(&d);
        let mut other = open(&d);
        assert_eq!(s.send("budget-team", "  "), Err(SendError::Empty));
        assert_eq!(
            s.send("announcements", "Hello all"),
            Err(SendError::NotAllowed(crate::ANNOUNCEMENTS_READ_ONLY))
        );
        assert_eq!(s.send("nowhere", "Hi"), Err(SendError::NoSuchConversation));
        let sent = s
            .send("budget-team", "On my way")
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(sent.author, "amina");
        // Sending marks the conversation read.
        assert_eq!(s.unread("budget-team"), 0);
        assert!(other.refresh());
        let last = other
            .messages("budget-team")
            .pop()
            .unwrap_or_else(|| panic!());
        assert_eq!(last.body, Body::Text("On my way".into()));
        assert!(!other.refresh(), "nothing new the second time");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn pretend_replies_count_as_unread() {
        let d = temp("reply");
        let mut s = open(&d);
        s.mark_read("dm-ravi");
        let reply = s.pretend_reply("dm-ravi").unwrap_or_else(|| panic!());
        assert_eq!(reply.author, "ravi");
        assert_eq!(s.unread("dm-ravi"), 1);
        assert_eq!(badge(&s), 1);
        // Channels: a member who isn't me; announcements: none.
        let r = s.pretend_reply("budget-team").unwrap_or_else(|| panic!());
        assert_ne!(r.author, "amina");
        assert!(s.pretend_reply("announcements").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cards_from_nexus_appear_in_their_conversation() {
        let d = temp("cards");
        let mut s = open(&d);
        append_private(
            &d.join(CARDS),
            r#"{"conversation":"budget-team","path":"/home/amina/Documents/Budget 2026.xlsx","name":"Budget 2026.xlsx","label":"confidential","department":"Budget","grant":null,"sent":4102444800}"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(s.refresh());
        let last = s.messages("budget-team").pop().unwrap_or_else(|| panic!());
        match last.body {
            Body::File(card) => {
                assert_eq!(card.name, "Budget 2026.xlsx");
                assert_eq!(card.label, Label::Confidential);
            }
            other => panic!("{other:?}"),
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn presence_is_kept() {
        let d = temp("presence");
        let mut s = open(&d);
        assert_eq!(s.presence("amina"), Presence::Active);
        s.set_presence(Presence::Away);
        assert_eq!(open(&d).presence("amina"), Presence::Away);
        assert_eq!(s.presence("sofia"), Presence::Away);
        assert_eq!(s.presence("ravi"), Presence::Active);
        let _ = std::fs::remove_dir_all(&d);
    }
}
