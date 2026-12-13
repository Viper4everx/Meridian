//! Folder colours (your request, decision D37): right-click a folder in
//! Nexus and pick a colour. Each choice is remembered by the folder's path
//! in `~/.config/meridian/folder-colors.toml`; renaming or moving a folder
//! in Nexus keeps its colour.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use meridian_config::words::word;

/// The colours offered, by name. "Default" (no entry) is the theme's purple.
pub const PALETTE: [(&str, (u8, u8, u8)); 8] = [
    (word("Blue"), (0x3B, 0x82, 0xF6)),
    (word("Teal"), (0x14, 0xB8, 0xA6)),
    (word("Green"), (0x22, 0xC5, 0x5E)),
    (word("Yellow"), (0xEA, 0xB3, 0x08)),
    (word("Orange"), (0xF9, 0x73, 0x16)),
    (word("Red"), (0xEF, 0x44, 0x44)),
    (word("Pink"), (0xEC, 0x48, 0x99)),
    (word("Grey"), (0x6B, 0x72, 0x80)),
];

/// A colour's RGB by name (any capitals); None for unknown names.
pub fn rgb(name: &str) -> Option<(u8, u8, u8)> {
    PALETTE
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, c)| *c)
}

#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FolderColors {
    /// Folder path → colour name.
    #[serde(default)]
    folders: BTreeMap<String, String>,
}

const FILE: &str = "folder-colors.toml";

impl FolderColors {
    /// Reads the saved colours from `dir` (none if the file is missing or
    /// unreadable).
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(FILE))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        std::fs::write(dir.join(FILE), text)
    }

    /// The folder's colour name, if one was chosen.
    pub fn name(&self, folder: &Path) -> Option<&str> {
        self.folders
            .get(&folder.to_string_lossy().into_owned())
            .map(String::as_str)
            .filter(|n| rgb(n).is_some())
    }

    /// The folder's colour, if one was chosen.
    pub fn get(&self, folder: &Path) -> Option<(u8, u8, u8)> {
        self.name(folder).and_then(rgb)
    }

    /// Sets a folder's colour; None (or an unknown name) goes back to the
    /// default.
    pub fn set(&mut self, folder: &Path, name: Option<&str>) {
        let key = folder.to_string_lossy().into_owned();
        match name.and_then(|n| PALETTE.iter().find(|(p, _)| p.eq_ignore_ascii_case(n))) {
            Some((n, _)) => {
                self.folders.insert(key, (*n).to_string());
            }
            None => {
                self.folders.remove(&key);
            }
        }
    }

    /// A folder was renamed or moved: it and the folders inside it keep
    /// their colours at the new place. Returns whether anything changed.
    pub fn moved(&mut self, from: &Path, to: &Path) -> bool {
        let changes: Vec<(String, PathBuf)> = self
            .folders
            .keys()
            .filter_map(|k| {
                let p = Path::new(k);
                p.strip_prefix(from).ok().map(|rest| {
                    let new = if rest.as_os_str().is_empty() {
                        to.to_path_buf()
                    } else {
                        to.join(rest)
                    };
                    (k.clone(), new)
                })
            })
            .collect();
        for (old, new) in &changes {
            if let Some(c) = self.folders.remove(old) {
                self.folders.insert(new.to_string_lossy().into_owned(), c);
            }
        }
        !changes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_and_reset() {
        let mut c = FolderColors::default();
        let f = Path::new("/h/Documents/Taxes");
        assert_eq!(c.get(f), None);
        c.set(f, Some("orange"));
        assert_eq!(c.name(f), Some("Orange"));
        assert_eq!(c.get(f), Some((0xF9, 0x73, 0x16)));
        c.set(f, Some("vaporwave"));
        assert_eq!(c.get(f), None, "unknown names go back to the default");
        c.set(f, Some("Teal"));
        c.set(f, None);
        assert_eq!(c.get(f), None);
    }

    #[test]
    fn renaming_and_moving_keep_colours() {
        let mut c = FolderColors::default();
        c.set(Path::new("/h/Docs/Work"), Some("Blue"));
        c.set(Path::new("/h/Docs/Work/2026"), Some("Red"));
        c.set(Path::new("/h/Docs/Workshop"), Some("Green"));
        assert!(c.moved(Path::new("/h/Docs/Work"), Path::new("/h/Archive/Job")));
        assert_eq!(c.name(Path::new("/h/Archive/Job")), Some("Blue"));
        assert_eq!(c.name(Path::new("/h/Archive/Job/2026")), Some("Red"));
        // A folder whose name merely starts the same way is not inside it.
        assert_eq!(c.name(Path::new("/h/Docs/Workshop")), Some("Green"));
        assert_eq!(c.name(Path::new("/h/Docs/Work")), None);
        assert!(!c.moved(Path::new("/h/Nothing"), Path::new("/h/Else")));
    }

    #[test]
    fn saved_and_read_back() {
        let dir = std::env::temp_dir().join(format!("meridian-colors-{}", std::process::id()));
        let mut c = FolderColors::default();
        c.set(Path::new("/h/Music/Live \"2025\""), Some("Pink"));
        c.save(&dir).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(FolderColors::load(&dir), c);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(FolderColors::load(&dir), FolderColors::default());
    }
}
