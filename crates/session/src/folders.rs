//! The person's standard folders (freedesktop "XDG user directories"), with
//! no Desktop folder (blueprint 4.5b): apps that save "to the Desktop" save
//! to Documents instead.
//!
//! The settings live in `~/.config/user-dirs.dirs`. Lines already there are
//! kept, except that the Desktop line always points to Documents.

use std::path::{Path, PathBuf};

/// The folders and where they point ("$HOME" means: no separate folder).
const FOLDERS: &[(&str, &str)] = &[
    ("XDG_DESKTOP_DIR", "$HOME/Documents"),
    ("XDG_DOCUMENTS_DIR", "$HOME/Documents"),
    ("XDG_DOWNLOAD_DIR", "$HOME/Downloads"),
    ("XDG_PICTURES_DIR", "$HOME/Pictures"),
    ("XDG_MUSIC_DIR", "$HOME/Music"),
    ("XDG_VIDEOS_DIR", "$HOME/Videos"),
    ("XDG_TEMPLATES_DIR", "$HOME"),
    ("XDG_PUBLICSHARE_DIR", "$HOME"),
];

/// The new contents of `user-dirs.dirs`: Desktop forced to Documents,
/// missing folders added, everything else kept as it was.
pub fn rewrite(existing: &str) -> String {
    const DESKTOP: &str = "XDG_DESKTOP_DIR=\"$HOME/Documents\"";
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for line in existing.lines() {
        let key = line.split('=').next().unwrap_or_default().trim();
        if FOLDERS.iter().any(|(k, _)| *k == key) {
            seen.push(key.to_string());
        }
        // The Desktop line stays where it is, always pointing at Documents.
        if key == "XDG_DESKTOP_DIR" {
            out.push(DESKTOP.to_string());
        } else {
            out.push(line.to_string());
        }
    }
    if out.is_empty() {
        out.push("# Written by Meridian at sign-in. There is no Desktop folder:".into());
        out.push("# things saved \"to the Desktop\" go to Documents.".into());
    }
    for (key, value) in FOLDERS {
        if !seen.iter().any(|s| s == key) {
            out.push(format!("{key}=\"{value}\""));
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// What happened to `~/Desktop`.
#[derive(Debug, PartialEq, Eq)]
pub enum OldDesktop {
    None,
    Removed,
    /// It has files in it: left alone (files are never deleted).
    KeptBecauseNotEmpty,
}

/// Sets up the folders for the person whose home is `home`.
pub fn set_up(home: &Path, config: &Path) -> std::io::Result<OldDesktop> {
    std::fs::create_dir_all(config)?;
    let file = config.join("user-dirs.dirs");
    let existing = std::fs::read_to_string(&file).unwrap_or_default();
    let new = rewrite(&existing);
    if new != existing {
        std::fs::write(&file, new)?;
    }
    for (_, value) in FOLDERS {
        if let Some(rest) = value.strip_prefix("$HOME/") {
            std::fs::create_dir_all(home.join(rest))?;
        }
    }
    let desktop = home.join("Desktop");
    if !desktop.is_dir() {
        return Ok(OldDesktop::None);
    }
    // remove_dir only removes an empty folder.
    Ok(match std::fs::remove_dir(&desktop) {
        Ok(()) => OldDesktop::Removed,
        Err(_) => OldDesktop::KeptBecauseNotEmpty,
    })
}

/// The person's home and settings folders, from the environment.
pub fn locations() -> Option<(PathBuf, PathBuf)> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".config"), PathBuf::from);
    Some((home, config))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_has_every_folder_and_no_desktop() {
        let text = rewrite("");
        assert!(text.contains("XDG_DESKTOP_DIR=\"$HOME/Documents\""));
        assert!(text.contains("XDG_DOWNLOAD_DIR=\"$HOME/Downloads\""));
        assert_eq!(text.matches("XDG_DESKTOP_DIR").count(), 1);
    }

    #[test]
    fn existing_choices_are_kept_and_desktop_is_redirected() {
        let before = "# mine\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_MUSIC_DIR=\"$HOME/Songs\"\n";
        let text = rewrite(before);
        assert!(text.contains("# mine"));
        assert!(text.contains("XDG_MUSIC_DIR=\"$HOME/Songs\""));
        assert!(!text.contains("$HOME/Desktop"));
        assert_eq!(text.matches("XDG_MUSIC_DIR").count(), 1);
        // Running again changes nothing.
        assert_eq!(rewrite(&text), text);
    }

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("meridian-folders-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn an_empty_desktop_folder_is_removed_a_full_one_kept() {
        let home = temp("empty");
        let _ = std::fs::create_dir_all(home.join("Desktop"));
        assert_eq!(
            set_up(&home, &home.join(".config")).ok(),
            Some(OldDesktop::Removed)
        );
        assert!(!home.join("Desktop").exists());
        assert!(home.join("Documents").is_dir() && home.join("Downloads").is_dir());

        let home = temp("full");
        let _ = std::fs::create_dir_all(home.join("Desktop"));
        let _ = std::fs::write(home.join("Desktop/notes.txt"), "keep me");
        assert_eq!(
            set_up(&home, &home.join(".config")).ok(),
            Some(OldDesktop::KeptBecauseNotEmpty)
        );
        assert!(home.join("Desktop/notes.txt").exists());
    }
}
