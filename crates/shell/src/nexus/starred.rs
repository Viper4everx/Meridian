//! Starred (your request, decision D38): folders and files a person stars
//! in Nexus, listed together at the top of the sidebar for quick access.
//! Starring only remembers where the item is (in
//! `~/.config/meridian/starred.toml`); nothing is copied or moved.
//! Renaming or moving an item in Nexus keeps its star.

use std::path::{Path, PathBuf};

use super::files::{self, Entry};

#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Starred {
    #[serde(default)]
    items: Vec<String>,
}

const FILE: &str = "starred.toml";

impl Starred {
    /// Reads the starred items from `dir` (none if the file is missing or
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

    pub fn contains(&self, path: &Path) -> bool {
        let key = path.to_string_lossy();
        self.items.iter().any(|i| *i == key)
    }

    /// Stars or unstars an item.
    pub fn set(&mut self, path: &Path, starred: bool) {
        let key = path.to_string_lossy().into_owned();
        self.items.retain(|i| *i != key);
        if starred {
            self.items.push(key);
        }
    }

    /// An item was renamed or moved: it (and starred items inside a moved
    /// folder) keep their stars at the new place. Returns whether anything
    /// changed.
    pub fn moved(&mut self, from: &Path, to: &Path) -> bool {
        let mut changed = false;
        for item in &mut self.items {
            let new = match Path::new(item.as_str()).strip_prefix(from) {
                Ok(rest) if rest.as_os_str().is_empty() => to.to_path_buf(),
                Ok(rest) => to.join(rest),
                Err(_) => continue,
            };
            *item = new.to_string_lossy().into_owned();
            changed = true;
        }
        changed
    }

    /// The starred items that are there now, folders first, then by name.
    /// Items that are missing (in the Trash, on a drive that isn't
    /// connected) are left out but stay starred, so they come back.
    pub fn entries(&self) -> Vec<Entry> {
        let mut out: Vec<Entry> = self
            .items
            .iter()
            .filter_map(|i| Entry::of(&PathBuf::from(i)).ok())
            .collect();
        files::sort(&mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn star_and_unstar() {
        let mut s = Starred::default();
        let p = Path::new("/h/Documents/Lease.pdf");
        assert!(!s.contains(p));
        s.set(p, true);
        s.set(p, true);
        assert!(s.contains(p));
        assert_eq!(s.items.len(), 1, "starring twice keeps one star");
        s.set(p, false);
        assert!(!s.contains(p));
    }

    #[test]
    fn renaming_and_moving_keep_stars() {
        let mut s = Starred::default();
        s.set(Path::new("/h/Docs/Work"), true);
        s.set(Path::new("/h/Docs/Work/plan.txt"), true);
        s.set(Path::new("/h/Docs/Workshop"), true);
        assert!(s.moved(Path::new("/h/Docs/Work"), Path::new("/h/Job")));
        assert!(s.contains(Path::new("/h/Job")));
        assert!(s.contains(Path::new("/h/Job/plan.txt")));
        assert!(s.contains(Path::new("/h/Docs/Workshop")));
        assert!(!s.contains(Path::new("/h/Docs/Work")));
        assert!(!s.moved(Path::new("/h/None"), Path::new("/h/Other")));
    }

    #[test]
    fn lists_what_is_there_and_keeps_the_rest() {
        let dir = std::env::temp_dir().join(format!("meridian-starred-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("b folder")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(dir.join("a.txt"), "x").unwrap_or_else(|e| panic!("{e}"));
        let mut s = Starred::default();
        s.set(&dir.join("a.txt"), true);
        s.set(&dir.join("gone.txt"), true);
        s.set(&dir.join("b folder"), true);
        let names: Vec<String> = s.entries().into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["b folder", "a.txt"]);
        assert!(s.contains(&dir.join("gone.txt")));
        // Saved and read back.
        s.save(&dir).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(Starred::load(&dir), s);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
