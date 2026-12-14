//! What's playing (D104): music and video players announce it through MPRIS,
//! a standard every player uses (Brave and YouTube, VLC, Spotify...).
//!
//! The top bar's media pill and the pull-down shelf read it here. Nothing
//! checks on a timer: players send a signal when anything changes (a new
//! song, pause, a jump to another spot), and the playing position is
//! worked out from the last one they reported and the time since.

use std::collections::HashMap;
use std::time::Instant;

use futures_util::StreamExt;
use zbus::zvariant::{OwnedValue, Value};

/// Every player's D-Bus name starts with this.
const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Playing,
    Paused,
    Stopped,
}

/// The song or video a player is on.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// The player's D-Bus name ("org.mpris.MediaPlayer2.brave.instance123").
    pub player: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The cover picture: a file:// or https:// address, if any.
    pub art: Option<String>,
    pub status: Status,
    /// Microseconds; 0 when the player doesn't say (a live stream).
    pub length: i64,
    /// Where it was when last reported, in microseconds, and when.
    pub position: i64,
    pub at: Instant,
    /// Playback speed (1.0 normally).
    pub rate: f64,
    /// The track's own name, needed to jump to a spot in it.
    pub track_id: String,
    pub can_seek: bool,
    /// The file or web address being played, if the player says.
    pub url: Option<String>,
    /// 0 to 1.
    pub volume: f64,
    pub shuffle: bool,
    pub repeat: Repeat,
}

/// Repeat: off, the whole list, or the one song.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Track {
    /// The position now, in microseconds: the last report plus the time
    /// since, while playing.
    pub fn position_now(&self, now: Instant) -> i64 {
        let gone = if self.status == Status::Playing {
            (now.saturating_duration_since(self.at).as_secs_f64() * self.rate * 1e6) as i64
        } else {
            0
        };
        let p = self.position + gone;
        if self.length > 0 {
            p.clamp(0, self.length)
        } else {
            p.max(0)
        }
    }
}

/// "3:07" (or "1:02:03") for microseconds.
pub fn time_text(micros: i64) -> String {
    let s = (micros.max(0) / 1_000_000) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn text(v: &Value<'_>) -> Option<String> {
    match v {
        Value::Str(s) => Some(s.as_str().to_string()),
        Value::ObjectPath(p) => Some(p.as_str().to_string()),
        Value::Value(inner) => text(inner),
        _ => None,
    }
}

fn texts(v: &Value<'_>) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(text).collect(),
        Value::Value(inner) => texts(inner),
        other => text(other).into_iter().collect(),
    }
}

fn number(v: &Value<'_>) -> Option<i64> {
    match v {
        Value::I64(n) => Some(*n),
        Value::U64(n) => i64::try_from(*n).ok(),
        Value::I32(n) => Some(i64::from(*n)),
        Value::U32(n) => Some(i64::from(*n)),
        Value::F64(n) => Some(*n as i64),
        Value::Value(inner) => number(inner),
        _ => None,
    }
}

/// A track from a player's properties (`GetAll` on the Player interface).
pub fn track_from(player: &str, props: &HashMap<String, OwnedValue>, now: Instant) -> Track {
    let get = |k: &str| props.get(k).map(|v| &**v);
    let status = match get("PlaybackStatus").and_then(text).as_deref() {
        Some("Playing") => Status::Playing,
        Some("Paused") => Status::Paused,
        _ => Status::Stopped,
    };
    let meta: HashMap<String, Value<'_>> = match get("Metadata") {
        Some(Value::Dict(d)) => d
            .iter()
            .filter_map(|(k, v)| Some((text(k)?, v.try_clone().ok()?)))
            .collect(),
        _ => HashMap::new(),
    };
    let m = |k: &str| meta.get(k);
    let title = m("xesam:title").and_then(text).unwrap_or_default();
    Track {
        player: player.to_string(),
        title,
        artist: m("xesam:artist").map(texts).unwrap_or_default().join(", "),
        album: m("xesam:album").and_then(text).unwrap_or_default(),
        art: m("mpris:artUrl").and_then(text).filter(|a| !a.is_empty()),
        status,
        length: m("mpris:length").and_then(number).unwrap_or(0),
        position: get("Position").and_then(number).unwrap_or(0),
        at: now,
        rate: match get("Rate") {
            Some(Value::F64(r)) if *r > 0.0 => *r,
            _ => 1.0,
        },
        track_id: m("mpris:trackid").and_then(text).unwrap_or_default(),
        can_seek: matches!(get("CanSeek"), Some(Value::Bool(true))),
        url: m("xesam:url").and_then(text).filter(|u| !u.is_empty()),
        volume: match get("Volume") {
            Some(Value::F64(v)) => v.clamp(0.0, 1.0),
            _ => 1.0,
        },
        shuffle: matches!(get("Shuffle"), Some(Value::Bool(true))),
        repeat: match get("LoopStatus").and_then(text).as_deref() {
            Some("Track") => Repeat::One,
            Some("Playlist") => Repeat::All,
            _ => Repeat::Off,
        },
    }
}

/// Which player the pill shows: one that's playing (the one shown before,
/// if it still is), else a paused one (again the one shown before first).
/// Stopped players and ones with nothing loaded don't count.
pub fn choose(tracks: Vec<Track>, before: Option<&str>) -> Option<Track> {
    let usable: Vec<Track> = tracks
        .into_iter()
        .filter(|t| t.status != Status::Stopped && !t.title.is_empty())
        .collect();
    let pick = |status: Status| {
        usable
            .iter()
            .filter(|t| t.status == status)
            .max_by_key(|t| Some(t.player.as_str()) == before)
            .cloned()
    };
    pick(Status::Playing).or_else(|| pick(Status::Paused))
}

async fn read_all(conn: &zbus::Connection) -> Vec<Track> {
    let Ok(dbus) = zbus::fdo::DBusProxy::new(conn).await else {
        return Vec::new();
    };
    let Ok(names) = dbus.list_names().await else {
        return Vec::new();
    };
    let mut tracks = Vec::new();
    let now = Instant::now();
    for name in names
        .iter()
        .map(|n| n.as_str())
        .filter(|n| n.starts_with(PREFIX))
    {
        let reply = conn
            .call_method(Some(name), PATH, Some(PROPERTIES), "GetAll", &(PLAYER,))
            .await;
        if let Ok(reply) = reply {
            if let Ok(props) = reply.body().deserialize::<HashMap<String, OwnedValue>>() {
                tracks.push(track_from(name, &props, now));
            }
        }
    }
    tracks
}

/// What's playing, each time it changes (`None`: nothing). Sent once at the
/// start, then on every player signal.
pub fn feed() -> impl futures_util::Stream<Item = Option<Track>> {
    iced::stream::channel(8, async |mut out| {
        use futures_util::SinkExt;
        let Ok(conn) = zbus::Connection::session().await else {
            return;
        };
        // Players coming and going, their changes and their jumps.
        let rules = [
            zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface("org.freedesktop.DBus")
                .and_then(|b| b.member("NameOwnerChanged"))
                .and_then(|b| b.arg0ns("org.mpris.MediaPlayer2"))
                .map(|b| b.build()),
            zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .path(PATH)
                .and_then(|b| b.interface(PROPERTIES))
                .map(|b| b.build()),
            zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .path(PATH)
                .and_then(|b| b.interface(PLAYER))
                .map(|b| b.build()),
        ];
        let mut streams = Vec::new();
        for rule in rules.into_iter().flatten() {
            if let Ok(s) = zbus::MessageStream::for_match_rule(rule, &conn, Some(32)).await {
                streams.push(s);
            }
        }
        let mut news = futures_util::stream::select_all(streams);
        let mut shown: Option<Track> = None;
        loop {
            let tracks = read_all(&conn).await;
            let next = choose(tracks, shown.as_ref().map(|t| t.player.as_str()));
            if next != shown {
                shown.clone_from(&next);
                if out.send(next).await.is_err() {
                    return;
                }
            }
            // Wait for news, then let a burst settle (a new song sends
            // several changes at once).
            if news.next().await.is_none() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            while let Some(Some(_)) = futures_util::FutureExt::now_or_never(news.next()) {}
        }
    })
}

async fn call(
    player: &str,
    method: &str,
    body: impl serde::Serialize + zbus::zvariant::DynamicType,
) {
    let Ok(conn) = zbus::Connection::session().await else {
        return;
    };
    if let Err(e) = conn
        .call_method(Some(player), PATH, Some(PLAYER), method, &body)
        .await
    {
        tracing::warn!("media {method}: {e}");
    }
}

pub async fn play_pause(player: String) {
    call(&player, "PlayPause", ()).await;
}

pub async fn next(player: String) {
    call(&player, "Next", ()).await;
}

pub async fn previous(player: String) {
    call(&player, "Previous", ()).await;
}

/// Stop & Close: Pause (not every player obeys Stop; Brave's tab stays
/// open either way).
pub async fn pause(player: String) {
    call(&player, "Pause", ()).await;
}

/// Sets one of the player's settings (Volume, Shuffle, LoopStatus).
async fn set(player: &str, name: &str, value: Value<'_>) {
    let Ok(conn) = zbus::Connection::session().await else {
        return;
    };
    if let Err(e) = conn
        .call_method(
            Some(player),
            PATH,
            Some(PROPERTIES),
            "Set",
            &(PLAYER, name, value),
        )
        .await
    {
        tracing::warn!("media {name}: {e}");
    }
}

pub async fn set_volume(player: String, volume: f64) {
    set(&player, "Volume", Value::F64(volume.clamp(0.0, 1.0))).await;
}

pub async fn set_shuffle(player: String, on: bool) {
    set(&player, "Shuffle", Value::Bool(on)).await;
}

pub async fn set_repeat(player: String, repeat: Repeat) {
    let status = match repeat {
        Repeat::Off => "None",
        Repeat::All => "Playlist",
        Repeat::One => "Track",
    };
    set(&player, "LoopStatus", Value::from(status)).await;
}

/// Jumps to `micros` in the current track.
pub async fn set_position(player: String, track_id: String, micros: i64) {
    let Ok(path) = zbus::zvariant::ObjectPath::try_from(track_id.as_str()) else {
        return;
    };
    call(&player, "SetPosition", (path, micros.max(0))).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(player: &str, status: Status) -> Track {
        Track {
            player: player.into(),
            title: "Song".into(),
            artist: String::new(),
            album: String::new(),
            art: None,
            status,
            length: 200_000_000,
            position: 10_000_000,
            at: Instant::now(),
            rate: 1.0,
            track_id: "/t/1".into(),
            can_seek: true,
            url: None,
            volume: 1.0,
            shuffle: false,
            repeat: Repeat::Off,
        }
    }

    #[test]
    fn playing_wins_and_the_shown_player_stays() {
        let a = track("a", Status::Paused);
        let b = track("b", Status::Playing);
        let c = track("c", Status::Playing);
        let chosen = choose(vec![a.clone(), b.clone(), c.clone()], Some("c"));
        assert_eq!(chosen.map(|t| t.player), Some("c".to_string()));
        let chosen = choose(vec![a.clone(), track("s", Status::Stopped)], None);
        assert_eq!(chosen.map(|t| t.player), Some("a".to_string()));
        assert_eq!(choose(vec![track("s", Status::Stopped)], None), None);
    }

    #[test]
    fn position_runs_only_while_playing_and_stays_inside_the_track() {
        let mut t = track("a", Status::Paused);
        let later = t.at + std::time::Duration::from_secs(5);
        assert_eq!(t.position_now(later), 10_000_000);
        t.status = Status::Playing;
        assert_eq!(t.position_now(later), 15_000_000);
        let much_later = t.at + std::time::Duration::from_secs(9999);
        assert_eq!(t.position_now(much_later), 200_000_000);
    }

    #[test]
    fn times_read_like_a_clock() {
        assert_eq!(time_text(187_000_000), "3:07");
        assert_eq!(time_text(3_723_000_000), "1:02:03");
        assert_eq!(time_text(-5), "0:00");
    }
}
