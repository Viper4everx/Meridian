//! The sign-in and lock screens show each person's chosen wallpaper
//! (your request after decision D34).
//!
//! Those screens cannot read people's own folders (the sign-in screen runs
//! before anyone is signed in), so the system service keeps a copy of each
//! person's choice in `/var/lib/meridian/login/`, readable by everyone:
//!
//! * `UID.wallpaper`: the choice (`tide`, `grey`, … or `own`);
//! * `UID.jpg`: for `own`, the person's picture, already scaled to at most
//!   3840×2160 by their own session.
//!
//! The person's settings service sends the choice whenever it changes and
//! at each sign-in.

use std::path::{Path, PathBuf};

use crate::appearance::Wallpaper;

pub const LOGIN_DIR: &str = "/var/lib/meridian/login";
/// Largest picture kept for the sign-in screen.
pub const MAX_PICTURE: usize = 12 * 1024 * 1024;
/// Largest side of a picture kept for the sign-in screen.
pub const MAX_SIDE: u32 = 3840;

/// The two files for a person (by user id, so no name can lead elsewhere).
pub fn files(dir: &Path, uid: u32) -> (PathBuf, PathBuf) {
    (
        dir.join(format!("{uid}.wallpaper")),
        dir.join(format!("{uid}.jpg")),
    )
}

/// What the settings service sends: the choice's text and, for a person's
/// own picture, the picture. Checked by the system service.
pub fn check(choice: &str, picture: &[u8]) -> Result<(), String> {
    if choice == "own" {
        if picture.len() > MAX_PICTURE {
            return Err("the picture is too large".into());
        }
        // A JPEG starts with FF D8 FF.
        if !picture.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Err("not a JPEG picture".into());
        }
        return Ok(());
    }
    match Wallpaper::parse(choice) {
        Wallpaper::Own(_) => Err("send own pictures as pictures".into()),
        w if w.setting() == choice => Ok(()),
        _ => Err(format!("unknown wallpaper {choice}")),
    }
}

/// The picture to show for a person on a screen `width` × `height` pixels
/// wide. None: the plain grey.
pub fn picture_for(dir: &Path, uid: u32, width: i32, height: i32) -> Option<PathBuf> {
    let (choice_file, picture_file) = files(dir, uid);
    let choice = std::fs::read_to_string(choice_file)
        .map(|t| t.trim().to_string())
        // Nothing recorded yet (never signed in since): the default.
        .unwrap_or_else(|_| crate::appearance::DEFAULT_WALLPAPER.to_string());
    if choice == "own" {
        return picture_file.is_file().then_some(picture_file);
    }
    match Wallpaper::parse(&choice) {
        Wallpaper::Own(_) => None,
        w => w.file_for(width, height),
    }
}

/// The largest screen connected, from the graphics driver's list of modes
/// (the sign-in screen starts before it knows its own size).
pub fn largest_screen() -> (i32, i32) {
    let mut best = (1920, 1080);
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return best;
    };
    for entry in entries.flatten() {
        let Ok(modes) = std::fs::read_to_string(entry.path().join("modes")) else {
            continue;
        };
        if let Some((w, h)) = modes.lines().next().and_then(|m| m.split_once('x')) {
            let w: i32 = w.parse().unwrap_or(0);
            let h: i32 = h
                .trim_end_matches(|c: char| !c.is_ascii_digit())
                .parse()
                .unwrap_or(0);
            if w * h > best.0 * best.1 {
                best = (w, h);
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_checked() {
        assert!(check("tide", &[]).is_ok());
        assert!(check("grey", &[]).is_ok());
        assert!(check("own", &[0xFF, 0xD8, 0xFF, 0xE0]).is_ok());
        assert!(check("own", b"<svg>").is_err());
        assert!(check("own", &vec![0xFF; MAX_PICTURE + 1]).is_err());
        assert!(check("/etc/passwd", &[]).is_err());
        assert!(check("../../x", &[]).is_err());
    }

    #[test]
    fn the_recorded_choice_is_shown() {
        let dir = std::env::temp_dir().join(format!("meridian-login-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // Nothing recorded: the default (Tide), 4K for a large screen.
        let p = picture_for(&dir, 1000, 2560, 1440);
        assert!(p.is_some_and(|p| p.ends_with("tide-3840x2160.jpg")));
        let (choice, picture) = files(&dir, 1000);
        let _ = std::fs::write(&choice, "aurora\n");
        assert!(picture_for(&dir, 1000, 1920, 1080)
            .is_some_and(|p| p.ends_with("aurora-1920x1080.jpg")));
        let _ = std::fs::write(&choice, "grey");
        assert_eq!(picture_for(&dir, 1000, 1920, 1080), None);
        // Own picture: the copy, once it exists.
        let _ = std::fs::write(&choice, "own");
        assert_eq!(picture_for(&dir, 1000, 1920, 1080), None);
        let _ = std::fs::write(&picture, [0xFF, 0xD8, 0xFF]);
        assert_eq!(picture_for(&dir, 1000, 1920, 1080), Some(picture));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
