//! Nexus's sidebar (your answer, decision D35): Home, Shared Drives, Storage
//! Devices and Trash.

use meridian_config::words::word;

use std::path::{Path, PathBuf};

/// The folders under "Home", in order: (label, the standard folder key in
/// `~/.config/user-dirs.dirs`, the usual folder name).
pub const HOME_FOLDERS: [(&str, &str, &str); 4] = [
    (word("Documents"), "XDG_DOCUMENTS_DIR", "Documents"),
    (word("Gallery"), "XDG_PICTURES_DIR", "Pictures"),
    (word("Music"), "XDG_MUSIC_DIR", "Music"),
    (word("Downloads"), "XDG_DOWNLOAD_DIR", "Downloads"),
];

/// Online services Nexus knows. They are listed under Shared Drives only
/// once connected (your request), which comes with signing in later.
pub const CLOUD_SERVICES: [(&str, &str); 3] = [
    ("google-drive", "Google Drive"),
    ("box", "Box"),
    ("dropbox", "Dropbox"),
];

/// One of the standard folders: from `user_dirs` (the text of
/// `~/.config/user-dirs.dirs`, which also holds its name in the person's
/// language), or `home/fallback`.
pub fn user_dir(home: &Path, user_dirs: &str, key: &str, fallback: &str) -> PathBuf {
    for line in user_dirs.lines() {
        let Some(value) = line
            .trim()
            .strip_prefix(key)
            .and_then(|rest| rest.strip_prefix('='))
        else {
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

/// The Home folders for this person: (label, folder).
pub fn home_folders(home: &Path) -> Vec<(&'static str, PathBuf)> {
    let user_dirs =
        std::fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
    HOME_FOLDERS
        .iter()
        .map(|(label, key, fallback)| (*label, user_dir(home, &user_dirs, key, fallback)))
        .collect()
}

/// What Media shows (D109): the Music and Videos folders.
pub fn media_folders(home: &Path) -> [PathBuf; 2] {
    let user_dirs =
        std::fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
    [
        user_dir(home, &user_dirs, "XDG_MUSIC_DIR", "Music"),
        user_dir(home, &user_dirs, "XDG_VIDEOS_DIR", "Videos"),
    ]
}

/// The Gallery folder (Pictures).
pub fn gallery(home: &Path) -> PathBuf {
    home_folders(home)
        .into_iter()
        .find(|(label, _)| *label == "Gallery")
        .map(|(_, p)| p)
        .unwrap_or_else(|| home.join("Pictures"))
}

/// Where Nexus is: a folder, Starred, the Trash, or a page for an online
/// service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Folder(PathBuf),
    /// The items the person starred (decision D38).
    Starred,
    /// Media (D109): the Music and Videos folders side by side.
    Media,
    Trash,
    Cloud(&'static str),
}

/// What Nexus's sidebar shows for `location`'s folder: the Home folder it is
/// in (to highlight it), if any.
pub fn home_folder_of(location: &Location, folders: &[(&'static str, PathBuf)]) -> Option<usize> {
    let Location::Folder(path) = location else {
        return None;
    };
    folders
        .iter()
        .enumerate()
        .filter(|(_, (_, f))| path.starts_with(f))
        .max_by_key(|(_, (_, f))| f.components().count())
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_folders_follow_the_persons_language() {
        let home = Path::new("/home/a");
        let fr = "XDG_PICTURES_DIR=\"$HOME/Images\"\nXDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\n";
        assert_eq!(
            user_dir(home, fr, "XDG_PICTURES_DIR", "Pictures"),
            home.join("Images")
        );
        assert_eq!(
            user_dir(home, fr, "XDG_MUSIC_DIR", "Music"),
            home.join("Music")
        );
        // A key that only starts the same way is not a match.
        assert_eq!(
            user_dir(
                home,
                "XDG_DOWNLOAD_DIRX=\"/x\"",
                "XDG_DOWNLOAD_DIR",
                "Downloads"
            ),
            home.join("Downloads")
        );
        assert_eq!(
            user_dir(home, "XDG_MUSIC_DIR=\"$HOME/\"", "XDG_MUSIC_DIR", "Music"),
            home.join("Music")
        );
    }

    #[test]
    fn the_sidebar_highlights_the_folder_you_are_in() {
        let folders = vec![
            ("Documents", PathBuf::from("/h/Documents")),
            ("Gallery", PathBuf::from("/h/Pictures")),
        ];
        let at = |p: &str| Location::Folder(PathBuf::from(p));
        assert_eq!(home_folder_of(&at("/h/Pictures/2024"), &folders), Some(1));
        assert_eq!(home_folder_of(&at("/h/Documents"), &folders), Some(0));
        assert_eq!(home_folder_of(&at("/h"), &folders), None);
        assert_eq!(home_folder_of(&Location::Trash, &folders), None);
    }
}
