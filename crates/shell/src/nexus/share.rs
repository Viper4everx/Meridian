//! What "Share in Messages" sends (blueprint section 6), kept in the mock
//! Messages store until Messages exists (Milestone 12): a **card** pointing
//! at the original file (never a copy), and requests for exceptions sent to
//! a file's owner.
//!
//! One JSON object per line in `~/.local/share/meridian/messages/`:
//! `cards.jsonl` and `exception-requests.jsonl`. Message text is never
//! involved: a card holds the file's place, name and label only.

use std::io::Write;
use std::path::{Path, PathBuf};

use meridian_access::{Grant, Label};
use serde::{Deserialize, Serialize};

/// A file card in a conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub conversation: String,
    /// The original file (clicking the card opens this, not a copy).
    pub path: PathBuf,
    pub name: String,
    pub label: Label,
    pub department: String,
    /// For recipients without access: what they may do with this file.
    pub grant: Option<Grant>,
    /// Seconds since 1970.
    pub sent: u64,
}

/// A request to a file's owner to let a conversation see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExceptionRequest {
    pub conversation: String,
    pub path: PathBuf,
    pub owner: String,
    pub reason: String,
    pub asked: u64,
}

/// The mock Messages store's folder.
pub fn store_dir() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(data.join("meridian/messages"))
}

fn append<T: Serialize>(dir: &Path, file: &str, item: &T) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::create_dir_all(dir)?;
    let line = serde_json::to_string(item).map_err(std::io::Error::other)?;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(dir.join(file))?;
    writeln!(f, "{line}")
}

pub fn send(dir: &Path, card: &Card) -> std::io::Result<()> {
    append(dir, "cards.jsonl", card)
}

pub fn ask_exception(dir: &Path, request: &ExceptionRequest) -> std::io::Result<()> {
    append(dir, "exception-requests.jsonl", request)
}

fn read<T: for<'de> Deserialize<'de>>(dir: &Path, file: &str) -> Vec<T> {
    std::fs::read_to_string(dir.join(file))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Every card sent so far, oldest first.
pub fn cards(dir: &Path) -> Vec<Card> {
    read(dir, "cards.jsonl")
}

pub fn exception_requests(dir: &Path) -> Vec<ExceptionRequest> {
    read(dir, "exception-requests.jsonl")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_and_requests_are_kept_in_order() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("meridian-share-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let card = Card {
            conversation: "budget-team".into(),
            path: "/home/a/Documents/Budget 2026.xlsx".into(),
            name: "Budget 2026.xlsx".into(),
            label: Label::Confidential,
            department: "Budget".into(),
            grant: None,
            sent: 1,
        };
        send(&dir, &card)?;
        let second = Card {
            conversation: "dm-lena".into(),
            grant: Some(Grant::ViewOnly),
            sent: 2,
            ..card.clone()
        };
        send(&dir, &second)?;
        assert_eq!(cards(&dir), vec![card.clone(), second]);
        ask_exception(
            &dir,
            &ExceptionRequest {
                conversation: "dm-lena".into(),
                path: card.path.clone(),
                owner: "amina".into(),
                reason: "Confidential: Budget department only".into(),
                asked: 3,
            },
        )?;
        assert_eq!(exception_requests(&dir).len(), 1);
        // Private to the person.
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.join("cards.jsonl"))?
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
