//! Standard folders, as the person's own settings name them.

use std::path::{Path, PathBuf};

/// A standard folder (`key` such as "XDG_MUSIC_DIR"): from
/// `~/.config/user-dirs.dirs` (the standard place, which also holds its
/// name in the person's language), or `~/fallback`.
pub fn standard_dir(home: &Path, user_dirs: &str, key: &str, fallback: &str) -> PathBuf {
    let prefix = format!("{key}=");
    for line in user_dirs.lines() {
        let Some(value) = line.trim().strip_prefix(prefix.as_str()) else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        let path = match value.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(value),
        };
        // "$HOME/" alone means "no such folder"; use the usual one.
        if path.is_absolute() && path != home {
            return path;
        }
    }
    home.join(fallback)
}

/// The Downloads folder.
pub fn downloads_dir(home: &Path, user_dirs: &str) -> PathBuf {
    standard_dir(home, user_dirs, "XDG_DOWNLOAD_DIR", "Downloads")
}

fn mine(key: &str, fallback: &str) -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let user_dirs =
        std::fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
    Some(standard_dir(&home, &user_dirs, key, fallback))
}

/// Downloads for the signed-in person (`$HOME`).
pub fn downloads() -> Option<PathBuf> {
    mine("XDG_DOWNLOAD_DIR", "Downloads")
}

/// Music for the signed-in person (the media player's Library, D105).
pub fn music() -> Option<PathBuf> {
    mine("XDG_MUSIC_DIR", "Music")
}

/// Videos for the signed-in person (the media player's video Library).
pub fn videos() -> Option<PathBuf> {
    mine("XDG_VIDEOS_DIR", "Videos")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_downloads_folder_follows_the_standard_file() {
        let home = Path::new("/home/a");
        let fr = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Bureau\"\nXDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\n";
        assert_eq!(downloads_dir(home, fr), home.join("Téléchargements"));
        assert_eq!(downloads_dir(home, ""), home.join("Downloads"));
        assert_eq!(
            downloads_dir(home, "XDG_DOWNLOAD_DIR=\"$HOME/\""),
            home.join("Downloads")
        );
        assert_eq!(
            downloads_dir(home, "XDG_DOWNLOAD_DIR=\"/data/dl\""),
            PathBuf::from("/data/dl")
        );
    }
}
