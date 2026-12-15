//! The media player's Video Library (D105, step 6): the films in the
//! Videos folder (and the folders inside it: Movies, Shows, Clips...), on
//! this computer only.
//!
//! A film's length, picture size and preview picture come from mpv itself
//! (it has FFmpeg inside; nothing else is needed): one quick run per new
//! film, in the background, kept in `~/.cache/meridian/videos/`. A
//! `poster.jpg` beside the film, or a picture with the film's own name, is
//! used instead of a preview when there.
//!
//! Where each film was left: mpv's own "carry on where you stopped" notes
//! (its watch-later folder), which the Library reads for its progress
//! bars.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::player;

/// One film.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Film {
    pub path: PathBuf,
    /// The file's name without its ending.
    pub title: String,
    /// The folder inside Videos it is in ("Movies"; "" at the top).
    pub folder: String,
    /// Seconds (0: not known yet).
    pub length: f64,
    pub height: i64,
    /// "MP4", "MKV"...
    pub kind: String,
    /// The file's time, to know when to look again.
    pub modified: u64,
    /// The preview picture (or poster), once made.
    pub picture: Option<PathBuf>,
    /// Looked at by mpv (length, size, preview).
    #[serde(default)]
    pub probed: bool,
}

fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("meridian/videos"))
}

/// mpv's "carry on where you stopped" notes.
pub fn watch_later_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("meridian/watch-later"))
}

fn modified(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// A short name for a file (for its preview picture's name): FNV-1a.
fn short_name(path: &Path) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in path.as_os_str().as_encoded_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Every film under `root` (hidden folders skipped), with the folder
/// inside `root` each is in.
fn film_files(root: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let mut folders = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, top)) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => {
                    let top = if top.is_empty() { name } else { top.clone() };
                    folders.push((path, top));
                }
                Ok(t) if t.is_file() && player::is_video(&path) => {
                    found.push((path, top.clone()));
                }
                _ => {}
            }
        }
    }
    found
}

/// A poster beside the film: "poster.jpg" (or .png), or a picture with the
/// film's own name.
fn poster(path: &Path) -> Option<PathBuf> {
    let dir = path.parent()?;
    let stem = path.file_stem()?.to_string_lossy();
    for name in [stem.as_ref(), "poster", "Poster", "cover", "folder"] {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            let p = dir.join(format!("{name}.{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn cache_file() -> Option<PathBuf> {
    cache_dir().map(|d| d.join("films.json"))
}

/// The films in the Videos folder: quick (no mpv), from what was found
/// before; new or changed ones have `probed` false (see [`probe`]).
pub fn scan(root: &Path) -> Vec<Film> {
    let mut known: HashMap<PathBuf, Film> = cache_file()
        .and_then(|c| std::fs::read(c).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut films: Vec<Film> = film_files(root)
        .into_iter()
        .map(|(path, folder)| {
            let time = modified(&path);
            match known.remove(&path) {
                // Known (a length still unknown is asked again).
                Some(f) if f.modified == time => Film {
                    folder,
                    probed: f.probed && f.length > 0.0,
                    ..f
                },
                _ => Film {
                    title: path
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    kind: path
                        .extension()
                        .map(|e| e.to_string_lossy().to_uppercase())
                        .unwrap_or_default(),
                    picture: poster(&path),
                    folder,
                    length: 0.0,
                    height: 0,
                    modified: time,
                    probed: false,
                    path,
                },
            }
        })
        .collect();
    films.sort_by_key(|f| f.title.to_lowercase());
    films
}

/// Keeps what is known about the films, for next time.
pub fn remember(films: &[Film]) {
    let Some(file) = cache_file() else { return };
    let map: HashMap<&PathBuf, &Film> = films.iter().map(|f| (&f.path, f)).collect();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = serde_json::to_vec(&map) {
        let _ = std::fs::write(file, bytes);
    }
}

/// Asks mpv about one film: its length and picture size, and (without a
/// poster) a preview picture from a fifth of the way in. Blocking; a
/// second or two.
pub fn probe(mut film: Film) -> Film {
    film.probed = true;
    let Some(dir) = cache_dir() else { return film };
    let work = dir.join(format!("probe-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&work);
    let wants_picture = film.picture.is_none();
    let mut mpv = std::process::Command::new("mpv");
    mpv.args([
        "--no-config",
        // No running status line; the one line with the details below is
        // read from mpv's usual output (a "quiet" setting hides it too,
        // found while testing).
        "--term-status-msg=",
        "--ao=null",
        "--start=20%",
        "--frames=1",
        "--term-playing-msg=FILM ${=duration} ${=height}",
    ]);
    if wants_picture {
        mpv.args([
            "--vo=image",
            "--vo-image-format=jpg",
            "--vf=scale=480:-2",
        ])
        .arg(format!("--vo-image-outdir={}", work.display()));
    } else {
        mpv.arg("--vo=null");
    }
    let output = mpv
        .arg("--")
        .arg(&film.path)
        .stdin(std::process::Stdio::null())
        .output();
    if let Ok(out) = output {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = text.lines().find_map(|l| l.trim().strip_prefix("FILM ")) {
            let mut words = line.split_whitespace();
            film.length = words.next().and_then(|w| w.parse().ok()).unwrap_or(0.0);
            film.height = words.next().and_then(|w| w.parse().ok()).unwrap_or(0);
        }
    }
    if wants_picture {
        let made = std::fs::read_dir(&work)
            .ok()
            .and_then(|mut e| e.find_map(|e| e.ok().map(|e| e.path())));
        if let Some(made) = made {
            let kept = dir.join(format!("{}.jpg", short_name(&film.path)));
            if std::fs::rename(&made, &kept).is_ok() {
                film.picture = Some(kept);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    film
}

/// Where each film was left (seconds), from mpv's notes.
pub fn resume_points() -> HashMap<PathBuf, f64> {
    let mut points = HashMap::new();
    let Some(dir) = watch_later_dir() else {
        return points;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return points;
    };
    for entry in entries.flatten() {
        if let Some((path, start)) = std::fs::read_to_string(entry.path())
            .ok()
            .and_then(|text| read_note(&text))
        {
            points.insert(path, start);
        }
    }
    points
}

/// One of mpv's notes: the film (its first line, "# /path") and where it
/// was left ("start=754.25").
fn read_note(text: &str) -> Option<(PathBuf, f64)> {
    let path = text
        .lines()
        .find_map(|l| l.strip_prefix("# ").map(PathBuf::from))?;
    let start = text
        .lines()
        .find_map(|l| l.strip_prefix("start=").and_then(|v| v.trim().parse().ok()))?;
    Some((path, start))
}

/// The folders to filter by ("Movies", "Shows", "Clips"...), in name
/// order.
pub fn folders(films: &[Film]) -> Vec<String> {
    let mut list: Vec<String> = films
        .iter()
        .filter(|f| !f.folder.is_empty())
        .map(|f| f.folder.clone())
        .collect();
    list.sort_by_key(|f| f.to_lowercase());
    list.dedup();
    list
}

/// "4K", "1440p", "1080p"... from the picture's height.
pub fn quality(height: i64) -> String {
    match height {
        h if h >= 2000 => "4K".into(),
        h if h >= 1400 => "1440p".into(),
        h if h > 0 => format!("{h}p"),
        _ => String::new(),
    }
}

/// The films to show: in the folder (None: all), matching the search.
pub fn shown<'a>(films: &'a [Film], folder: Option<&str>, search: &str) -> Vec<&'a Film> {
    let search = search.trim().to_lowercase();
    films
        .iter()
        .filter(|f| folder.is_none_or(|d| f.folder == d))
        .filter(|f| {
            search.is_empty()
                || f.title.to_lowercase().contains(&search)
                || f.folder.to_lowercase().contains(&search)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn films_are_found_with_their_folder() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("meridian-films-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Movies/Old"))?;
        std::fs::create_dir_all(root.join(".hidden"))?;
        std::fs::write(root.join("Movies/Old/Night.mkv"), b"")?;
        std::fs::write(root.join("Movies/Night.jpg"), b"")?;
        std::fs::write(root.join("Clip.mp4"), b"")?;
        std::fs::write(root.join(".hidden/x.mp4"), b"")?;
        std::fs::write(root.join("notes.txt"), b"")?;
        let mut found = film_files(&root);
        found.sort();
        let names: Vec<(String, String)> = found
            .iter()
            .map(|(p, f)| {
                (
                    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    f.clone(),
                )
            })
            .collect();
        assert_eq!(
            names,
            [("Clip.mp4".to_string(), String::new()), ("Night.mkv".into(), "Movies".into())]
        );
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn the_library_filters_by_folder_and_search() {
        let film = |title: &str, folder: &str| Film {
            path: PathBuf::from(format!("/v/{folder}/{title}.mp4")),
            title: title.into(),
            folder: folder.into(),
            length: 60.0,
            height: 1080,
            kind: "MP4".into(),
            modified: 0,
            picture: None,
            probed: true,
        };
        let films = vec![film("Rain", "Clips"), film("Drift", "Movies"), film("Top", "")];
        assert_eq!(folders(&films), ["Clips", "Movies"]);
        assert_eq!(shown(&films, Some("Movies"), "").len(), 1);
        assert_eq!(shown(&films, None, "ra").len(), 1);
        assert_eq!(quality(2160), "4K");
        assert_eq!(quality(720), "720p");
    }

    #[test]
    fn resume_notes_are_read() {
        assert_eq!(
            read_note("# /v/Night.mkv\nstart=754.250000\n"),
            Some((PathBuf::from("/v/Night.mkv"), 754.25))
        );
        assert_eq!(read_note("start=3\n"), None);
    }
}
