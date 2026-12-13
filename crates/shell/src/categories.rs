//! Categories in the expanded Messages window (D75, your answers): people
//! sort their contacts any way they like ("Family", "Friends", anything).
//!
//! - Made, renamed and deleted only in the expanded window (its menu:
//!   "New category"); the drop-down panel from the top bar stays as it is.
//! - A person can be in several categories. Contacts in none stay under
//!   "Contacts".
//! - Deleting a category only deletes the category: its people go back
//!   under "Contacts".
//! - Kept in the person's own settings folder, on this computer only
//!   (`~/.config/meridian/`), one file for home chat and one for work chat.
//!
//! Rust concept: plain data plus functions, so it's tested without a
//! screen.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use meridian_config::words::t;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    /// The people in it (their ids).
    pub people: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Categories {
    pub list: Vec<Category>,
    next: u64,
}

impl Categories {
    /// Adds a category; refuses an empty name. Returns its id.
    pub fn add(&mut self, name: &str, people: &[String]) -> Result<String, &'static str> {
        let name = name.trim();
        if name.is_empty() {
            return Err(t("Give the category a name."));
        }
        self.next += 1;
        let id = format!("c{}", self.next);
        self.list.push(Category {
            id: id.clone(),
            name: name.to_string(),
            people: people.to_vec(),
        });
        Ok(id)
    }

    /// Renames a category and sets who is in it.
    pub fn change(&mut self, id: &str, name: &str, people: &[String]) -> Result<(), &'static str> {
        let name = name.trim();
        if name.is_empty() {
            return Err(t("Give the category a name."));
        }
        let c = self
            .list
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or(t("That category is gone."))?;
        c.name = name.to_string();
        c.people = people.to_vec();
        Ok(())
    }

    /// Deletes a category (its people stay contacts).
    pub fn delete(&mut self, id: &str) {
        self.list.retain(|c| c.id != id);
    }

    pub fn get(&self, id: &str) -> Option<&Category> {
        self.list.iter().find(|c| c.id == id)
    }

    /// The categories by name.
    pub fn sorted(&self) -> Vec<&Category> {
        let mut out: Vec<&Category> = self.list.iter().collect();
        out.sort_by_key(|c| c.name.to_lowercase());
        out
    }

    /// Whether someone is in any category.
    pub fn sorted_somewhere(&self, person: &str) -> bool {
        self.list
            .iter()
            .any(|c| c.people.iter().any(|p| p == person))
    }

    fn file(work: bool) -> Option<PathBuf> {
        let dir = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(dir.join("meridian").join(if work {
            "message-categories-work.json"
        } else {
            "message-categories.json"
        }))
    }

    /// The person's categories (none yet: empty).
    pub fn load(work: bool) -> Self {
        Self::file(work)
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, work: bool) -> std::io::Result<()> {
        let Some(f) = Self::file(work) else {
            return Ok(());
        };
        if let Some(dir) = f.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(f, serde_json::to_string_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn make_rename_delete() {
        let mut c = Categories::default();
        assert!(c.add("  ", &[]).is_err());
        let family = c.add("Family", &ids(&["ada", "ben"])).unwrap_or_default();
        let friends = c.add("Friends", &ids(&["ben"])).unwrap_or_default();
        // Ben is in both.
        assert!(c.sorted_somewhere("ben"));
        assert!(!c.sorted_somewhere("cat"));
        assert_eq!(
            c.change(&friends, "Close friends", &ids(&["ben", "cat"])),
            Ok(())
        );
        assert_eq!(
            c.get(&friends).map(|x| x.name.as_str()),
            Some("Close friends")
        );
        assert!(c.change(&friends, "", &[]).is_err());
        assert_eq!(
            c.sorted()
                .iter()
                .map(|x| x.name.as_str())
                .collect::<Vec<_>>(),
            ["Close friends", "Family"]
        );
        // Deleting a category: Ada is in none now.
        c.delete(&family);
        assert!(!c.sorted_somewhere("ada"));
        assert!(c.sorted_somewhere("ben"));
        // A new one never reuses an old id.
        let again = c.add("Family", &[]).unwrap_or_default();
        assert_ne!(again, family);
        let back: Categories = serde_json::from_str(&serde_json::to_string(&c).unwrap_or_default())
            .unwrap_or_default();
        assert_eq!(back, c);
    }
}
