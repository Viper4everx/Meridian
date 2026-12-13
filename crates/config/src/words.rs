//! Amana's words in the person's language (D101).
//!
//! Every bit of text Amana shows is written in English in the code, inside
//! `t("...")`. The English is also the key: each language has one file,
//! `/usr/share/meridian/lang/<code>.toml`, with lines like
//!
//! ```toml
//! "Save" = "Speichern"
//! "Delete {name} forever?" = "{name} endgültig löschen?"
//! ```
//!
//! A language without a file, or a word missing from one, shows the
//! English, so nothing is ever blank. Words with something filled in use
//! `tf("Delete {name} forever?", &[("name", &name)])` (any text or number); the translation must
//! keep the same `{name}` marks (a test checks this).
//!
//! The language is read once, when a program starts, from `LC_ALL`,
//! `LC_MESSAGES` or `LANG` (Settings → Language sets these; programs that
//! stay open are started again after a change).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Where the language files are installed.
pub const LANG_DIR: &str = "/usr/share/meridian/lang";

/// The words of the chosen language, loaded once.
static WORDS: OnceLock<HashMap<String, &'static str>> = OnceLock::new();

/// `english` in the person's language (or English when there's no
/// translation).
pub fn t(english: &'static str) -> &'static str {
    words().get(english).copied().unwrap_or(english)
}

/// Marks `english` as one of Amana's words without translating it yet:
/// for lists written once (`const`), which are translated where they are
/// shown, with `t(...)`. (`cargo xtask words` finds these too.)
pub const fn word(english: &'static str) -> &'static str {
    english
}

/// Like [`t`], then fills in each `{mark}` with its value (any text or
/// number).
pub fn tf(english: &'static str, values: &[(&str, &(dyn std::fmt::Display + Sync))]) -> String {
    let values: Vec<(&str, String)> = values.iter().map(|(m, v)| (*m, v.to_string())).collect();
    let values: Vec<(&str, &str)> = values.iter().map(|(m, v)| (*m, v.as_str())).collect();
    fill(t(english), &values)
}

/// Fills in `{mark}`s.
pub fn fill(pattern: &str, values: &[(&str, &str)]) -> String {
    let mut out = pattern.to_string();
    for (mark, value) in values {
        out = out.replace(&format!("{{{mark}}}"), value);
    }
    out
}

fn words() -> &'static HashMap<String, &'static str> {
    WORDS.get_or_init(|| {
        let dir = std::env::var_os("MERIDIAN_LANG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(LANG_DIR));
        load(&dir, &language_tag())
    })
}

/// The language setting, such as "de_DE.UTF-8" (empty when unset).
pub fn language_tag() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()))
        .unwrap_or_default()
}

/// The files to try for a language setting, most exact first:
/// "pt_BR.UTF-8" → ["pt_BR", "pt"].
pub fn file_names(tag: &str) -> Vec<String> {
    let base = tag.split(['.', '@']).next().unwrap_or_default();
    let mut names = Vec::new();
    if base.is_empty() || base == "C" || base == "POSIX" {
        return names;
    }
    names.push(base.to_string());
    if let Some((language, _country)) = base.split_once('_') {
        names.push(language.to_string());
    }
    names
}

/// Loads the first language file that exists for `tag`. The words are kept
/// for as long as the program runs.
pub fn load(dir: &Path, tag: &str) -> HashMap<String, &'static str> {
    for name in file_names(tag) {
        let Ok(text) = std::fs::read_to_string(dir.join(format!("{name}.toml"))) else {
            continue;
        };
        match parse(&text) {
            Ok(words) => {
                return words
                    .into_iter()
                    .map(|(k, v)| (k, &*Box::leak(v.into_boxed_str())))
                    .collect();
            }
            Err(e) => {
                eprintln!("a language file could not be read ({name}): {e}");
                return HashMap::new();
            }
        }
    }
    HashMap::new()
}

/// Reads a language file: English = translation. Empty translations are
/// left out (they show English).
pub fn parse(text: &str) -> Result<HashMap<String, String>, toml::de::Error> {
    let table: HashMap<String, String> = toml::from_str(text)?;
    Ok(table.into_iter().filter(|(_, v)| !v.trim().is_empty()).collect())
}

/// The `{marks}` in a text, sorted.
pub fn marks(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) => {
                found.push(after[..end].to_string());
                rest = &after[end + 1..];
            }
            None => break,
        }
    }
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_exact_file_comes_first() {
        assert_eq!(file_names("pt_BR.UTF-8"), ["pt_BR", "pt"]);
        assert_eq!(file_names("de"), ["de"]);
        assert_eq!(file_names("sr_RS@latin"), ["sr_RS", "sr"]);
        assert!(file_names("C.UTF-8").is_empty());
        assert!(file_names("").is_empty());
    }

    #[test]
    fn marks_are_filled_in() {
        assert_eq!(
            fill("{name} endgültig löschen?", &[("name", "Notes")]),
            "Notes endgültig löschen?"
        );
        assert_eq!(marks("{b} and {a}"), ["a", "b"]);
    }

    type Outcome = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn empty_translations_show_english() -> Outcome {
        let words = parse("\"Save\" = \"\"\n\"Open\" = \"Öffnen\"\n")?;
        assert!(!words.contains_key("Save"));
        assert_eq!(words.get("Open").map(String::as_str), Some("Öffnen"));
        Ok(())
    }

    #[test]
    fn a_country_falls_back_to_its_language() -> Outcome {
        let dir = std::env::temp_dir().join(format!("meridian-words-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("de.toml"), "\"Save\" = \"Speichern\"\n")?;
        let words = load(&dir, "de_AT.UTF-8");
        assert_eq!(words.get("Save").copied(), Some("Speichern"));
        assert!(load(&dir, "fr_FR.UTF-8").is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    /// Every language file in the project reads, and each translation keeps
    /// its English's `{marks}` (a missing mark would lose a name or number).
    #[test]
    fn the_language_files_are_sound() -> Outcome {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../system/lang");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Ok(());
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "toml") {
                continue;
            }
            let words = parse(&std::fs::read_to_string(&path)?)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            for (english, translated) in &words {
                assert_eq!(
                    marks(english),
                    marks(translated),
                    "{}: \"{english}\" and its translation have different {{marks}}",
                    path.display()
                );
            }
        }
        Ok(())
    }
}
