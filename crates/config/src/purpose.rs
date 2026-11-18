//! What the computer is for: personal or organization use.
//!
//! Chosen in the installer and stored in `/etc/meridian/purpose.toml`
//! (decision D15). Organization computers record important actions in the
//! audit log and follow IT policy; personal computers do neither.
//!
//! The file looks like this:
//!
//! ```toml
//! purpose = "organization"
//! ```

use std::fmt;
use std::path::Path;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Where the purpose is stored on an installed computer.
pub const PURPOSE_FILE: &str = "/etc/meridian/purpose.toml";

/// What the computer is for.
///
/// Rust concept: `#[serde(rename_all = "lowercase")]` makes the words in the
/// file `personal` and `organization`, matching the names people see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Purpose {
    /// A computer for one person or a household. Nothing is recorded, and
    /// IT policy files have no effect. The default.
    #[default]
    Personal,
    /// A computer enrolled by a company, agency or school.
    Organization,
}

impl Purpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Purpose::Personal => "personal",
            Purpose::Organization => "organization",
        }
    }

    pub fn is_organization(self) -> bool {
        self == Purpose::Organization
    }
}

impl fmt::Display for Purpose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The error when a word is neither "personal" nor "organization".
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("\"{0}\" is not a purpose; use \"personal\" or \"organization\"")]
pub struct BadPurpose(pub String);

impl FromStr for Purpose {
    type Err = BadPurpose;

    fn from_str(word: &str) -> Result<Self, Self::Err> {
        match word.trim() {
            "personal" => Ok(Purpose::Personal),
            "organization" => Ok(Purpose::Organization),
            other => Err(BadPurpose(other.to_string())),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct PurposeFile {
    purpose: Purpose,
}

/// How reading the purpose file went. The purpose is always usable; the
/// note says whether something was odd, so callers can log it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PurposeNote {
    /// The file was read.
    Read,
    /// There is no file: a live session, or installed before Milestone 3.
    NoFile,
    /// The file exists but could not be understood. Treated as personal, so
    /// a damaged file never turns recording on by surprise.
    Unreadable(String),
}

/// Reads the purpose. A missing or damaged file means personal.
pub fn read_purpose(path: &Path) -> (Purpose, PurposeNote) {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return (Purpose::Personal, PurposeNote::NoFile)
        }
        Err(err) => return (Purpose::Personal, PurposeNote::Unreadable(err.to_string())),
    };
    match toml::from_str::<PurposeFile>(&text) {
        Ok(file) => (file.purpose, PurposeNote::Read),
        Err(err) => (Purpose::Personal, PurposeNote::Unreadable(err.to_string())),
    }
}

/// The file's contents for a purpose, with a comment for whoever opens it.
pub fn purpose_file_text(purpose: Purpose) -> String {
    format!(
        "# What this computer is for: \"personal\" or \"organization\".\n\
         # Chosen in the installer. Change it with: meridianctl purpose\n\
         # (needs the administrator password; the change is recorded).\n\
         purpose = \"{purpose}\"\n"
    )
}

/// Writes the purpose file safely: to a temporary file first, then renamed
/// into place, so a power cut never leaves a half-written file.
pub fn write_purpose(path: &Path, purpose: Purpose) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("toml.new");
    {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(purpose_file_text(purpose).as_bytes())?;
        file.sync_all()?;
    }
    std::fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("meridian-purpose-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn missing_file_means_personal() {
        let dir = temp_dir("missing");
        assert_eq!(
            read_purpose(&dir.join("purpose.toml")),
            (Purpose::Personal, PurposeNote::NoFile)
        );
    }

    #[test]
    fn written_purpose_reads_back() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("purpose.toml");
        for purpose in [Purpose::Organization, Purpose::Personal] {
            write_purpose(&path, purpose).ok();
            assert_eq!(read_purpose(&path), (purpose, PurposeNote::Read));
        }
    }

    #[test]
    fn damaged_file_means_personal() {
        let dir = temp_dir("damaged");
        let path = dir.join("purpose.toml");
        std::fs::write(&path, "purpose = \"government\"\n").ok();
        let (purpose, note) = read_purpose(&path);
        assert_eq!(purpose, Purpose::Personal);
        assert!(matches!(note, PurposeNote::Unreadable(_)));
    }

    #[test]
    fn words_convert_both_ways() {
        assert_eq!("organization".parse(), Ok(Purpose::Organization));
        assert_eq!(" personal\n".parse(), Ok(Purpose::Personal));
        assert!("work".parse::<Purpose>().is_err());
        assert_eq!(Purpose::Organization.to_string(), "organization");
    }
}
