//! The mock directory (blueprint section 6): people, departments,
//! conversations, and the labels of shared files, until a real directory
//! (Microsoft Entra ID, LDAP, …) is connected. Read from
//! `/usr/share/meridian/mock-directory.toml`, or the copy built into the
//! program.

use std::path::Path;

use serde::Deserialize;

use crate::Label;

const BUILT_IN: &str = include_str!("../mock-directory.toml");
pub const INSTALLED: &str = "/usr/share/meridian/mock-directory.toml";

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub department: String,
    #[serde(default)]
    pub director: bool,
    /// From a partner organization (shared channels).
    #[serde(default)]
    pub external: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConversationKind {
    Direct,
    Channel,
    /// A channel shared with another organization.
    Shared,
    Announcements,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conversation {
    pub id: String,
    pub name: String,
    pub kind: ConversationKind,
    pub members: Vec<String>,
    /// For shared channels: the other team or organization, shown as a
    /// "Shared with …" badge in Messages.
    #[serde(default)]
    pub shared_with: Option<String>,
}

/// A shared file's label, owning department, owner, and who already has
/// access (besides its owner and its department).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileInfo {
    pub label: Label,
    pub department: String,
    pub owner: String,
    #[serde(default)]
    pub access: Vec<String>,
}

impl FileInfo {
    /// Whether `person` can already open the original: its owner, its
    /// department, or someone it was shared with.
    pub fn has_access(&self, person: &Person) -> bool {
        person.id == self.owner
            || (!person.external && person.department == self.department)
            || self.access.contains(&person.id)
    }
}

/// A file named in the directory (mock data: by its name).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct LabelledFile {
    name: String,
    #[serde(flatten)]
    info: FileInfo,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Directory {
    pub organization: String,
    /// Who is signed in (the sender).
    pub me: String,
    /// The conversation open in Messages, preselected on the sheet.
    pub current: String,
    /// Most recent first.
    pub recent: Vec<String>,
    pub people: Vec<Person>,
    pub conversations: Vec<Conversation>,
    #[serde(default)]
    files: Vec<LabelledFile>,
}

impl Directory {
    pub fn built_in() -> Self {
        Self::parse(BUILT_IN).unwrap_or_else(|_| Self::empty())
    }

    fn empty() -> Self {
        Self {
            organization: String::new(),
            me: String::new(),
            current: String::new(),
            recent: Vec::new(),
            people: Vec::new(),
            conversations: Vec::new(),
            files: Vec::new(),
        }
    }

    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// The installed directory, or the built-in copy.
    pub fn load() -> Self {
        std::fs::read_to_string(Path::new(INSTALLED))
            .ok()
            .and_then(|t| Self::parse(&t).ok())
            .unwrap_or_else(Self::built_in)
    }

    pub fn person(&self, id: &str) -> Option<&Person> {
        self.people.iter().find(|p| p.id == id)
    }

    pub fn conversation(&self, id: &str) -> Option<&Conversation> {
        self.conversations.iter().find(|c| c.id == id)
    }

    pub fn me(&self) -> Option<&Person> {
        self.person(&self.me)
    }

    /// A file's label and department: as listed, or else Internal, owned by
    /// the sender's department (the mock default).
    pub fn file_info(&self, file_name: &str) -> FileInfo {
        self.files
            .iter()
            .find(|f| f.name == file_name)
            .map(|f| f.info.clone())
            .unwrap_or_else(|| FileInfo {
                label: Label::Internal,
                department: self.me().map(|p| p.department.clone()).unwrap_or_default(),
                owner: self.me.clone(),
                access: Vec::new(),
            })
    }

    /// People and conversations whose name matches `query` (any word
    /// start, any case), conversations first. Direct conversations are
    /// found through their person.
    pub fn search(&self, query: &str) -> Vec<&Conversation> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let matches = |name: &str| {
            let lower = name.to_lowercase();
            lower.starts_with(&q) || lower.split([' ', '-', '#']).any(|w| w.starts_with(&q))
        };
        let mut out: Vec<&Conversation> = self
            .conversations
            .iter()
            .filter(|c| c.kind != ConversationKind::Direct && matches(&c.name))
            .collect();
        for c in &self.conversations {
            if c.kind != ConversationKind::Direct {
                continue;
            }
            let other = c.members.iter().find(|m| **m != self.me);
            let person = other.and_then(|id| self.person(id));
            if person.is_some_and(|p| matches(&p.name) || matches(&p.department)) {
                out.push(c);
            }
        }
        out
    }

    /// What a conversation's row says under its name: the person's
    /// department, or the number of members.
    pub fn detail(&self, c: &Conversation) -> String {
        match c.kind {
            ConversationKind::Direct => c
                .members
                .iter()
                .find(|m| **m != self.me)
                .and_then(|id| self.person(id))
                .map(|p| {
                    let mut d = format!("{} department", p.department);
                    if p.director {
                        d.push_str(" · Director");
                    }
                    if p.external {
                        d = format!("{} (partner)", p.department);
                    }
                    d
                })
                .unwrap_or_default(),
            ConversationKind::Announcements => "Announcements".into(),
            ConversationKind::Shared => format!("Shared channel · {} members", c.members.len()),
            ConversationKind::Channel => format!("{} members", c.members.len()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mock_directory_reads_and_holds_together() {
        let d = Directory::built_in();
        assert!(!d.people.is_empty(), "the built-in directory must parse");
        assert!(d.me().is_some());
        assert!(d.conversation(&d.current).is_some());
        for id in &d.recent {
            assert!(d.conversation(id).is_some(), "recent {id}");
        }
        for c in &d.conversations {
            for m in &c.members {
                assert!(d.person(m).is_some(), "{} has unknown member {m}", c.id);
            }
        }
        // Every kind of case the rules know is present for testing.
        assert!(d.people.iter().any(|p| p.director));
        assert!(d.people.iter().any(|p| p.external));
        assert!(d
            .conversations
            .iter()
            .any(|c| c.kind == ConversationKind::Announcements));
    }

    #[test]
    fn files_have_labels_or_the_default() {
        let d = Directory::built_in();
        assert_eq!(d.file_info("Budget 2026.xlsx").label, Label::Confidential);
        assert_eq!(d.file_info("Lease.pdf").label, Label::Restricted);
        let other = d.file_info("holiday.jpg");
        assert_eq!(other.label, Label::Internal);
        assert_eq!(other.owner, d.me);
    }

    #[test]
    fn search_finds_people_and_channels() {
        let d = Directory::built_in();
        let names: Vec<_> = d.search("budg").iter().map(|c| c.id.clone()).collect();
        assert!(names.contains(&"budget-team".to_string()));
        // People are found by name and by department.
        assert!(d.search("lena").iter().any(|c| c.id == "dm-lena"));
        assert!(d.search("engineer").iter().any(|c| c.id == "dm-lena"));
        assert!(d.search("").is_empty());
    }
}
