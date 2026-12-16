//! The big media panel (D105): opened with the shelf's [ ] button
//! (Amana's own player only), by opening a music file in Nexus, or from
//! the drawer (Media Player, straight to the Library). Flush under the top
//! bar like the shelf, 640 × 344.
//!
//! **Now Playing:** the cover, the song, the heart (save the album), the
//! bars showing how far along it is, the songs coming up (click one to
//! play it), and at the bottom shuffle, previous / play-pause / next,
//! repeat and the volume. **Library** (step 3): the albums in the Music
//! folder, in `media_library.rs`. **Equalizer** (step 4): in
//! `media_eq.rs`. The [-]
//! button goes back to the small shelf; Escape or a click elsewhere closes
//! it, and the music keeps playing.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::widget::{
    button, column, container, image, mouse_area, pick_list, pin, row, slider, stack,
    text, Space,
};
use iced::{Alignment, Color, Element, Length, Point, Subscription, Task, Theme};
use meridian_config::words::{t, tf};
use meridian_shell::mpris::{self, Repeat, Status, Track};
use meridian_shell::music::{Album, Filter, Kept};
use meridian_shell::player::{self, Song};

use crate::media_library::{self, Lib, OrderChoice};
use crate::media_shelf::{art_source, bar_heights, cover, wave};
use crate::style::Look;
use crate::symbols::{self, Symbol};

pub(crate) const NAMESPACE: &str = "meridian-media-full-panel";

const W: f32 = 640.0;
const H: f32 = 344.0;
const NAV_H: f32 = 40.0;
const DECK_H: f32 = 56.0;
const COVER: f32 = 120.0;
const SMALL: f32 = 36.0;
const BARS: usize = 48;

pub(crate) struct Full {
    look: Look,
    screen_w: f32,
    track: Option<Track>,
    now: Instant,
    /// The big cover, and the address it came from.
    cover: Option<(String, image::Handle)>,
    /// The songs in the list, and which one plays.
    songs: Vec<Song>,
    current: Option<usize>,
    /// Which song the list was last read for.
    list_for: String,
    /// The small covers in the list.
    small: HashMap<PathBuf, image::Handle>,
    /// The list is shuffled (Amana's own player; asked from mpv).
    shuffled: bool,
    /// A film (step 5): what mpv says about it, the seek bar while it is
    /// dragged, and where the compositor was told to show it.
    film: crate::media_watch::Film,
    scrub: Option<f32>,
    /// What the compositor was last told (None: nothing yet this
    /// opening, so the first answer is always sent).
    video_area: Option<crate::media_watch::Show>,
    /// The Video Library (step 6), and whether it was read yet.
    vlib: crate::media_videolib::VidLib,
    vlib_read: bool,
    /// Full screen (step 7), the screen's height, and when the mouse last
    /// moved (the controls fade after a few seconds).
    full_screen: bool,
    screen_h: f32,
    /// A question to mpv is on its way (no second one meanwhile).
    asking: bool,
    /// The sound devices (speakers, headphones...): the button at the
    /// bottom left shows the one in use and switches to another.
    outputs: crate::status::sound::Devices,
    last_move: Instant,
    /// Seconds a film has played with the panel open (where it was left
    /// is noted every 15).
    ticks: u32,
    tab: Tab,
    lib: Lib,
    /// Saved and recent albums, how the Library is shown.
    kept: Kept,
    /// Opened by a music file: the player is still starting.
    starting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    NowPlaying,
    Library,
    Equalizer,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Close,
    Nothing,
    Resized(iced::Size),
    Track(Option<Track>),
    Cover(String, Option<image::Handle>),
    List(Vec<Song>, Option<usize>, bool),
    Small(PathBuf, Option<image::Handle>),
    Tick,
    /// A film's exact time (seconds) from mpv, and its details if they
    /// were still unknown.
    Synced(Option<f64>, Option<crate::media_watch::Film>),
    PlayPause,
    Previous,
    Next,
    Seek(f32),
    Shuffle,
    Repeat,
    Volume(f32),
    /// The sound devices were read; one was chosen; the list was opened
    /// (read again: headphones may have been plugged in).
    Outputs(crate::status::sound::Devices),
    UseOutput(u32),
    OutputsOpened,
    PlaySong(usize),
    /// The [-] button: back to the small shelf (the panels helper does it).
    Collapse,
    ShowTab(Tab),
    /// The heart: save the playing album, or not any more.
    ToggleSaved,
    // The Library (media_library.rs).
    Albums(Arc<Vec<Album>>),
    AlbumCover(String, Option<image::Handle>),
    LibSearch(String),
    LibFilter(Filter),
    LibOrder(OrderChoice),
    LibGrid(bool),
    LibScrolled(f32),
    PlayAlbum(String),
    // The Equalizer (media_eq.rs).
    EqOn(bool),
    EqPreset(&'static str),
    EqBand(usize, f32),
    EqPreamp(f32),
    /// A slider was let go: the sound changes now.
    EqCommit,
    EqLoudness,
    EqWide,
    EqReset,
    // A film (media_watch.rs).
    FilmRead(crate::media_watch::Film),
    Scrub(f32),
    ScrubDone,
    Skip(i32),
    Subtitles,
    Speed,
    // The Video Library (media_videolib.rs).
    LibVideos(bool),
    Films(
        Arc<Vec<meridian_shell::videos::Film>>,
        Arc<HashMap<PathBuf, f64>>,
    ),
    FilmProbed(Box<meridian_shell::videos::Film>),
    FilmPicture(PathBuf, Option<image::Handle>),
    VidSearch(String),
    VidFolder(Option<String>),
    VidGrid(bool),
    PlayFilm(PathBuf),
    // Step 7.
    FullScreen(bool),
    Pip,
    /// Escape: leaves full screen, or closes the panel.
    Escape,
    MouseMoved,
    Done,
}

/// Opens on the Library (from the drawer) or on Now Playing.
pub(crate) fn open(library: bool) -> (Full, Task<Message>) {
    crate::media_shelf::set_open(true);
    (
        Full {
            look: Look::load().solid(),
            screen_w: 1280.0,
            track: None,
            now: Instant::now(),
            cover: None,
            songs: Vec::new(),
            current: None,
            list_for: String::new(),
            small: HashMap::new(),
            shuffled: false,
            film: crate::media_watch::Film::default(),
            scrub: None,
            video_area: None,
            vlib: crate::media_videolib::VidLib::new(),
            vlib_read: false,
            ticks: 0,
            full_screen: false,
            screen_h: 800.0,
            asking: false,
            last_move: Instant::now(),
            tab: if library {
                Tab::Library
            } else {
                Tab::NowPlaying
            },
            lib: Lib::new(),
            kept: Kept::load(),
            starting: !library,
            outputs: crate::status::sound::Devices::default(),
        },
        Task::batch([
            Task::perform(crate::status::sound::devices(), Message::Outputs),
            media_library::read(),
            // Opened on the Library with films chosen: read them too.
            if library && Kept::load().videos {
                crate::media_videolib::read()
            } else {
                Task::none()
            },
        ]),
    )
}

async fn read_list() -> (Vec<Song>, Option<usize>, bool) {
    tokio::task::spawn_blocking(|| {
        let (paths, current) = player::queue();
        let songs = paths.iter().map(|p| player::song(p)).collect();
        (songs, current, player::shuffled())
    })
    .await
    .unwrap_or_default()
}

pub(crate) fn update(f: &mut Full, message: Message) -> Task<Message> {
    f.now = Instant::now();
    let player = f.track.as_ref().map(|t| t.player.clone());
    let done = |_| Message::Done;
    match message {
        Message::Resized(size) => {
            f.screen_w = size.width;
            f.screen_h = size.height;
            return sync_video(f);
        }
        Message::Track(track) => {
            let Some(track) = track else {
                f.film = crate::media_watch::Film::default();
                // Nothing plays any more (a player starting up hasn't
                // said anything yet). On the Library it stays open.
                return if f.track.is_some() && f.tab == Tab::NowPlaying {
                    Task::done(Message::Close)
                } else {
                    f.track = None;
                    Task::none()
                };
            };
            f.starting = false;
            // An album of ours playing: to the front of Recent.
            if let Some(key) = playing_album(f, &track).map(|a| a.key.clone()) {
                if f.kept.recent.first() != Some(&key) {
                    f.kept.played(&key);
                    f.kept.save();
                }
            }
            let mut tasks = Vec::new();
            match art_source(&track) {
                Some(art) if f.cover.as_ref().map(|(a, _)| a) != Some(&art) => {
                    tasks.push(Task::perform(cover(art.clone(), 240, 28.0), move |h| {
                        Message::Cover(art.clone(), h)
                    }));
                }
                Some(_) => {}
                None => f.cover = None,
            }
            // A new song: the list may have moved on.
            let key = format!("{}|{}", track.track_id, track.title);
            if key != f.list_for {
                f.list_for = key;
                tasks.push(Task::perform(read_list(), |(s, c, sh)| Message::List(s, c, sh)));
                if is_film(&track) {
                    tasks.push(Task::perform(
                        async {
                            tokio::task::spawn_blocking(crate::media_watch::read_film)
                                .await
                                .unwrap_or_default()
                        },
                        Message::FilmRead,
                    ));
                }
            }
            f.track = Some(track);
            tasks.push(sync_video(f));
            return Task::batch(tasks);
        }
        Message::Cover(art, handle) => f.cover = handle.map(|h| (art, h)),
        Message::List(songs, current, shuffled) => {
            f.shuffled = shuffled;
            let tasks: Vec<Task<Message>> = songs
                .iter()
                .filter(|s| !f.small.contains_key(&s.path))
                .map(|s| {
                    let path = s.path.clone();
                    let address = path.display().to_string();
                    Task::perform(cover(address, 72, 16.0), move |h| {
                        Message::Small(path.clone(), h)
                    })
                })
                .collect();
            f.songs = songs;
            f.current = current;
            return Task::batch(tasks);
        }
        Message::Small(path, handle) => {
            if let Some(h) = handle {
                f.small.insert(path, h);
            }
        }
        Message::PlayPause => {
            if let Some(p) = player {
                if player::is_ours(&p) {
                    return blocking(player::play_pause);
                }
                return Task::perform(mpris::play_pause(p), done);
            }
        }
        Message::Previous => {
            if let Some(p) = player {
                return Task::perform(mpris::previous(p), done);
            }
        }
        Message::Next => {
            if let Some(p) = player {
                return Task::perform(mpris::next(p), done);
            }
        }
        Message::Seek(fraction) => {
            if let Some(t) = &f.track {
                if t.can_seek && t.length > 0 {
                    let to = (t.length as f64 * f64::from(fraction)) as i64;
                    return Task::perform(
                        mpris::set_position(t.player.clone(), t.track_id.clone(), to),
                        done,
                    );
                }
            }
        }
        Message::Shuffle => {
            if let Some(t) = &mut f.track {
                let task = if player::is_ours(&t.player) {
                    f.shuffled = !f.shuffled;
                    let on = f.shuffled;
                    Task::perform(
                        async move {
                            let _ =
                                tokio::task::spawn_blocking(move || player::set_shuffled(on)).await;
                        },
                        done,
                    )
                } else {
                    t.shuffle = !t.shuffle;
                    Task::perform(mpris::set_shuffle(t.player.clone(), t.shuffle), done)
                };
                // The order changed: read the list again.
                return task.chain(Task::perform(read_list(), |(s, c, sh)| Message::List(s, c, sh)));
            }
        }
        Message::Repeat => {
            if let Some(t) = &mut f.track {
                // Off → all → one → off.
                t.repeat = match t.repeat {
                    Repeat::Off => Repeat::All,
                    Repeat::All => Repeat::One,
                    Repeat::One => Repeat::Off,
                };
                return Task::perform(mpris::set_repeat(t.player.clone(), t.repeat), done);
            }
        }
        Message::Volume(v) => {
            if let Some(t) = &mut f.track {
                t.volume = f64::from(v);
                return Task::perform(mpris::set_volume(t.player.clone(), t.volume), done);
            }
        }
        Message::PlaySong(i) => {
            f.current = Some(i);
            return Task::perform(
                async move {
                    let _ = tokio::task::spawn_blocking(move || player::play_index(i)).await;
                },
                done,
            );
        }
        Message::ShowTab(tab) => {
            f.tab = tab;
            let video = sync_video(f);
            if tab == Tab::Library {
                if videos_shown(f) {
                    return Task::batch([video, read_videos(f)]);
                }
                return Task::batch([video, media_library::covers_in_view(&mut f.lib, &f.kept)]);
            }
            return video;
        }
        Message::LibVideos(on) => {
            f.kept.videos = on;
            f.kept.save();
            if on {
                return read_videos(f);
            }
            return media_library::covers_in_view(&mut f.lib, &f.kept);
        }
        Message::Films(films, resume) => {
            return crate::media_videolib::films_read(&mut f.vlib, films, resume);
        }
        Message::FilmProbed(film) => {
            return crate::media_videolib::film_probed(&mut f.vlib, *film);
        }
        Message::FilmPicture(path, handle) => {
            crate::media_videolib::picture_read(&mut f.vlib, path, handle);
        }
        Message::VidSearch(words) => {
            f.vlib.search = words;
            return crate::media_videolib::pictures(&mut f.vlib);
        }
        Message::VidFolder(folder) => {
            f.vlib.folder = folder;
            return crate::media_videolib::pictures(&mut f.vlib);
        }
        Message::VidGrid(grid) => {
            f.kept.video_grid = grid;
            f.kept.save();
        }
        Message::FullScreen(on) => {
            // The panels helper also lets the panel over the top bar.
            f.full_screen = on;
            f.last_move = Instant::now();
            return sync_video(f);
        }
        Message::Pip => {
            f.full_screen = false;
            f.video_area = Some(crate::media_watch::Show::Pip);
            return Task::perform(
                crate::media_watch::show_at(crate::media_watch::Show::Pip),
                |()| Message::Close,
            );
        }
        Message::Escape => {
            if f.full_screen {
                return update(f, Message::FullScreen(false));
            }
            return Task::done(Message::Close);
        }
        Message::MouseMoved => f.last_move = Instant::now(),
        Message::Outputs(devices) => f.outputs = devices,
        Message::OutputsOpened => {
            return Task::perform(crate::status::sound::devices(), Message::Outputs);
        }
        Message::UseOutput(id) => {
            return Task::perform(
                async move {
                    crate::status::sound::wpctl(vec!["set-default".into(), id.to_string()]).await;
                    crate::status::sound::devices().await
                },
                Message::Outputs,
            );
        }
        Message::PlayFilm(path) => {
            f.tab = Tab::NowPlaying;
            f.starting = f.track.is_none();
            return blocking(move || {
                let _ = player::play(&[path], 0);
            });
        }
        Message::FilmRead(film) => f.film = film,
        Message::Scrub(at) => f.scrub = Some(at),
        Message::ScrubDone => {
            if let Some(at) = f.scrub.take() {
                return update(f, Message::Seek(at));
            }
        }
        Message::Skip(seconds) => {
            return blocking(move || {
                player::command(serde_json::json!(["seek", seconds, "relative"]));
            });
        }
        Message::Subtitles => {
            f.film.subtitles_on = !f.film.subtitles_on;
            let on = f.film.subtitles_on;
            return blocking(move || {
                player::command(serde_json::json!(["set_property", "sub-visibility", on]));
            });
        }
        Message::Speed => {
            f.film.speed = crate::media_watch::next_speed(f.film.speed);
            let speed = f.film.speed;
            return blocking(move || {
                player::command(serde_json::json!(["set_property", "speed", speed]));
            });
        }
        Message::ToggleSaved => {
            if let Some(key) = f
                .track
                .as_ref()
                .and_then(|t| playing_album(f, t))
                .map(|a| a.key.clone())
            {
                f.kept.toggle_saved(&key);
                f.kept.save();
            }
        }
        Message::Albums(albums) => {
            let task = media_library::albums_read(&mut f.lib, &f.kept, albums);
            // Recent, from the song already playing.
            if let Some(key) = f
                .track
                .as_ref()
                .and_then(|t| playing_album(f, t))
                .map(|a| a.key.clone())
            {
                if f.kept.recent.first() != Some(&key) {
                    f.kept.played(&key);
                    f.kept.save();
                }
            }
            return task;
        }
        Message::AlbumCover(key, handle) => media_library::cover_read(&mut f.lib, key, handle),
        Message::LibSearch(words) => {
            f.lib.search = words;
            return media_library::covers_in_view(&mut f.lib, &f.kept);
        }
        Message::LibFilter(filter) => {
            f.lib.filter = filter;
            return media_library::covers_in_view(&mut f.lib, &f.kept);
        }
        Message::LibOrder(OrderChoice(order)) => {
            f.kept.order = order;
            f.kept.save();
            return media_library::covers_in_view(&mut f.lib, &f.kept);
        }
        Message::LibGrid(grid) => {
            f.kept.grid = grid;
            f.kept.save();
            return media_library::covers_in_view(&mut f.lib, &f.kept);
        }
        Message::LibScrolled(y) => return media_library::scrolled(&mut f.lib, &f.kept, y),
        Message::EqBand(band, gain) => {
            if let Some(g) = f.kept.eq.gains.get_mut(band) {
                *g = gain;
            }
        }
        Message::EqPreamp(db) => f.kept.eq.preamp = db,
        Message::EqOn(_)
        | Message::EqPreset(_)
        | Message::EqCommit
        | Message::EqLoudness
        | Message::EqWide
        | Message::EqReset => {
            let eq = &mut f.kept.eq;
            match message {
                Message::EqOn(on) => eq.on = on,
                Message::EqPreset(name) => {
                    eq.use_preset(name);
                    // Choosing a preset means wanting to hear it.
                    eq.on = true;
                }
                Message::EqLoudness => eq.loudness = !eq.loudness,
                Message::EqWide => eq.wide = !eq.wide,
                Message::EqReset => eq.reset(),
                _ => {}
            }
            f.kept.save();
            let eq = f.kept.eq.clone();
            return Task::perform(
                async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        meridian_shell::equalizer::apply(&eq)
                    })
                    .await;
                },
                done,
            );
        }
        Message::PlayAlbum(key) => {
            let Some(album) = f.lib.album(&key) else {
                return Task::none();
            };
            let songs: Vec<PathBuf> = album.songs.iter().map(|s| s.path.clone()).collect();
            f.kept.played(&key);
            f.kept.save();
            f.tab = Tab::NowPlaying;
            f.starting = f.track.is_none();
            return Task::perform(
                async move {
                    let _ = tokio::task::spawn_blocking(move || player::play(&songs, 0)).await;
                },
                done,
            );
        }
        // Once a second while a film plays: the exact time from mpv (a
        // slow computer plays a little slower than the clock), and the
        // film's size once mpv knows it.
        Message::Tick if showing_film(f) && !f.asking => {
            f.asking = true;
            let ask_film = f.film.quality.is_empty();
            f.ticks += 1;
            let note = f.ticks.is_multiple_of(15);
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        let at = player::command(serde_json::json!(["get_property", "time-pos"]))
                            .and_then(|v| v.as_f64());
                        let film = ask_film.then(crate::media_watch::read_film);
                        // Where the film was left, in case the computer is
                        // switched off without stopping it.
                        if note {
                            player::note_where();
                        }
                        (at, film)
                    })
                    .await
                    .unwrap_or((None, None))
                },
                |(at, film)| Message::Synced(at, film),
            );
        }
        Message::Synced(at, film) => {
            f.asking = false;
            if let (Some(seconds), Some(t)) = (at, f.track.as_mut()) {
                t.position = (seconds * 1e6) as i64;
                t.at = Instant::now();
            }
            if let Some(film) = film {
                f.film = film;
            }
        }
        Message::Close | Message::Nothing | Message::Tick | Message::Collapse | Message::Done => {}
    }
    Task::none()
}

/// Runs a quick blocking call to the player off the screen's thread.
fn blocking(work: impl FnOnce() + Send + 'static) -> Task<Message> {
    Task::perform(
        async move {
            let _ = tokio::task::spawn_blocking(work).await;
        },
        |()| Message::Done,
    )
}

/// The Library shows films: while a film plays, or when chosen.
fn videos_shown(f: &Full) -> bool {
    showing_film(f) || f.kept.videos
}

/// Reads the Videos folder, once per opening.
fn read_videos(f: &mut Full) -> Task<Message> {
    if f.vlib_read {
        return crate::media_videolib::pictures(&mut f.vlib);
    }
    f.vlib_read = true;
    crate::media_videolib::read()
}

/// The track is a film of our own player (step 5).
fn is_film(track: &Track) -> bool {
    player::is_ours(&track.player) && track.url.as_deref().is_some_and(player::is_video_url)
}

fn showing_film(f: &Full) -> bool {
    f.track.as_ref().is_some_and(is_film)
}

/// Tells the compositor where the film shows: under the tabs while
/// Watching, nowhere otherwise.
fn sync_video(f: &mut Full) -> Task<Message> {
    use crate::media_watch::Show;
    let show = if !(showing_film(f) && f.tab == Tab::NowPlaying) {
        Show::Hidden
    } else if f.full_screen {
        Show::Full
    } else {
        let x = ((f.screen_w - crate::media_watch::W) / 2.0).max(0.0) as i32;
        let top = NAV_H as i32;
        Show::Area(
            x,
            top,
            crate::media_watch::W as i32,
            crate::media_watch::H as i32 - top,
        )
    };
    if f.video_area == Some(show) {
        return Task::none();
    }
    f.video_area = Some(show);
    Task::perform(crate::media_watch::show_at(show), |()| Message::Done)
}

/// The album (in the Library) of the song playing, if it is ours.
fn playing_album<'a>(f: &'a Full, track: &Track) -> Option<&'a Album> {
    if !player::is_ours(&track.player) {
        return None;
    }
    let url = track.url.as_ref()?;
    let path = url
        .strip_prefix("file://")
        .map(crate::media_shelf::percent_decode)?;
    f.lib.album_with(std::path::Path::new(&path))
}

/// A round icon button; `on` lights it in the accent colour.
fn icon_button<'a>(
    look: Look,
    symbol: Symbol,
    size: f32,
    icon: u32,
    on: bool,
    press: Message,
) -> Element<'a, Message> {
    let ink = if on { look.accent } else { look.text };
    button(
        container(
            image(symbols::handle(symbol, icon, crate::style::rgb(ink)))
                .width(icon as f32)
                .height(icon as f32),
        )
        .center(Length::Fill),
    )
    .width(size)
    .height(size)
    .padding(0)
    .style(move |_, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed).then_some(
            iced::Background::Color(Color {
                a: 0.12,
                ..look.text
            }),
        ),
        border: iced::Border {
            radius: (size / 2.0).into(),
            ..iced::Border::default()
        },
        ..button::Style::default()
    })
    .on_press(press)
    .into()
}

fn bold() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Bold,
        ..crate::style::font()
    }
}

fn semibold() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Semibold,
        ..crate::style::font()
    }
}

/// The strip along the top: the Now Playing tab, where the music comes
/// from, and [-].
fn nav<'a>(
    look: Look,
    kind: &str,
    tab: Tab,
    film: Option<String>,
    videos: Option<bool>,
) -> Element<'a, Message> {
    // A film: Watching and Library.
    let choices = if film.is_some() {
        vec![
            (Tab::NowPlaying, crate::media_watch::tab_name().to_string()),
            (Tab::Library, t("Library").to_string()),
        ]
    } else {
        vec![
            (Tab::NowPlaying, t("Now Playing").to_string()),
            (Tab::Library, t("Library").to_string()),
            (Tab::Equalizer, t("Equalizer").to_string()),
        ]
    };
    let tabs = media_library::segments(look, choices, tab, Message::ShowTab);
    let dot = container(Space::new().width(6).height(6)).style(move |_: &Theme| container::Style {
        background: Some(iced::Background::Color(look.accent)),
        border: iced::Border {
            radius: 3.0.into(),
            ..iced::Border::default()
        },
        ..container::Style::default()
    });
    let mut source = match &film {
        Some(badge) => row![text(badge.clone())
            .size(10.5)
            .font(iced::Font::MONOSPACE)
            .color(look.text_2)],
        None => row![dot, text(t("Local Library")).size(11).color(look.text_2)],
    }
    .spacing(7)
    .align_y(Alignment::Center);
    if film.is_none() && !kind.is_empty() {
        source = source.push(text("·").size(11).color(look.text_2)).push(
            text(kind.to_string())
                .size(10.5)
                .font(iced::Font::MONOSPACE)
                .color(look.text_2),
        );
    }
    let badge = container(source)
        .padding([4, 10])
        .style(move |_: &Theme| container::Style {
            border: iced::Border {
                radius: 12.0.into(),
                color: look.line,
                width: 1.0,
            },
            ..container::Style::default()
        });
    // On the Library: the Music | Videos switch in the badge's place.
    let right: Element<'a, Message> = match videos {
        Some(on) => media_library::segments(
            look,
            vec![(false, t("Music").to_string()), (true, t("Videos").to_string())],
            on,
            Message::LibVideos,
        ),
        None => badge.into(),
    };
    container(
        row![
            tabs,
            Space::new().width(Length::Fill),
            right,
            icon_button(look, Symbol::Collapse, 24.0, 14, false, Message::Collapse),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .height(NAV_H)
    .padding(iced::Padding {
        top: 0.0,
        right: 6.0,
        bottom: 0.0,
        left: 16.0,
    })
    .align_y(Alignment::Center)
    .into()
}

/// A thin line between parts of the panel.
fn rule<'a>(look: Look, across: bool) -> Element<'a, Message> {
    let line = container(Space::new()).style(move |_: &Theme| container::Style {
        background: Some(iced::Background::Color(look.line)),
        ..container::Style::default()
    });
    if across {
        line.width(Length::Fill).height(1).into()
    } else {
        line.width(1).height(Length::Fill).into()
    }
}

/// The song playing: cover, words, bars, times.
fn now_playing<'a>(f: &'a Full, track: &'a Track) -> Element<'a, Message> {
    let look = f.look;
    let big: Element<'a, Message> = match &f.cover {
        Some((_, h)) => image(h.clone())
            .width(COVER)
            .height(COVER)
            .border_radius(14.0)
            .into(),
        None => container(
            image(symbols::handle(
                Symbol::Music,
                40,
                crate::style::rgb(look.text_2),
            ))
            .width(40)
            .height(40),
        )
        .center(COVER)
        .style(move |_: &Theme| container::Style {
            background: Some(iced::Background::Color(Color {
                a: 0.10,
                ..look.text
            })),
            border: iced::Border {
                radius: 14.0.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
        .into(),
    };
    let playing = track.status == Status::Playing;
    let state = if playing { t("Playing") } else { t("Paused") };
    let song = f.current.and_then(|i| f.songs.get(i));
    let album_line = {
        let album = if track.album.is_empty() {
            song.map(|s| s.album.clone()).unwrap_or_default()
        } else {
            track.album.clone()
        };
        let year = song.and_then(|s| s.year).map(|y| y.to_string());
        match (album.is_empty(), year) {
            (false, Some(y)) => format!("{album} · {y}"),
            (false, None) => album,
            (true, Some(y)) => y,
            (true, None) => String::new(),
        }
    };
    let mut words = column![
        row![
            small_bars(look.accent, playing),
            text(state.to_uppercase())
                .size(11)
                .font(bold())
                .color(look.accent),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        text(track.title.clone())
            .size(22)
            .font(bold())
            .color(look.text)
            .wrapping(iced::widget::text::Wrapping::None),
        text(track.artist.clone())
            .size(14)
            .color(Color { a: 0.78, ..look.text })
            .wrapping(iced::widget::text::Wrapping::None),
        text(album_line)
            .size(12)
            .color(look.text_2)
            .wrapping(iced::widget::text::Wrapping::None),
    ];
    // The two chips under the words: Saved and Equalizer.
    let mut chips = row![].spacing(8);
    if let Some(album) = playing_album(f, track) {
        chips = chips.push(heart(look, f.kept.is_saved(&album.key)));
    }
    chips = chips.push(chip(
        look,
        Symbol::Sliders,
        t("Equalizer"),
        Message::ShowTab(Tab::Equalizer),
    ));
    words = words.push(Space::new().height(6)).push(chips);
    let words = words.spacing(4).width(Length::Fill).clip(true);
    let upper = row![big, words].spacing(18).align_y(Alignment::Center);

    let position = track.position_now(f.now);
    let played = if track.length > 0 {
        (position as f64 / track.length as f64) as f32
    } else {
        0.0
    };
    let seekable = track.can_seek && track.length > 0;
    let bars = wave(
        look,
        &bar_heights(track, BARS),
        played,
        34.0,
        3.0,
        seekable.then_some(Message::Seek),
    );
    let mono = iced::Font::MONOSPACE;
    let left = if track.length > 0 {
        format!("−{}", mpris::time_text(track.length - position))
    } else {
        String::new()
    };
    let times = row![
        text(mpris::time_text(position))
            .size(11)
            .font(mono)
            .color(look.accent),
        Space::new().width(Length::Fill),
        text(left).size(11).font(mono).color(look.text_2),
    ];
    container(column![upper, Space::new().height(Length::Fill), bars, times].spacing(8))
        .padding([18, 20])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// A sound device in the list: its name (shortened) and PipeWire's id.
#[derive(Debug, Clone, PartialEq)]
struct OutputChoice {
    id: u32,
    name: String,
}

impl std::fmt::Display for OutputChoice {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.name)
    }
}

/// Bottom left (as in your pictures): headphones and the name of where
/// the sound comes out now; a click lists the others to switch to.
fn output_button(f: &Full) -> Element<'_, Message> {
    let look = f.look;
    let choices: Vec<OutputChoice> = f
        .outputs
        .outputs
        .iter()
        .map(|d| OutputChoice {
            id: d.id,
            name: shorten(&d.name, 22),
        })
        .collect();
    if choices.is_empty() {
        return Space::new().into();
    }
    let chosen = f.outputs.default_output().map(|d| OutputChoice {
        id: d.id,
        name: shorten(&d.name, 22),
    });
    let list = pick_list(choices, chosen, |c: OutputChoice| Message::UseOutput(c.id))
        .on_open(Message::OutputsOpened)
        .text_size(12)
        .padding([4, 6])
        .width(118)
        .style(move |_, _| pick_list::Style {
            text_color: look.text,
            placeholder_color: look.text_2,
            handle_color: Color::TRANSPARENT,
            background: iced::Background::Color(Color::TRANSPARENT),
            border: iced::Border::default(),
        })
        // The list of devices in the theme's colours.
        .menu_style(move |_| iced::overlay::menu::Style {
            background: iced::Background::Color(look.surface),
            border: iced::Border {
                radius: 8.0.into(),
                color: look.line,
                width: 1.0,
            },
            text_color: look.text,
            selected_text_color: look.text,
            selected_background: iced::Background::Color(Color { a: 0.22, ..look.accent }),
            shadow: iced::Shadow::default(),
        });
    container(
        row![
            image(symbols::handle(
                Symbol::Headphones,
                16,
                crate::style::rgb(look.accent),
            ))
            .width(16)
            .height(16),
            list,
        ]
        .spacing(2)
        .align_y(Alignment::Center),
    )
    .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 0.0, left: 10.0 })
    .style(move |_: &Theme| container::Style {
        background: Some(iced::Background::Color(Color { a: 0.05, ..look.text })),
        border: iced::Border {
            radius: 8.0.into(),
            color: look.line,
            width: 1.0,
        },
        ..container::Style::default()
    })
    .into()
}

/// Words cut to `most` letters with "…" (instead of being cut off mid-
/// letter at the edge).
fn shorten(words: &str, most: usize) -> String {
    if words.chars().count() <= most {
        return words.to_string();
    }
    let short: String = words.chars().take(most - 1).collect();
    format!("{}…", short.trim_end())
}

/// Three little bars before "PLAYING" (still while paused).
fn small_bars<'a>(ink: Color, playing: bool) -> Element<'a, Message> {
    let bar = move |h: f32| -> Element<'a, Message> {
        container(Space::new().width(2.5).height(h))
            .style(move |_: &Theme| container::Style {
                background: Some(iced::Background::Color(Color {
                    a: if playing { 1.0 } else { 0.5 },
                    ..ink
                })),
                border: iced::Border {
                    radius: 1.0.into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            })
            .into()
    };
    row![bar(6.0), bar(10.0), bar(8.0), bar(4.0)]
        .spacing(1.5)
        .align_y(Alignment::End)
        .height(10)
        .into()
}

/// A rounded chip with a symbol and a word (like "Equalizer").
fn chip<'a>(look: Look, symbol: Symbol, word: &str, press: Message) -> Element<'a, Message> {
    button(
        row![
            image(symbols::handle(symbol, 14, crate::style::rgb(look.text_2)))
                .width(14)
                .height(14),
            text(word.to_string()).size(11.5).color(look.text_2),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([4, 10])
    .style(move |_, status| button::Style {
        background: Some(iced::Background::Color(Color {
            a: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                0.12
            } else {
                0.05
            },
            ..look.text
        })),
        border: iced::Border {
            radius: 14.0.into(),
            color: look.line,
            width: 1.0,
        },
        ..button::Style::default()
    })
    .on_press(press)
    .into()
}

/// The heart: "Saved" (filled) or "Save".
fn heart<'a>(look: Look, saved: bool) -> Element<'a, Message> {
    let ink = if saved { look.accent } else { look.text_2 };
    button(
        row![
            image(symbols::handle(
                if saved {
                    Symbol::HeartFilled
                } else {
                    Symbol::Heart
                },
                14,
                crate::style::rgb(ink),
            ))
            .width(14)
            .height(14),
            text(if saved { t("Saved") } else { t("Save") })
                .size(11.5)
                .color(if saved { look.text } else { look.text_2 }),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([4, 10])
    .style(move |_, status| button::Style {
        background: Some(iced::Background::Color(Color {
            a: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                0.12
            } else {
                0.05
            },
            ..look.text
        })),
        border: iced::Border {
            radius: 14.0.into(),
            color: look.line,
            width: 1.0,
        },
        ..button::Style::default()
    })
    .on_press(Message::ToggleSaved)
    .into()
}

/// The songs coming up.
fn up_next(f: &Full) -> Element<'_, Message> {
    let look = f.look;
    let count = f.songs.len();
    let how_many = if count == 1 {
        t("1 track").to_string()
    } else {
        tf("{count} tracks", &[("count", &count)])
    };
    let heading = row![
        text(t("Up Next").to_uppercase())
            .size(11)
            .font(bold())
            .color(look.text_2),
        Space::new().width(Length::Fill),
        text(how_many).size(11).color(look.text_2),
    ]
    .align_y(Alignment::Center);
    let items: Vec<Element<'_, Message>> = f
        .songs
        .iter()
        .enumerate()
        .map(|(i, song)| {
            let current = f.current == Some(i);
            let pic: Element<'_, Message> = match f.small.get(&song.path) {
                Some(h) => image(h.clone()).width(SMALL).height(SMALL).into(),
                None => container(
                    image(symbols::handle(
                        Symbol::Music,
                        16,
                        crate::style::rgb(look.text_2),
                    ))
                    .width(16)
                    .height(16),
                )
                .center(SMALL)
                .style(move |_: &Theme| container::Style {
                    background: Some(iced::Background::Color(Color {
                        a: 0.10,
                        ..look.text
                    })),
                    border: iced::Border {
                        radius: 8.0.into(),
                        ..iced::Border::default()
                    },
                    ..container::Style::default()
                })
                .into(),
            };
            let words = column![
                text(shorten(&song.title, 13))
                    .size(12.5)
                    .font(semibold())
                    .color(if current { look.accent } else { look.text })
                    .wrapping(iced::widget::text::Wrapping::None),
                text(shorten(&song.artist, 15))
                    .size(11)
                    .color(look.text_2)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(1)
            .width(Length::Fill)
            .clip(true);
            let length = text(if song.length > 0 {
                mpris::time_text(song.length)
            } else {
                String::new()
            })
            .size(10.5)
            .font(iced::Font::MONOSPACE)
            .color(look.text_2);
            button(
                row![pic, words, length]
                    .spacing(10)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(6)
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: (current || hover).then_some(iced::Background::Color(Color {
                        a: if current { 0.14 } else { 0.08 },
                        ..look.text
                    })),
                    border: iced::Border {
                        radius: 10.0.into(),
                        ..iced::Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .on_press(Message::PlaySong(i))
            .into()
        })
        .collect();
    container(
        column![
            heading,
            meridian_shell::style::scroll(look, iced::widget::Column::with_children(items).spacing(2)).height(Length::Fill)
        ]
        .spacing(8),
    )
    .padding([14, 10])
    .width(210)
    .height(Length::Fill)
    .into()
}

/// The controls along the bottom.
fn deck<'a>(f: &'a Full, track: &'a Track) -> Element<'a, Message> {
    let look = f.look;
    let playing = track.status == Status::Playing;
    let main = button(
        container(
            image(symbols::handle(
                if playing { Symbol::Pause } else { Symbol::Play },
                18,
                crate::style::rgb(look.on_accent),
            ))
            .width(18)
            .height(18),
        )
        .center(Length::Fill),
    )
    .width(40)
    .height(40)
    .padding(0)
    .style(move |_, status| button::Style {
        background: Some(iced::Background::Color(Color {
            a: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                0.85
            } else {
                1.0
            },
            ..look.accent
        })),
        border: iced::Border {
            radius: 20.0.into(),
            ..iced::Border::default()
        },
        ..button::Style::default()
    })
    .on_press(Message::PlayPause);
    let middle = row![
        icon_button(
            look,
            Symbol::Shuffle,
            30.0,
            16,
            if player::is_ours(&track.player) {
                f.shuffled
            } else {
                track.shuffle
            },
            Message::Shuffle
        ),
        icon_button(look, Symbol::Previous, 30.0, 16, false, Message::Previous),
        main,
        icon_button(look, Symbol::Next, 30.0, 16, false, Message::Next),
        icon_button(
            look,
            if track.repeat == Repeat::One {
                Symbol::RepeatOne
            } else {
                Symbol::Repeat
            },
            30.0,
            16,
            track.repeat != Repeat::Off,
            Message::Repeat,
        ),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let level = (track.volume * 3.0).ceil().clamp(0.0, 3.0) as u8;
    let speaker = image(symbols::handle(
        if track.volume <= 0.0 {
            Symbol::SpeakerMuted
        } else {
            Symbol::Speaker(level)
        },
        16,
        crate::style::rgb(look.text_2),
    ))
    .width(16)
    .height(16);
    let percent = (track.volume * 100.0).round() as u32;
    let volume = row![
        speaker,
        slider(0.0_f32..=1.0, track.volume as f32, Message::Volume)
            .step(0.01_f32)
            .width(90)
            .style(crate::sound_panel::slider_style(look)),
        text(format!("{percent}%"))
            .size(11)
            .font(iced::Font::MONOSPACE)
            .color(look.text_2)
            .width(34),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    container(
        row![
            container(output_button(f)).width(Length::FillPortion(1)),
            middle,
            container(volume)
                .width(Length::FillPortion(1))
                .align_x(iced::alignment::Horizontal::Right),
        ]
        .align_y(Alignment::Center),
    )
    .height(DECK_H)
    .padding([0, 18])
    .align_y(Alignment::Center)
    .into()
}

pub(crate) fn view(f: &Full) -> Element<'_, Message> {
    let look = f.look;
    let film = showing_film(f);
    // Full screen (step 7): only the film and its controls, over the whole
    // screen; the controls rest after 3 s without the mouse moving (not
    // while paused).
    if let (true, true, Some(track)) = (film, f.full_screen, &f.track) {
        let resting = track.status == Status::Playing
            && f.now.saturating_duration_since(f.last_move) > Duration::from_secs(3);
        return container(crate::media_watch::view(
            look,
            track,
            &f.film,
            track.position_now(f.now),
            f.scrub,
            true,
            !resting,
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    }
    let (full_w, full_h) = if film {
        (crate::media_watch::W, crate::media_watch::H)
    } else {
        (W, H)
    };
    let width = full_w.min(f.screen_w);
    let kind = f
        .current
        .and_then(|i| f.songs.get(i))
        .map(|s| s.kind.clone())
        .unwrap_or_default();
    let note = |words: &str| -> Element<'_, Message> {
        container(text(words.to_string()).size(13).color(look.text_2))
            .center(Length::Fill)
            .into()
    };
    let body: Element<'_, Message> = match (f.tab, &f.track) {
        (Tab::Library, _) if videos_shown(f) => {
            crate::media_videolib::view(&f.vlib, look, f.kept.video_grid)
        }
        (Tab::Library, _) => media_library::view(&f.lib, &f.kept, look),
        (Tab::Equalizer, _) => crate::media_eq::view(&f.kept.eq, look),
        (Tab::NowPlaying, Some(track)) if film => crate::media_watch::view(
            look,
            track,
            &f.film,
            track.position_now(f.now),
            f.scrub,
            false,
            true,
        ),
        (Tab::NowPlaying, Some(track)) => {
            row![now_playing(f, track), rule(look, false), up_next(f)].into()
        }
        (Tab::NowPlaying, None) if f.starting => note(t("Starting the player…")),
        (Tab::NowPlaying, None) => note(t("Nothing is playing. Choose an album in the Library.")),
    };
    let badge = film.then(|| crate::media_watch::badge(&f.film));
    // The Music | Videos switch on the Library (while a film plays the
    // Library shows films only).
    let switch = (f.tab == Tab::Library && !film).then(|| videos_shown(f));
    let strip = nav(look, &kind, f.tab, badge, switch);
    // See-through only on Watching (the Library has its usual colour).
    let see_through = film && f.tab == Tab::NowPlaying;
    let mut content = if see_through {
        // The strip has the panel's colour; below it the panel is see-
        // through, over the film the compositor draws there.
        column![
            container(strip).style(move |t: &Theme| container::Style {
                border: iced::Border::default(),
                ..look.panel()(t)
            }),
            container(body).height(Length::Fill),
        ]
    } else {
        column![strip, rule(look, true), container(body).height(Length::Fill)]
    };
    // The music controls, while music plays (a film has its own).
    if let (Some(track), false) = (&f.track, film) {
        content = content.push(rule(look, true)).push(deck(f, track));
    }
    let panel = container(content)
        .width(width)
        .height(full_h)
        .style(move |t: &Theme| {
            if see_through {
                return container::Style::default();
            }
            let base = look.panel()(t);
            container::Style {
                border: iced::Border {
                    // Flush under the bar: only the bottom corners round.
                    radius: iced::border::Radius {
                        top_left: 0.0,
                        top_right: 0.0,
                        bottom_right: 18.0,
                        bottom_left: 18.0,
                    },
                    width: 0.0,
                    ..base.border
                },
                ..base
            }
        });
    let background =
        mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::Close);
    let x = ((f.screen_w - width) / 2.0).max(0.0);
    stack![
        background,
        pin(mouse_area(panel).on_press(Message::Nothing)).position(Point::new(x, 0.0))
    ]
    .into()
}

pub(crate) fn subscription(f: &Full) -> Subscription<Message> {
    let keys = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(Message::Escape),
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { .. }) => Some(Message::MouseMoved),
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(Message::Resized(size)),
        _ => None,
    });
    let playing = f
        .track
        .as_ref()
        .is_some_and(|t| t.status == Status::Playing);
    let mut subs = vec![keys, Subscription::run(mpris::feed).map(Message::Track)];
    if playing {
        subs.push(iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick));
    }
    Subscription::batch(subs)
}
