//! Amana's own player (D105): music opened in Nexus plays here.
//!
//! The playing itself is done by mpv, a well-known free player, run in the
//! background with no window of its own (your answer). Amana talks to it
//! two ways:
//!
//! - through MPRIS, like any player (the pill and the shelf; the mpv-mpris
//!   add-on gives mpv that), and
//! - through mpv's own little socket for what MPRIS can't do: the list of
//!   songs coming up, jumping to one of them.
//!
//! Song details (title, artist, album, cover) are read from the files
//! themselves, on this computer only.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Kinds of music file the player opens.
pub const AUDIO: &[&str] = &[
    "mp3", "flac", "ogg", "oga", "opus", "m4a", "aac", "wav", "aiff", "aif", "wma", "mka",
];

/// mpv's socket, while Amana's player runs.
pub fn socket() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("meridian-player.sock"))
}

fn runtime_file(name: &str) -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join(name))
}

pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO.contains(&e.to_ascii_lowercase().as_str()))
}

/// Kinds of film the player opens (step 5).
pub const VIDEO: &[&str] = &["mp4", "mkv", "webm", "mov", "m4v", "avi", "ogv", "wmv", "mpg", "mpeg"];

pub fn is_video(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| VIDEO.contains(&e.to_ascii_lowercase().as_str()))
}

/// Whether an address (file://...) is a film.
pub fn is_video_url(url: &str) -> bool {
    url.strip_prefix("file://")
        .is_some_and(|p| is_video(Path::new(p)))
}

/// mpv's note of what it was started for ("music" or "video").
const KIND: &str = "user-data/meridian/kind";

/// Whether an MPRIS player is Amana's own (mpv, started by us).
pub fn is_ours(player: &str) -> bool {
    let mpv =
        player == "org.mpris.MediaPlayer2.mpv" || player.starts_with("org.mpris.MediaPlayer2.mpv.");
    mpv && socket().is_some_and(|s| s.exists())
}

/// The songs to play when `file` is opened: every music file in its
/// folder, by name, and where `file` is among them.
pub fn queue_for(file: &Path) -> (Vec<PathBuf>, usize) {
    // A film plays on its own.
    if is_video(file) {
        return (vec![file.to_path_buf()], 0);
    }
    let mut songs: Vec<PathBuf> = file
        .parent()
        .and_then(|d| std::fs::read_dir(d).ok())
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && is_audio(p))
                .collect()
        })
        .unwrap_or_default();
    songs.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    match songs.iter().position(|p| p == file) {
        Some(i) => (songs, i),
        // Not a music file we know (or unreadable folder): just that one.
        None => (vec![file.to_path_buf()], 0),
    }
}

/// The one connection to mpv this program keeps (found while testing: a
/// new connection for each question, many a second while a slow computer
/// was still starting a film, left mpv with too many open files).
static TALK: std::sync::Mutex<Option<BufReader<UnixStream>>> = std::sync::Mutex::new(None);

/// Numbers the questions, so each answer is matched to its question.
static ASKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Sends one command to mpv and returns its answer's `data` (None: mpv
/// isn't running, or said no). Blocking; takes well under a second. One
/// question at a time, over one kept connection (made again if mpv
/// restarted).
pub fn command(args: serde_json::Value) -> Option<serde_json::Value> {
    let mut talk = TALK.lock().ok()?;
    for _ in 0..2 {
        if talk.is_none() {
            let stream = UnixStream::connect(socket()?).ok()?;
            stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
            *talk = Some(BufReader::new(stream));
        }
        let reader = talk.as_mut()?;
        match ask(reader, &args) {
            Ok(answer) => return answer,
            // The connection broke (mpv stopped or restarted): a new one.
            Err(()) => *talk = None,
        }
    }
    None
}

/// One question and its answer on `reader`'s connection. Err: the
/// connection is no good any more.
fn ask(
    reader: &mut BufReader<UnixStream>,
    args: &serde_json::Value,
) -> Result<Option<serde_json::Value>, ()> {
    let id = ASKED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let request = serde_json::json!({ "command": args, "request_id": id });
    reader
        .get_mut()
        .write_all(format!("{request}\n").as_bytes())
        .map_err(|_| ())?;
    // mpv also sends news ("events") on the same connection; the answer
    // is the line with our number.
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return Err(()),
            Ok(_) => {}
        }
        let Ok(reply) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if reply.get("request_id").and_then(|v| v.as_u64()) == Some(id) {
            let ok = reply.get("error").and_then(|e| e.as_str()) == Some("success");
            return Ok(ok.then(|| {
                reply
                    .get("data")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null)
            }));
        }
    }
}

/// The list of songs, and which one plays.
pub fn queue() -> (Vec<PathBuf>, Option<usize>) {
    let Some(serde_json::Value::Array(items)) =
        command(serde_json::json!(["get_property", "playlist"]))
    else {
        return (Vec::new(), None);
    };
    let mut current = None;
    let paths = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            if item.get("current").and_then(|v| v.as_bool()) == Some(true) {
                current = Some(i);
            }
            item.get("filename")?.as_str().map(PathBuf::from)
        })
        .collect();
    (paths, current)
}

pub fn play_index(index: usize) {
    command(serde_json::json!(["playlist-play-index", index]));
}

/// mpv's note of whether the list is shuffled (kept in mpv itself; the
/// mpv-mpris add-on reports shuffle wrongly, found while testing).
const SHUFFLED: &str = "user-data/meridian/shuffled";

/// Whether the list is shuffled now.
pub fn shuffled() -> bool {
    command(serde_json::json!(["get_property", SHUFFLED]))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Shuffles the list, or puts it back in order.
pub fn set_shuffled(on: bool) {
    command(serde_json::json!([if on {
        "playlist-shuffle"
    } else {
        "playlist-unshuffle"
    }]));
    command(serde_json::json!(["set_property", SHUFFLED, on]));
}

/// Play or pause. At the end of a film or the list (mpv waits there on
/// the last picture), Play starts again from the beginning, as people
/// expect.
pub fn play_pause() {
    let ended = command(serde_json::json!(["get_property", "eof-reached"]))
        .and_then(|v| v.as_bool())
        == Some(true);
    if ended {
        command(serde_json::json!(["seek", 0, "absolute"]));
        command(serde_json::json!(["set_property", "pause", false]));
    } else {
        command(serde_json::json!(["cycle", "pause"]));
    }
}

/// Notes where the film playing was left (carry on where you stopped).
pub fn note_where() {
    if command(serde_json::json!(["get_property", "eof-reached"]))
        .and_then(|v| v.as_bool())
        == Some(true)
    {
        // Seen to the end: next time it starts from the beginning.
        command(serde_json::json!(["delete-watch-later-config"]));
    } else {
        command(serde_json::json!(["write-watch-later-config"]));
    }
}

/// Plays `songs`, starting with number `start`: in the running player if
/// there is one, else in a new one.
pub fn play(songs: &[PathBuf], start: usize) -> std::io::Result<()> {
    let list = runtime_file("meridian-player.m3u")
        .ok_or_else(|| std::io::Error::other("no runtime folder"))?;
    let lines: Vec<String> = songs.iter().map(|p| p.display().to_string()).collect();
    std::fs::write(&list, lines.join("\n") + "\n")?;
    let path = list.display().to_string();
    let video = songs.first().is_some_and(|p| is_video(p));
    let kind = if video { "video" } else { "music" };
    // Running for the other kind (music needs no picture, a film does):
    // it stops, and a new one starts.
    let running = command(serde_json::json!(["get_property", KIND]));
    if running.is_some() && running.as_ref().and_then(|v| v.as_str()) != Some(kind) {
        command(serde_json::json!(["quit"]));
        std::thread::sleep(Duration::from_millis(300));
    }
    // Running: note where the film was left, then change its list.
    if running.as_ref().and_then(|v| v.as_str()) == Some("video") {
        note_where();
    }
    if command(serde_json::json!(["set_property", "playlist-start", start])).is_some() {
        command(serde_json::json!(["loadlist", path, "replace"]));
        command(serde_json::json!(["set_property", "pause", false]));
        // A new list starts in order.
        command(serde_json::json!(["set_property", SHUFFLED, false]));
        return Ok(());
    }
    // A socket left behind by a player that stopped.
    if let Some(s) = socket() {
        let _ = std::fs::remove_file(s);
    }
    // Once more if it stops straight away (seen once on a first start).
    let mut last = Err(std::io::Error::other("the player did not start"));
    for _ in 0..2 {
        last = start_mpv(&path, start, video);
        if last.is_ok() {
            break;
        }
    }
    last
}

/// Starts mpv and waits (up to 8 s) until it answers on its socket. Its
/// messages go to a log in the runtime folder, to explain a failure.
fn start_mpv(list: &str, start: usize, video: bool) -> std::io::Result<()> {
    let socket = socket().ok_or_else(|| std::io::Error::other("no runtime folder"))?;
    let log = runtime_file("meridian-player.log")
        .and_then(|p| std::fs::File::create(p).ok())
        .map_or_else(std::process::Stdio::null, std::process::Stdio::from);
    use std::os::unix::process::CommandExt;
    let mut mpv = std::process::Command::new("mpv");
    mpv.args([
        "--no-terminal",
        "--msg-level=all=warn",
        "--title=Media Player",
    ]);
    if video {
        mpv.args([
            // Its picture window: the compositor shows it in the media
            // panel (D105), never as an ordinary window.
            "--wayland-app-id=meridian-video",
            "--force-window=yes",
            "--border=no",
            // The panel draws the controls; mpv shows none of its own.
            "--osc=no",
            "--osd-level=0",
            "--input-default-bindings=no",
            "--input-vo-keyboard=no",
            // Not held back while the panel is closed and nothing draws it.
            "--wayland-disable-vsync=yes",
            "--hwdec=auto-safe",
            // Subtitles beside the film are used when there, shown above
            // the panel's controls (they cover the film's lower part).
            "--sub-auto=fuzzy",
            "--sub-margin-y=190",
            // At the end, the last picture stays (the panel says so).
            "--keep-open=yes",
            // Carry on where you stopped (step 6): mpv keeps a note of
            // where each film was left, which the Video Library reads.
            "--save-position-on-quit=yes",
            "--write-filename-in-watch-later-config=yes",
            "--watch-later-options=start",
            "--idle=no",
        ]);
    } else {
        mpv.args([
            "--no-video",
            "--force-window=no",
            // Gone when the list ends; opened again from Nexus.
            "--idle=no",
        ]);
    }
    if let Some(dir) = crate::videos::watch_later_dir() {
        let _ = std::fs::create_dir_all(&dir);
        mpv.arg(format!("--watch-later-dir={}", dir.display()));
    }
    let mut child = mpv
        .arg(format!("--input-ipc-server={}", socket.display()))
        .arg(format!("--playlist-start={start}"))
        .arg(format!("--playlist={list}"))
        // The Equalizer's settings, from the start.
        .arg(format!("--af={}", crate::music::Kept::load().eq.filters()))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(log)
        // Keeps playing when the program that started it ends.
        .process_group(0)
        .spawn()?;
    for _ in 0..80 {
        if command(serde_json::json!(["get_property", "pid"])).is_some() {
            let kind = if video { "video" } else { "music" };
            command(serde_json::json!(["set_property", KIND, kind]));
            return Ok(());
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(std::io::Error::other(format!(
                "the player stopped: {status}"
            )));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Slow, but still going: let it carry on.
    Ok(())
}

/// A song's details, from the file.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Song {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The album's artist when it differs from the song's (a compilation).
    #[serde(default)]
    pub album_artist: String,
    pub year: Option<u32>,
    /// Its place on the album (track, and disc for several discs).
    #[serde(default)]
    pub track: Option<u32>,
    #[serde(default)]
    pub disc: Option<u32>,
    /// It has a picture (its cover) inside.
    #[serde(default)]
    pub has_cover: bool,
    /// Microseconds (0: unknown).
    pub length: i64,
    /// "MP3", "FLAC"...
    pub kind: String,
}

/// Reads a song's details (the file's name if it has no title).
pub fn song(path: &Path) -> Song {
    use lofty::prelude::*;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let kind = path
        .extension()
        .map(|e| e.to_string_lossy().to_uppercase())
        .unwrap_or_default();
    let mut song = Song {
        path: path.to_path_buf(),
        title: name,
        kind,
        ..Song::default()
    };
    let Ok(file) = lofty::read_from_path(path) else {
        return song;
    };
    song.length = i64::try_from(file.properties().duration().as_micros()).unwrap_or(0);
    if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
        if let Some(t) = tag.title().filter(|t| !t.trim().is_empty()) {
            song.title = t.into_owned();
        }
        song.artist = tag.artist().map(|a| a.into_owned()).unwrap_or_default();
        song.album = tag.album().map(|a| a.into_owned()).unwrap_or_default();
        song.year = tag.year();
        song.track = tag.track();
        song.has_cover = !tag.pictures().is_empty();
        song.disc = tag.disk();
        song.album_artist = tag
            .get_string(&lofty::tag::ItemKey::AlbumArtist)
            .map(str::to_string)
            .unwrap_or_default();
    }
    song
}

/// The picture inside a music file (its cover), if it has one.
pub fn embedded_cover(path: &Path) -> Option<Vec<u8>> {
    use lofty::prelude::*;
    let file = lofty::read_from_path(path).ok()?;
    let tag = file.primary_tag().or_else(|| file.first_tag())?;
    let picture = tag
        .pictures()
        .iter()
        .find(|p| p.pic_type() == lofty::picture::PictureType::CoverFront)
        .or_else(|| tag.pictures().first())?;
    Some(picture.data().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_files_are_known_by_their_ending() {
        assert!(is_audio(Path::new("/m/Song.MP3")));
        assert!(is_audio(Path::new("/m/a.flac")));
        assert!(!is_audio(Path::new("/m/film.mkv")));
        assert!(!is_audio(Path::new("/m/notes")));
    }

    #[test]
    fn the_queue_is_the_folders_music_in_name_order() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("meridian-queue-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        for name in ["b.mp3", "A.flac", "c.txt", "d.ogg"] {
            std::fs::write(dir.join(name), b"")?;
        }
        let (songs, at) = queue_for(&dir.join("b.mp3"));
        let names: Vec<String> = songs
            .iter()
            .filter_map(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["A.flac", "b.mp3", "d.ogg"]);
        assert_eq!(at, 1);
        // A song without tags is named after its file.
        assert_eq!(song(&dir.join("d.ogg")).title, "d");
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
