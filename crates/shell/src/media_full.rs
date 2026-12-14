//! The big media panel (D105, step 2): opened with the shelf's [ ] button
//! (Amana's own player only) or by opening a music file in Nexus. Flush
//! under the top bar like the shelf, 640 × 344.
//!
//! **Now Playing:** the cover, the song, the bars showing how far along
//! it is, the songs coming up (click one to play it), and at the bottom
//! shuffle, previous / play-pause / next, repeat and the volume. Library
//! and Equalizer come in the next steps. The [-] button goes back to the
//! small shelf; Escape or a click elsewhere closes it, and the music keeps
//! playing.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::widget::{
    button, column, container, image, mouse_area, pin, row, scrollable, slider, stack, text, Space,
};
use iced::{Alignment, Color, Element, Length, Point, Subscription, Task, Theme};
use meridian_config::words::{t, tf};
use meridian_shell::mpris::{self, Repeat, Status, Track};
use meridian_shell::player::{self, Song};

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
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Close,
    Nothing,
    Resized(iced::Size),
    Track(Option<Track>),
    Cover(String, Option<image::Handle>),
    List(Vec<Song>, Option<usize>),
    Small(PathBuf, Option<image::Handle>),
    Tick,
    PlayPause,
    Previous,
    Next,
    Seek(f32),
    Shuffle,
    Repeat,
    Volume(f32),
    PlaySong(usize),
    /// The [-] button: back to the small shelf (the panels helper does it).
    Collapse,
    Done,
}

pub(crate) fn open() -> (Full, Task<Message>) {
    crate::media_shelf::set_open(true);
    (
        Full {
            look: Look::load(),
            screen_w: 1280.0,
            track: None,
            now: Instant::now(),
            cover: None,
            songs: Vec::new(),
            current: None,
            list_for: String::new(),
            small: HashMap::new(),
        },
        Task::none(),
    )
}

async fn read_list() -> (Vec<Song>, Option<usize>) {
    tokio::task::spawn_blocking(|| {
        let (paths, current) = player::queue();
        (paths.iter().map(|p| player::song(p)).collect(), current)
    })
    .await
    .unwrap_or_default()
}

pub(crate) fn update(f: &mut Full, message: Message) -> Task<Message> {
    f.now = Instant::now();
    let player = f.track.as_ref().map(|t| t.player.clone());
    let done = |_| Message::Done;
    match message {
        Message::Resized(size) => f.screen_w = size.width,
        Message::Track(track) => {
            let Some(track) = track else {
                // Nothing plays any more (a player starting up hasn't
                // said anything yet).
                return if f.track.is_some() {
                    Task::done(Message::Close)
                } else {
                    Task::none()
                };
            };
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
                tasks.push(Task::perform(read_list(), |(s, c)| Message::List(s, c)));
            }
            f.track = Some(track);
            return Task::batch(tasks);
        }
        Message::Cover(art, handle) => f.cover = handle.map(|h| (art, h)),
        Message::List(songs, current) => {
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
                t.shuffle = !t.shuffle;
                let task = Task::perform(mpris::set_shuffle(t.player.clone(), t.shuffle), done);
                // The order changed: read the list again.
                return task.chain(Task::perform(read_list(), |(s, c)| Message::List(s, c)));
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
        Message::Close | Message::Nothing | Message::Tick | Message::Collapse | Message::Done => {}
    }
    Task::none()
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
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(iced::Background::Color(Color { a: 0.12, ..look.text })),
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
fn nav<'a>(look: Look, kind: &str) -> Element<'a, Message> {
    let tab = container(text(t("Now Playing")).size(12).font(semibold()).color(look.text))
        .padding([5, 12])
        .style(move |_: &Theme| container::Style {
            background: Some(iced::Background::Color(Color { a: 0.12, ..look.text })),
            border: iced::Border {
                radius: 8.0.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        });
    let tabs = container(tab)
        .padding(3)
        .style(move |_: &Theme| container::Style {
            border: iced::Border {
                radius: 10.0.into(),
                color: look.line,
                width: 1.0,
            },
            ..container::Style::default()
        });
    let dot = container(Space::new().width(6).height(6)).style(move |_: &Theme| {
        container::Style {
            background: Some(iced::Background::Color(look.accent)),
            border: iced::Border {
                radius: 3.0.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        }
    });
    let mut source = row![dot, text(t("Local Library")).size(11).color(look.text_2)]
        .spacing(7)
        .align_y(Alignment::Center);
    if !kind.is_empty() {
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
    container(
        row![
            tabs,
            Space::new().width(Length::Fill),
            badge,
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
        Some((_, h)) => image(h.clone()).width(COVER).height(COVER).into(),
        None => container(
            image(symbols::handle(Symbol::Music, 40, crate::style::rgb(look.text_2)))
                .width(40)
                .height(40),
        )
        .center(COVER)
        .style(move |_: &Theme| container::Style {
            background: Some(iced::Background::Color(Color { a: 0.10, ..look.text })),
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
    let words = column![
        text(state.to_uppercase())
            .size(11)
            .font(bold())
            .color(look.accent),
        text(track.title.clone())
            .size(22)
            .font(bold())
            .color(look.text)
            .wrapping(iced::widget::text::Wrapping::None),
        text(track.artist.clone())
            .size(14)
            .color(look.accent_2)
            .wrapping(iced::widget::text::Wrapping::None),
        text(album_line)
            .size(12)
            .color(look.text_2)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(4)
    .width(Length::Fill)
    .clip(true);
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
                    image(symbols::handle(Symbol::Music, 16, crate::style::rgb(look.text_2)))
                        .width(16)
                        .height(16),
                )
                .center(SMALL)
                .style(move |_: &Theme| container::Style {
                    background: Some(iced::Background::Color(Color { a: 0.10, ..look.text })),
                    border: iced::Border {
                        radius: 8.0.into(),
                        ..iced::Border::default()
                    },
                    ..container::Style::default()
                })
                .into(),
            };
            let words = column![
                text(song.title.clone())
                    .size(12.5)
                    .font(semibold())
                    .color(if current { look.accent } else { look.text })
                    .wrapping(iced::widget::text::Wrapping::None),
                text(song.artist.clone())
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
            scrollable(iced::widget::Column::with_children(items).spacing(2))
                .height(Length::Fill)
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
        icon_button(look, Symbol::Shuffle, 30.0, 16, track.shuffle, Message::Shuffle),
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
            Space::new().width(Length::FillPortion(1)),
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
    let width = W.min(f.screen_w);
    let content: Element<'_, Message> = match &f.track {
        Some(track) => {
            let kind = f
                .current
                .and_then(|i| f.songs.get(i))
                .map(|s| s.kind.clone())
                .unwrap_or_default();
            column![
                nav(look, &kind),
                rule(look, true),
                row![now_playing(f, track), rule(look, false), up_next(f)]
                    .height(Length::Fill),
                rule(look, true),
                deck(f, track),
            ]
            .into()
        }
        // The player is starting.
        None => column![
            nav(look, ""),
            rule(look, true),
            container(text(t("Starting the player…")).size(13).color(look.text_2))
                .center(Length::Fill),
        ]
        .into(),
    };
    let panel = container(content)
        .width(width)
        .height(H)
        .style(move |t: &Theme| {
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
    let background = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
        .on_press(Message::Close);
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
        }) => Some(Message::Close),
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
