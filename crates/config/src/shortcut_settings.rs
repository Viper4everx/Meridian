//! Reading and writing the shortcut settings (Milestone 8):
//!
//! * `[shortcuts]`: the system shortcuts people changed (`all_apps = "…"`);
//! * `[custom_shortcuts] list`: the person's own shortcuts;
//! * `[it_shortcuts] list`: IT's shortcuts (organization computers only;
//!   people cannot write this section).
//!
//! Only plain text comes out of here; the rules for what the text may say
//! live in `meridian-wm` (shortcuts.rs).

use crate::settings::Layers;

/// One custom or IT shortcut as stored: four pieces of text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoredShortcut {
    pub name: String,
    /// "app", "file" or "web".
    pub opens: String,
    pub target: String,
    pub keys: String,
}

/// The keys chosen for a system shortcut, if it is in the settings.
pub fn system_keys(layers: &Layers, id: &str) -> Option<String> {
    layers
        .get("shortcuts", id)
        .and_then(|e| e.value.as_str().map(str::to_string))
}

/// The person's custom shortcuts. Entries that are not tables of text are
/// skipped.
pub fn custom(layers: &Layers) -> Vec<StoredShortcut> {
    list(layers, "custom_shortcuts")
}

/// IT's shortcuts. Read only from IT policy: on personal computers policy is
/// not read at all, and people cannot write this section.
pub fn it(layers: &Layers) -> Vec<StoredShortcut> {
    match layers.get("it_shortcuts", "list") {
        Some(e) if e.source == crate::settings::Source::Policy => list(layers, "it_shortcuts"),
        _ => Vec::new(),
    }
}

fn list(layers: &Layers, section: &str) -> Vec<StoredShortcut> {
    let Some(effective) = layers.get(section, "list") else {
        return Vec::new();
    };
    let Some(items) = effective.value.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let table = item.as_table()?;
            let text = |k: &str| {
                table
                    .get(k)
                    .and_then(toml::Value::as_str)
                    .map(str::to_string)
            };
            Some(StoredShortcut {
                name: text("name").unwrap_or_default(),
                opens: text("opens")?,
                target: text("target")?,
                keys: text("keys")?,
            })
        })
        .collect()
}

/// The list as TOML text, for the settings service's Set call.
pub fn list_text(items: &[StoredShortcut]) -> String {
    let array: Vec<toml::Value> = items
        .iter()
        .map(|s| {
            let mut t = toml::Table::new();
            t.insert("name".into(), toml::Value::String(s.name.clone()));
            t.insert("opens".into(), toml::Value::String(s.opens.clone()));
            t.insert("target".into(), toml::Value::String(s.target.clone()));
            t.insert("keys".into(), toml::Value::String(s.keys.clone()));
            toml::Value::Table(t)
        })
        .collect();
    toml::Value::Array(array).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> toml::Table {
        text.parse().unwrap_or_else(|e| panic!("{e}"))
    }

    fn defaults() -> Vec<(&'static str, toml::Table)> {
        vec![
            ("shortcuts", table("all_apps = \"Ctrl+Alt+D\"")),
            ("custom_shortcuts", table("list = []")),
            ("it_shortcuts", table("list = []")),
        ]
    }

    #[test]
    fn custom_shortcuts_round_trip() {
        let items = vec![StoredShortcut {
            name: "Open VLC".into(),
            opens: "app".into(),
            target: "vlc.desktop".into(),
            keys: "Ctrl+Alt+P".into(),
        }];
        let text = list_text(&items);
        let user = table(&format!("list = {text}"));
        let layers = Layers::from_tables(&defaults(), None, &[("custom_shortcuts", user)]);
        assert_eq!(custom(&layers), items);
        // A broken entry is skipped, the others kept.
        let user = table(
            "list = [ { opens = \"app\" }, { opens = \"web\", target = \"example.org\", keys = \"Ctrl+Alt+E\" }, 5 ]",
        );
        let layers = Layers::from_tables(&defaults(), None, &[("custom_shortcuts", user)]);
        assert_eq!(custom(&layers).len(), 1);
    }

    #[test]
    fn it_shortcuts_come_only_from_policy() {
        let policy = table(
            "[it_shortcuts]\nlist = [ { name = \"Open the intranet\", opens = \"web\", target = \"https://intranet.example.org\", keys = \"Ctrl+Alt+I\" } ]",
        );
        let layers = Layers::from_tables(&defaults(), Some(&policy), &[]);
        assert_eq!(it(&layers).len(), 1);
        assert_eq!(it(&layers)[0].name, "Open the intranet");
        // Without policy (personal computer) there are none.
        let layers = Layers::from_tables(&defaults(), None, &[]);
        assert!(it(&layers).is_empty());
        assert!(crate::settings::SYSTEM_ONLY_SECTIONS.contains(&"it_shortcuts"));
    }

    #[test]
    fn system_keys_follow_the_layers() {
        let layers = Layers::from_tables(
            &defaults(),
            None,
            &[("shortcuts", table("all_apps = \"Ctrl+Alt+Y\""))],
        );
        assert_eq!(
            system_keys(&layers, "all_apps").as_deref(),
            Some("Ctrl+Alt+Y")
        );
        assert_eq!(system_keys(&layers, "nothing"), None);
    }
}
