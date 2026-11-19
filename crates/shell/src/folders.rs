//! Standard folders, as the person's own settings name them.

use std::path::{Path, PathBuf};

/// The Downloads folder: from `~/.config/user-dirs.dirs` (the standard
/// place, which also holds its name in the person's language), or
/// `~/Downloads`.
pub fn downloads_dir(home: &Path, user_dirs: &str) -> PathBuf {
    for line in user_dirs.lines() {
        let Some(value) = line.trim().strip_prefix("XDG_DOWNLOAD_DIR=") else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        let path = match value.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(value),
        };
        // "$HOME/" alone means "no Downloads folder"; use the usual one.
        if path.is_absolute() && path != home {
            return path;
        }
    }
    home.join("Downloads")
}

/// Downloads for the signed-in person (`$HOME`).
pub fn downloads() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let user_dirs =
        std::fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
    Some(downloads_dir(&home, &user_dirs))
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
