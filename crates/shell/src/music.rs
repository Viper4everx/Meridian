//! The media player's Music Library (D105, step 3): the songs in the Music
//! folder (and the folders inside it), grouped into albums. Read on this
//! computer only; nothing is looked up on the internet.
//!
//! Reading every song's details takes a while in a big collection, so
//! what was read is kept in a small file (`~/.cache/meridian/music-2.json`)
//! and only new or changed songs are read again.
//!
//! Also here: the albums the person saved (the heart on Now Playing) and
//! the ones played lately, and how the Library was last shown (list or
//! grid, the order), kept in `~/.local/share/meridian/media.json`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::player::{self, Song};

/// One album: its songs in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Album {
    /// Stays the same while the album does ("artist / title").
    pub key: String,
    pub title: String,
    pub artist: String,
    pub year: Option<u32>,
    /// "MP3", "FLAC"... (the most common among its songs).
    pub kind: String,
    /// Microseconds, all songs together.
    pub length: i64,
    pub songs: Vec<Song>,
    /// Where its cover comes from: a song with a picture inside, or a
    /// picture in the album's folder (cover.jpg...).
    pub art: Option<PathBuf>,
    /// When its newest song arrived (seconds since 1970), for "newest".
    pub added: u64,
}

/// A song read before, with the file's time then.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Known {
    modified: u64,
    song: Song,
}

fn cache_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    // "2": songs also note whether they hold a cover.
    Some(base.join("meridian/music-2.json"))
}

fn modified(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// Every music file under `root` (folders inside it too; hidden ones and
/// links to folders skipped).
fn music_files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(dir) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            match entry.file_type() {
                Ok(t) if t.is_dir() => folders.push(path),
                Ok(t) if t.is_file() && player::is_audio(&path) => found.push(path),
                _ => {}
            }
        }
    }
    found
}

/// Reads the Music folder into albums (slow the first time; give it a
/// thread of its own).
pub fn scan(root: &Path) -> Vec<Album> {
    let cache = cache_file();
    let mut known: HashMap<PathBuf, Known> = cache
        .as_ref()
        .and_then(|c| std::fs::read(c).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut songs = Vec::new();
    let mut fresh = HashMap::new();
    for path in music_files(root) {
        let time = modified(&path);
        let song = match known.remove(&path) {
            Some(k) if k.modified == time => k.song,
            _ => player::song(&path),
        };
        fresh.insert(
            path,
            Known {
                modified: time,
                song: song.clone(),
            },
        );
        songs.push((song, time));
    }
    if let (Some(c), Ok(bytes)) = (cache, serde_json::to_vec(&fresh)) {
        if let Some(dir) = c.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(c, bytes);
    }
    albums(songs)
}

/// The album a song belongs to: its album name, or else its folder's.
fn album_of(song: &Song) -> (String, String) {
    let title = if song.album.trim().is_empty() {
        song.path
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        song.album.clone()
    };
    let artist = if song.album_artist.trim().is_empty() {
        song.artist.clone()
    } else {
        song.album_artist.clone()
    };
    (title, artist)
}

/// Songs grouped into albums, each in disc and track order.
pub fn albums(songs: Vec<(Song, u64)>) -> Vec<Album> {
    let mut groups: HashMap<String, Album> = HashMap::new();
    // Songs without an album name are grouped by folder, whoever sings.
    for (song, time) in songs {
        let (title, artist) = album_of(&song);
        let key = if song.album.trim().is_empty() {
            format!(
                "folder:{}",
                song.path.parent().unwrap_or(Path::new("")).display()
            )
        } else {
            format!("{}\u{1f}{}", artist.to_lowercase(), title.to_lowercase())
        };
        let album = groups.entry(key.clone()).or_insert_with(|| Album {
            key,
            title,
            artist: artist.clone(),
            year: None,
            kind: String::new(),
            length: 0,
            songs: Vec::new(),
            art: None,
            added: 0,
        });
        if album.artist != artist && !album.artist.is_empty() && song.album.trim().is_empty() {
            // A folder of songs by several people.
            album.artist.clear();
        }
        album.year = album.year.or(song.year);
        album.length += song.length;
        album.added = album.added.max(time);
        album.songs.push(song);
    }
    let mut list: Vec<Album> = groups
        .into_values()
        .map(|mut a| {
            a.songs.sort_by(|x, y| {
                (x.disc.unwrap_or(1), x.track.unwrap_or(u32::MAX), &x.title).cmp(&(
                    y.disc.unwrap_or(1),
                    y.track.unwrap_or(u32::MAX),
                    &y.title,
                ))
            });
            let mut kinds: HashMap<&str, usize> = HashMap::new();
            for s in &a.songs {
                *kinds.entry(s.kind.as_str()).or_default() += 1;
            }
            a.kind = kinds
                .into_iter()
                .max_by_key(|(k, n)| (*n, std::cmp::Reverse(*k)))
                .map(|(k, _)| k.to_string())
                .unwrap_or_default();
            a.art = album_art(&a.songs);
            a
        })
        .collect();
    list.sort_by_key(|a| a.title.to_lowercase());
    list
}

/// A picture beside the songs (cover.jpg, folder.png...), else the first
/// song with a cover inside it.
fn album_art(songs: &[Song]) -> Option<PathBuf> {
    let first = songs.first()?;
    if let Some(dir) = first.path.parent() {
        for name in [
            "cover", "folder", "front", "album", "Cover", "Folder", "Front",
        ] {
            for ext in ["jpg", "jpeg", "png", "webp"] {
                let p = dir.join(format!("{name}.{ext}"));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    songs.iter().find(|s| s.has_cover).map(|s| s.path.clone())
}

/// "39m", "1h 02m".
pub fn length_text(micros: i64) -> String {
    let minutes = (micros.max(0) + 30_000_000) / 60_000_000;
    if minutes >= 60 {
        format!("{}h {:02}m", minutes / 60, minutes % 60)
    } else {
        format!("{minutes}m")
    }
}

// ----------------------------------------------------------- what is kept

/// The Library's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Order {
    #[default]
    Title,
    Artist,
    Year,
    Newest,
}

/// Saved and recent albums, and how the Library was shown.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Kept {
    #[serde(default)]
    pub saved: Vec<String>,
    /// Newest first, at most [`RECENT`].
    #[serde(default)]
    pub recent: Vec<String>,
    #[serde(default)]
    pub grid: bool,
    #[serde(default)]
    pub order: Order,
    /// The Equalizer (step 4).
    #[serde(default)]
    pub eq: crate::equalizer::Eq,
    /// The Library shows films (the Music | Videos switch, step 6), and
    /// the Video Library's list or grid.
    #[serde(default)]
    pub videos: bool,
    #[serde(default)]
    pub video_grid: bool,
}

/// How many recent albums are kept.
pub const RECENT: usize = 20;

fn kept_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("meridian/media.json"))
}

impl Kept {
    pub fn load() -> Kept {
        kept_file()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(f) = kept_file() else { return };
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(f, bytes);
        }
    }

    /// An album was played: to the front of Recent.
    pub fn played(&mut self, key: &str) {
        self.recent.retain(|k| k != key);
        self.recent.insert(0, key.to_string());
        self.recent.truncate(RECENT);
    }

    /// The heart: saved, or not any more.
    pub fn toggle_saved(&mut self, key: &str) {
        if self.saved.iter().any(|k| k == key) {
            self.saved.retain(|k| k != key);
        } else {
            self.saved.push(key.to_string());
        }
    }

    pub fn is_saved(&self, key: &str) -> bool {
        self.saved.iter().any(|k| k == key)
    }
}

/// Which albums the Library shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Saved,
    Recent,
}

/// The albums to show: matching the search (title or artist), in the
/// filter, in order (Recent: most recent first, whatever the order).
pub fn shown<'a>(albums: &'a [Album], kept: &Kept, filter: Filter, search: &str) -> Vec<&'a Album> {
    let search = search.trim().to_lowercase();
    let matches = |a: &&Album| {
        search.is_empty()
            || a.title.to_lowercase().contains(&search)
            || a.artist.to_lowercase().contains(&search)
            || a.songs
                .iter()
                .any(|s| s.title.to_lowercase().contains(&search))
    };
    let mut list: Vec<&Album> = match filter {
        Filter::All => albums.iter().filter(matches).collect(),
        Filter::Saved => albums
            .iter()
            .filter(|a| kept.is_saved(&a.key))
            .filter(matches)
            .collect(),
        Filter::Recent => {
            return kept
                .recent
                .iter()
                .filter_map(|k| albums.iter().find(|a| &a.key == k))
                .filter(matches)
                .collect();
        }
    };
    match kept.order {
        Order::Title => list.sort_by_key(|a| a.title.to_lowercase()),
        Order::Artist => {
            list.sort_by_key(|a| (a.artist.to_lowercase(), a.title.to_lowercase()));
        }
        Order::Year => list.sort_by_key(|a| (std::cmp::Reverse(a.year), a.title.to_lowercase())),
        Order::Newest => list.sort_by_key(|a| std::cmp::Reverse(a.added)),
    }
    list
}

/// The album a playing file belongs to.
pub fn album_with<'a>(albums: &'a [Album], path: &Path) -> Option<&'a Album> {
    albums
        .iter()
        .find(|a| a.songs.iter().any(|s| s.path == path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(path: &str, album: &str, artist: &str, track: Option<u32>) -> (Song, u64) {
        (
            Song {
                path: PathBuf::from(path),
                title: path.rsplit('/').next().unwrap_or_default().into(),
                artist: artist.into(),
                album: album.into(),
                track,
                length: 60_000_000,
                kind: "MP3".into(),
                ..Song::default()
            },
            1,
        )
    }

    #[test]
    fn songs_make_albums_in_track_order() {
        let list = albums(vec![
            song("/m/b/2.mp3", "Blue", "Ann", Some(2)),
            song("/m/b/1.mp3", "Blue", "Ann", Some(1)),
            song("/m/a/x.mp3", "", "Bob", None),
            song("/m/a/y.mp3", "", "Cy", None),
        ]);
        assert_eq!(list.len(), 2);
        // In title order: "a" (the folder) before "Blue".
        assert_eq!(list[0].title, "a");
        // A folder with several singers has no single artist.
        assert_eq!(list[0].artist, "");
        let blue = &list[1];
        assert_eq!(blue.songs[0].track, Some(1));
        assert_eq!(blue.length, 120_000_000);
        assert_eq!(blue.kind, "MP3");
    }

    #[test]
    fn the_library_searches_filters_and_orders() {
        let list = albums(vec![
            song("/m/b/1.mp3", "Blue", "Zed", Some(1)),
            song("/m/c/1.mp3", "Calm", "Ann", Some(1)),
        ]);
        let mut kept = Kept::default();
        let titles = |v: Vec<&Album>| v.iter().map(|a| a.title.clone()).collect::<Vec<_>>();
        assert_eq!(
            titles(shown(&list, &kept, Filter::All, "")),
            ["Blue", "Calm"]
        );
        kept.order = Order::Artist;
        assert_eq!(
            titles(shown(&list, &kept, Filter::All, "")),
            ["Calm", "Blue"]
        );
        assert_eq!(titles(shown(&list, &kept, Filter::All, "zed")), ["Blue"]);
        assert!(shown(&list, &kept, Filter::Saved, "").is_empty());
        let calm = list[1].key.clone();
        kept.toggle_saved(&calm);
        assert_eq!(titles(shown(&list, &kept, Filter::Saved, "")), ["Calm"]);
        kept.played(&list[0].key);
        kept.played(&calm);
        assert_eq!(
            titles(shown(&list, &kept, Filter::Recent, "")),
            ["Calm", "Blue"]
        );
        kept.toggle_saved(&calm);
        assert!(!kept.is_saved(&calm));
    }

    #[test]
    fn album_times_read_like_the_picture() {
        assert_eq!(length_text(39 * 60_000_000), "39m");
        assert_eq!(length_text(62 * 60_000_000), "1h 02m");
    }
}
