//! Who may receive a file in Messages (blueprint section 6, "Share in
//! Messages", Milestone 11). The rules live here, in one place, with tests:
//!
//! * **Internal**: anyone in the organization.
//! * **Confidential**: the owning department, plus directors.
//! * **Restricted**: nobody; the sheet explains why.
//! * **Announcements** channels can't receive files.
//!
//! A conversation may receive a file only if every member may. Someone who
//! may see a file but has no access to it yet gets it "View only" or "Can
//! edit", for this file only.
//!
//! The people, departments and conversations come from a **mock
//! directory** ([`Directory`]) until a real one exists.

pub mod directory;

pub use directory::{Conversation, ConversationKind, Directory, FileInfo, Person};

/// A file's sensitivity label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Label {
    Internal,
    Confidential,
    Restricted,
}

impl Label {
    pub fn name(self) -> &'static str {
        match self {
            Label::Internal => "Internal",
            Label::Confidential => "Confidential",
            Label::Restricted => "Restricted",
        }
    }
}

/// What the share sheet shows for one person or conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// May receive it, and already has access to the original.
    Allowed,
    /// May receive it but has no access yet: the sender chooses View only
    /// or Can edit, for this file only.
    NeedsGrant,
    /// Greyed out, with the reason shown ("Confidential: Budget department
    /// only"). `exception`: an exception may be asked of the file's owner.
    Denied { reason: String, exception: bool },
}

impl Decision {
    pub fn allowed(&self) -> bool {
        !matches!(self, Decision::Denied { .. })
    }
}

/// Why a Restricted file can't be shared at all (shown on the sheet).
pub const RESTRICTED_EXPLAINED: &str =
    "Restricted files can't be shared in Messages. Ask the file's owner if someone needs it.";

/// The label rule for one person.
fn label_allows(file: &FileInfo, person: &Person) -> Result<(), String> {
    match file.label {
        Label::Restricted => Err("Restricted: can't be shared".into()),
        Label::Internal if person.external => {
            Err("Internal: people in the organization only".into())
        }
        Label::Internal => Ok(()),
        Label::Confidential if person.external => {
            Err(format!("Confidential: {} department only", file.department))
        }
        Label::Confidential if person.department == file.department || person.director => Ok(()),
        Label::Confidential => Err(format!("Confidential: {} department only", file.department)),
    }
}

/// May `person` receive `file`?
pub fn for_person(file: &FileInfo, person: &Person) -> Decision {
    match label_allows(file, person) {
        Err(reason) => Decision::Denied {
            // Nothing can make a Restricted file shareable.
            exception: file.label != Label::Restricted,
            reason,
        },
        Ok(()) if file.has_access(person) => Decision::Allowed,
        Ok(()) => Decision::NeedsGrant,
    }
}

/// May `conversation` receive `file`? Every member must be allowed.
pub fn for_conversation(file: &FileInfo, conversation: &Conversation, dir: &Directory) -> Decision {
    if conversation.kind == ConversationKind::Announcements {
        return Decision::Denied {
            reason: "Announcements channels can't receive files".into(),
            exception: false,
        };
    }
    if file.label == Label::Restricted {
        return Decision::Denied {
            reason: "Restricted: can't be shared".into(),
            exception: false,
        };
    }
    let mut first_reason = None;
    let mut refused = 0;
    let mut needs_grant = false;
    for member in conversation.members.iter().filter_map(|id| dir.person(id)) {
        // The sender is in their own conversations; their access is known.
        if member.id == dir.me {
            continue;
        }
        match for_person(file, member) {
            Decision::Denied { reason, .. } => {
                refused += 1;
                first_reason.get_or_insert(reason);
            }
            Decision::NeedsGrant => needs_grant = true,
            Decision::Allowed => {}
        }
    }
    match first_reason {
        Some(reason) if conversation.kind == ConversationKind::Direct => Decision::Denied {
            reason,
            exception: true,
        },
        Some(reason) => Decision::Denied {
            reason: if refused == 1 {
                format!("{reason} · 1 member can't see it")
            } else {
                format!("{reason} · {refused} members can't see it")
            },
            exception: true,
        },
        None if needs_grant => Decision::NeedsGrant,
        None => Decision::Allowed,
    }
}

/// How someone without access may use the file, for this file only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Grant {
    ViewOnly,
    CanEdit,
}

impl Grant {
    pub fn name(self) -> &'static str {
        match self {
            Grant::ViewOnly => "View only",
            Grant::CanEdit => "Can edit",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> Directory {
        Directory::built_in()
    }

    fn file(label: Label, department: &str) -> FileInfo {
        FileInfo {
            label,
            department: department.into(),
            owner: "amina".into(),
            access: Vec::new(),
        }
    }

    fn person<'a>(d: &'a Directory, id: &str) -> &'a Person {
        d.person(id)
            .unwrap_or_else(|| panic!("{id} missing from the mock directory"))
    }

    fn conv<'a>(d: &'a Directory, id: &str) -> &'a Conversation {
        d.conversation(id)
            .unwrap_or_else(|| panic!("{id} missing from the mock directory"))
    }

    #[test]
    fn internal_files_go_to_anyone_in_the_organization() {
        let d = dir();
        let f = file(Label::Internal, "Budget");
        assert!(for_person(&f, person(&d, "ravi")).allowed());
        assert!(for_person(&f, person(&d, "lena")).allowed());
        assert_eq!(
            for_person(&f, person(&d, "partner")),
            Decision::Denied {
                reason: "Internal: people in the organization only".into(),
                exception: true
            }
        );
    }

    #[test]
    fn confidential_files_go_to_the_department_and_directors() {
        let d = dir();
        let f = file(Label::Confidential, "Budget");
        // Same department (amina owns it; ravi works in Budget).
        assert!(for_person(&f, person(&d, "ravi")).allowed());
        // A director from another department.
        assert!(for_person(&f, person(&d, "grace")).allowed());
        // Someone else: greyed out with the blueprint's reason.
        assert_eq!(
            for_person(&f, person(&d, "lena")),
            Decision::Denied {
                reason: "Confidential: Budget department only".into(),
                exception: true
            }
        );
    }

    #[test]
    fn restricted_files_go_to_nobody_and_allow_no_exception() {
        let d = dir();
        let f = file(Label::Restricted, "Legal");
        for p in &d.people {
            assert_eq!(
                for_person(&f, p),
                Decision::Denied {
                    reason: "Restricted: can't be shared".into(),
                    exception: false
                }
            );
        }
        for c in &d.conversations {
            assert!(!for_conversation(&f, c, &d).allowed());
        }
    }

    #[test]
    fn announcements_never_receive_files() {
        let d = dir();
        let f = file(Label::Internal, "Budget");
        assert_eq!(
            for_conversation(&f, conv(&d, "announcements"), &d),
            Decision::Denied {
                reason: "Announcements channels can't receive files".into(),
                exception: false
            }
        );
    }

    #[test]
    fn a_conversation_needs_every_member() {
        let d = dir();
        let f = file(Label::Confidential, "Budget");
        // Only Budget people (and amina herself).
        assert!(for_conversation(&f, conv(&d, "budget-team"), &d).allowed());
        // A mixed project channel: one member from Engineering.
        match for_conversation(&f, conv(&d, "project-atlas"), &d) {
            Decision::Denied { reason, exception } => {
                assert_eq!(
                    reason,
                    "Confidential: Budget department only · 1 member can't see it"
                );
                assert!(exception);
            }
            other => panic!("expected refusal, got {other:?}"),
        }
        // A direct message reads like the person.
        match for_conversation(&f, conv(&d, "dm-lena"), &d) {
            Decision::Denied { reason, .. } => {
                assert_eq!(reason, "Confidential: Budget department only");
            }
            other => panic!("expected refusal, got {other:?}"),
        }
    }

    #[test]
    fn people_without_access_need_a_grant() {
        let d = dir();
        // Internal, from Budget: Budget people have access; Engineering may
        // see it but needs View only or Can edit.
        let f = file(Label::Internal, "Budget");
        assert_eq!(for_person(&f, person(&d, "ravi")), Decision::Allowed);
        assert_eq!(for_person(&f, person(&d, "lena")), Decision::NeedsGrant);
        // Named access counts too.
        let shared = FileInfo {
            access: vec!["lena".into()],
            ..f.clone()
        };
        assert_eq!(for_person(&shared, person(&d, "lena")), Decision::Allowed);
        assert_eq!(
            for_conversation(&f, conv(&d, "project-atlas"), &d),
            Decision::NeedsGrant
        );
    }

    #[test]
    fn labels_have_names() {
        assert_eq!(Label::Confidential.name(), "Confidential");
        assert_eq!(Grant::ViewOnly.name(), "View only");
    }
}
