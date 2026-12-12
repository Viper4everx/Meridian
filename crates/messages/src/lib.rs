//! Messages, the desktop side (blueprint section 5, Milestone 12, decision
//! D40): what a conversation and a message are, the rules for unread
//! counts and posting, and the interface ([`MessageSource`]) the drop-down
//! panel and the expanded window use. Today the only source is the mock
//! ([`mock::MockSource`]); a Matrix client and home-network chat
//! (Milestone 16) will be other sources behind the same interface.
//!
//! Message text never goes into logs or the audit log (blueprint).

use std::path::PathBuf;

pub use meridian_access::directory::{Conversation, ConversationKind, Person};
use meridian_access::{Grant, Label};
use serde::{Deserialize, Serialize};

pub mod mock;
mod seed;

/// A file shared from Nexus: a pointer to the original, never a copy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileCard {
    pub path: PathBuf,
    pub name: String,
    pub label: Label,
    pub department: String,
    /// For recipients without access: what they may do with this file.
    pub grant: Option<Grant>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    Text(String),
    File(FileCard),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub conversation: String,
    /// The sender's id in the directory.
    pub author: String,
    /// Milliseconds since 1970.
    pub sent: u64,
    pub body: Body,
}

/// Active, Away or Do not disturb (chosen at the bottom of the sidebar).
/// Do not disturb (your request, D77): others see it, and no Messages
/// sound plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Presence {
    Active,
    Away,
    DoNotDisturb,
}

impl Presence {
    /// The words shown next to the dot.
    pub fn label(self) -> &'static str {
        match self {
            Presence::Active => "Active",
            Presence::Away => "Away",
            Presence::DoNotDisturb => "Do not disturb",
        }
    }

    /// The next one when the status button is clicked: Active, Away, Do
    /// not disturb, then Active again.
    pub fn next(self) -> Presence {
        match self {
            Presence::Active => Presence::Away,
            Presence::Away => Presence::DoNotDisturb,
            Presence::DoNotDisturb => Presence::Active,
        }
    }

    /// How it is kept and sent between computers.
    pub fn code(self) -> &'static str {
        match self {
            Presence::Active => "active",
            Presence::Away => "away",
            Presence::DoNotDisturb => "dnd",
        }
    }

    pub fn from_code(code: &str) -> Presence {
        match code {
            "away" => Presence::Away,
            "dnd" => Presence::DoNotDisturb,
            _ => Presence::Active,
        }
    }
}

/// Why something can't be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendError {
    /// Shown in place of the composer.
    NotAllowed(&'static str),
    NoSuchConversation,
    Empty,
    Saving(String),
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SendError::NotAllowed(why) => f.write_str(why),
            SendError::NoSuchConversation => f.write_str("That conversation no longer exists."),
            SendError::Empty => f.write_str("There is nothing to send."),
            SendError::Saving(why) => write!(f, "The message could not be saved: {why}"),
        }
    }
}

/// Where messages come from. The panel and the window use only this, so
/// a real source can replace the mock without touching them.
pub trait MessageSource {
    /// The organization's (or home network's) name.
    fn network_name(&self) -> &str;
    /// Who is signed in.
    fn me(&self) -> &Person;
    fn person(&self, id: &str) -> Option<&Person>;
    fn conversations(&self) -> &[Conversation];
    /// A conversation's messages, oldest first.
    fn messages(&self, conversation: &str) -> Vec<Message>;
    /// Sends text to a conversation, if the rules allow it.
    fn send(&mut self, conversation: &str, text: &str) -> Result<Message, SendError>;
    /// Everything in the conversation has now been seen.
    fn mark_read(&mut self, conversation: &str);
    /// Messages from others not seen yet (always 0 for announcements).
    fn unread(&self, conversation: &str) -> usize;
    fn presence(&self, person: &str) -> Presence;
    fn set_presence(&mut self, presence: Presence);
    /// Picks up changes made elsewhere (another window, a reply). Returns
    /// whether anything changed.
    fn refresh(&mut self) -> bool;

    fn conversation(&self, id: &str) -> Option<&Conversation> {
        self.conversations().iter().find(|c| c.id == id)
    }

    /// The names of the people whose computers haven't received this
    /// conversation's messages yet, a while after sending: off or asleep
    /// (home and friends chat, D96). Work chat's server always takes them.
    fn not_delivered(&self, _conversation: &str) -> Vec<String> {
        Vec::new()
    }
}

/// The note under a conversation when messages are waiting (D96).
pub fn not_delivered_note(names: &[String]) -> Option<String> {
    let who = match names {
        [] => return None,
        [one] => return Some(format!(
            "Not delivered yet: {one}\u{2019}s computer is off or asleep. \
             Your messages will arrive when it\u{2019}s on."
        )),
        [a, b] => format!("{a} and {b}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more", rest.len()),
    };
    Some(format!(
        "Not delivered yet to {who}: their computers are off or asleep. \
         Your messages will arrive when they\u{2019}re on."
    ))
}

/// Text shown in place of the composer in Announcements (blueprint).
pub const ANNOUNCEMENTS_READ_ONLY: &str =
    "Only the leadership office and Communications can post here";

/// The departments that may post announcements (blueprint).
const ANNOUNCERS: [&str; 2] = ["Leadership office", "Communications"];

/// Whether `me` may post in `conversation` (blueprint section 5).
pub fn can_post(conversation: &Conversation, me: &Person) -> Result<(), SendError> {
    if !conversation.members.contains(&me.id) {
        return Err(SendError::NotAllowed("You are not in this conversation"));
    }
    match conversation.kind {
        ConversationKind::Announcements if !ANNOUNCERS.contains(&me.department.as_str()) => {
            Err(SendError::NotAllowed(ANNOUNCEMENTS_READ_ONLY))
        }
        _ => Ok(()),
    }
}

/// Announcements never add to unread counts (blueprint).
pub fn counts_unread(kind: ConversationKind) -> bool {
    kind != ConversationKind::Announcements
}

/// The red badge on the top bar's Messages icon: unread **direct
/// messages** only (your answer, D40).
pub fn badge(source: &dyn MessageSource) -> usize {
    source
        .conversations()
        .iter()
        .filter(|c| c.kind == ConversationKind::Direct)
        .map(|c| source.unread(&c.id))
        .sum()
}

/// The other person in a direct message.
pub fn other_person<'a>(source: &'a dyn MessageSource, c: &Conversation) -> Option<&'a Person> {
    let me = &source.me().id;
    c.members
        .iter()
        .find(|m| *m != me)
        .and_then(|id| source.person(id))
}

/// Milliseconds since 1970, now.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use meridian_access::directory::Directory;

    fn dir() -> Directory {
        Directory::built_in()
    }

    #[test]
    fn only_leadership_and_communications_post_announcements() {
        let d = dir();
        let announcements = d.conversation("announcements").unwrap_or_else(|| panic!());
        let me = d.me().unwrap_or_else(|| panic!());
        assert_eq!(
            can_post(announcements, me),
            Err(SendError::NotAllowed(ANNOUNCEMENTS_READ_ONLY))
        );
        for who in ["grace", "dana"] {
            let p = d.person(who).unwrap_or_else(|| panic!());
            assert_eq!(can_post(announcements, p), Ok(()), "{who}");
        }
        // Channels, shared channels and direct messages: members post.
        for id in ["budget-team", "partners", "budget-engineering", "dm-ravi"] {
            let c = d.conversation(id).unwrap_or_else(|| panic!());
            assert_eq!(can_post(c, me), Ok(()), "{id}");
        }
        // Not a member: no.
        let lena = d.person("lena").unwrap_or_else(|| panic!());
        let budget = d.conversation("budget-team").unwrap_or_else(|| panic!());
        assert!(can_post(budget, lena).is_err());
    }

    #[test]
    fn announcements_never_count() {
        assert!(!counts_unread(ConversationKind::Announcements));
        for k in [
            ConversationKind::Channel,
            ConversationKind::Shared,
            ConversationKind::Direct,
        ] {
            assert!(counts_unread(k));
        }
    }

    #[test]
    fn the_not_delivered_note() {
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(not_delivered_note(&[]), None);
        assert!(not_delivered_note(&names(&["Sam"]))
            .is_some_and(|n| n.starts_with("Not delivered yet: Sam\u{2019}s computer")));
        assert!(not_delivered_note(&names(&["Sam", "Ana"]))
            .is_some_and(|n| n.starts_with("Not delivered yet to Sam and Ana:")));
        assert!(not_delivered_note(&names(&["Sam", "Ana", "Bo", "Cy"]))
            .is_some_and(|n| n.starts_with("Not delivered yet to Sam, Ana and 2 more:")));
    }
}
