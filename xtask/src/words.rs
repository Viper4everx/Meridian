//! `cargo xtask words`: which of Amana's words each language file still
//! lacks (D101). The words are every `t("...")` and `tf("...")` in the
//! code; the language files are `system/lang/*.toml`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

/// Every English text inside `t("...")` or `tf("...")` under `dir`.
pub fn used_words(dir: &Path) -> Result<BTreeSet<String>> {
    let mut found = BTreeSet::new();
    walk(dir, &mut found)?;
    Ok(found)
}

fn walk(dir: &Path, found: &mut BTreeSet<String>) -> Result<()> {
    for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            walk(&path, found)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            let code = fs::read_to_string(&path)?;
            // Only files that use Amana's words (other code has its own
            // little `t(...)` helpers, in tests for example).
            if code.contains("words::{") || code.contains("words::t") || code.contains("words::word") {
                // Not the tests at the bottom (they use made-up words).
                let code = code.split("#[cfg(test)]").next().unwrap_or_default();
                found.extend(words_in(code));
            }
        }
    }
    Ok(())
}

/// The English texts of the `t("...")` and `tf("...")` calls in `code`.
pub fn words_in(code: &str) -> Vec<String> {
    let mut found = Vec::new();
    for start in ["t(", "tf(", "word("] {
        let mut rest = code;
        while let Some(i) = rest.find(start) {
            // Only a call of its own: not `split("`, `print(\"`...
            let before = rest[..i].chars().last();
            rest = &rest[i + start.len()..];
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            // The text may start on the next line (long sentences).
            let Some(after_quote) = rest.trim_start().strip_prefix('"') else {
                continue;
            };
            if let Some(text) = string_body(after_quote) {
                found.push(text);
            }
        }
    }
    found
}

/// The rest of a Rust string literal (after its opening quote), unescaped.
fn string_body(rest: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                // A line break inside the text: skip it and the next
                // line's indent, as Rust does.
                '\n' => {
                    let rest: String = chars.clone().collect();
                    let skipped = rest.len() - rest.trim_start().len();
                    for _ in 0..rest[..skipped].chars().count() {
                        chars.next();
                    }
                }
                // \u{201c}: a character by its number.
                'u' => {
                    let rest: String = chars.clone().collect();
                    let end = rest.find('}')?;
                    let code = u32::from_str_radix(rest.get(1..end)?, 16).ok()?;
                    out.push(char::from_u32(code)?);
                    for _ in 0..=end {
                        chars.next();
                    }
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// Prints, for each language file, how many words it has and which are
/// missing.
pub fn report(root: &Path) -> Result<()> {
    let used = used_words(&root.join("crates"))?;
    println!("{} words in Amana's code use t(\"...\").", used.len());
    let mut files: Vec<_> = fs::read_dir(root.join("system/lang"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    for path in files {
        let words = meridian_config::words::parse(&fs::read_to_string(&path)?)
            .with_context(|| format!("reading {}", path.display()))?;
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let missing: Vec<_> = used.iter().filter(|w| !words.contains_key(*w)).collect();
        let unused = words.keys().filter(|w| !used.contains(*w)).count();
        println!(
            "{name}: {} of {} translated, {} missing, {unused} no longer used",
            used.len() - missing.len(),
            used.len(),
            missing.len()
        );
        for w in missing.iter().take(20) {
            println!("    missing: {w:?}");
        }
        if missing.len() > 20 {
            println!("    ... and {} more", missing.len() - 20);
        }
    }
    Ok(())
}

/// Adds each word the code uses but a language file lacks to the end of
/// that file, as `"English" = ""` (empty shows English until translated).
pub fn add_missing(root: &Path) -> Result<()> {
    let used = used_words(&root.join("crates"))?;
    for entry in fs::read_dir(root.join("system/lang"))?.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "toml") {
            continue;
        }
        let mut text = fs::read_to_string(&path)?;
        let table: std::collections::HashMap<String, String> = toml::from_str(&text)
            .with_context(|| format!("reading {}", path.display()))?;
        let missing: Vec<_> = used.iter().filter(|w| !table.contains_key(*w)).collect();
        if missing.is_empty() {
            continue;
        }
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str("\n# Not translated yet: fill in the right-hand side.\n");
        for w in missing {
            text.push_str(&format!("{} = \"\"\n", toml_string(w)));
        }
        fs::write(&path, text)?;
    }
    Ok(())
}

/// `text` as a TOML string, with quotes and line breaks escaped.
fn toml_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_strings_are_escaped() {
        assert_eq!(toml_string("Say \"hi\"\n"), "\"Say \\\"hi\\\"\\n\"");
    }

    #[test]
    fn finds_calls_and_skips_lookalikes() {
        let code = r#"text(t("Save")); tf("Delete {name}?", &[]); split("x"); t("Say \"hi\"")"#;
        assert_eq!(words_in(code), ["Save", "Say \"hi\"", "Delete {name}?"]);
        let code = "t(\"Open \\u{201c}x\\u{201d} now \\\n         please\")";
        assert_eq!(words_in(code), ["Open \u{201c}x\u{201d} now please"]);
        assert_eq!(words_in("t(\n    \"Long\",\n)"), ["Long"]);
    }
}
