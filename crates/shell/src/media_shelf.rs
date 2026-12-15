//! The media shelf (D104): pulled down from the media pill in the middle
//! of the top bar. The cover, the song and its artist, previous / play or
//! pause / next, and a row of bars showing how far along it is (click a
//! bar to jump there). Escape or a click elsewhere closes it; the music
//! keeps playing.
//!
//! Also here: what the bar and the shelf share (the cover pictures, the
//! bars' heights, the little notes left in a runtime folder), and the
//! small Stop & Close menu the pill's right click opens.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::widget::{button, column, container, image, mouse_area, pin, row, stack, text, Space};
use iced::{Alignment, Color, Element, Length, Point, Subscription, Task, Theme};
use meridian_config::words::t;
use meridian_shell::mpris::{self, Status, Track};

use crate::style::Look;
use crate::symbols::{self, Symbol};

/// The shelf's layer name (the compositor animates it by this name).
pub(crate) const NAMESPACE: &str = "meridian-media-panel";
/// The Stop & Close menu's layer name.
pub(crate) const MENU_NAMESPACE: &str = "meridian-media-menu-panel";

/// The shelf's widest; narrower on small screens (90% of the screen).
const MAX_W: f32 = 408.0;
const COVER: u32 = 48;
/// The bars that show how far along the song is.
pub(crate) const BARS: usize = 28;
const BARS_H: f32 = 20.0;

// ----------------------------------------------------------- shared notes

/// A small folder of notes between the bar and the panels helper (two
/// programs): `open` is there while the shelf is open (the pill then says
/// "Now Playing"), `hidden` holds the player that Stop & Close put away,
/// `ready` is there after the Media Player was opened from the drawer.
pub(crate) fn notes_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("meridian-media"))
}

fn note(name: &str) -> Option<PathBuf> {
    notes_dir().map(|d| d.join(name))
}

pub(crate) fn set_open(open: bool) {
    let Some(path) = note("open") else { return };
    if open {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(path, "");
    } else {
        let _ = std::fs::remove_file(path);
    }
}

pub(crate) fn is_open() -> bool {
    note("open").is_some_and(|p| p.exists())
}

/// The Media Player was opened from the drawer: the pill shows even with
/// nothing playing yet ("Media Player"), until Stop & Close.
pub(crate) fn set_ready(ready: bool) {
    let Some(path) = note("ready") else { return };
    if ready {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(path, "");
    } else {
        let _ = std::fs::remove_file(path);
    }
}

pub(crate) fn is_ready() -> bool {
    note("ready").is_some_and(|p| p.exists())
}

/// The player put away by Stop & Close (None: none).
pub(crate) fn hidden() -> Option<String> {
    let text = std::fs::read_to_string(note("hidden")?).ok()?;
    let name = text.trim();
    (!name.is_empty()).then(|| name.to_string())
}

pub(crate) fn set_hidden(player: Option<&str>) {
    let Some(path) = note("hidden") else { return };
    match player {
        Some(p) => {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::write(path, p);
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Settings → Display → Reduce motion: the pill's bars stand still.
pub(crate) fn reduce_motion() -> bool {
    use meridian_config::settings::{Layers, SettingsDirs};
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    Layers::load(&SettingsDirs::installed(true), purpose)
        .get("display", "reduce_motion")
        .and_then(|e| e.value.as_bool())
        .unwrap_or(false)
}

// ----------------------------------------------------------- pictures

/// The cover, `px` square with rounded corners (`radius`; half of `px`
/// makes a circle). From a file on this computer, or downloaded (players
/// such as Brave give a web address). None if there is no picture.
pub(crate) async fn cover(art: String, px: u32, radius: f32) -> Option<image::Handle> {
    tokio::task::spawn_blocking(move || {
        let local = art
            .strip_prefix("file://")
            .map(percent_decode)
            .or_else(|| art.starts_with('/').then(|| art.clone()));
        let bytes = if let Some(path) = local {
            let path = std::path::PathBuf::from(path);
            // A music file: the cover inside it.
            if meridian_shell::player::is_audio(&path) {
                meridian_shell::player::embedded_cover(&path)?
            } else {
                std::fs::read(path).ok()?
            }
        } else if art.starts_with("https://") || art.starts_with("http://") {
            let reply = ureq::get(&art)
                .timeout(Duration::from_secs(8))
                .call()
                .ok()?;
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(
                &mut std::io::Read::take(reply.into_reader(), 8 * 1024 * 1024),
                &mut bytes,
            )
            .ok()?;
            bytes
        } else {
            return None;
        };
        let picture = ::image::load_from_memory(&bytes).ok()?;
        Some(rounded_square(&picture, px, radius))
    })
    .await
    .ok()
    .flatten()
}

/// Where a song's cover comes from: the player's picture, or else the
/// picture inside the music file being played.
pub(crate) fn art_source(track: &Track) -> Option<String> {
    track.art.clone().or_else(|| {
        let url = track.url.as_ref()?;
        let path = url.strip_prefix("file://").map(percent_decode)?;
        meridian_shell::player::is_audio(std::path::Path::new(&path)).then(|| url.clone())
    })
}

/// "%20" back to a space (file addresses spell some letters that way).
pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(Ok(n)) = s.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16)) {
                out.push(n);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The middle square of `picture`, `px` wide, with soft rounded corners.
fn rounded_square(picture: &::image::DynamicImage, px: u32, radius: f32) -> image::Handle {
    let (w, h) = (picture.width(), picture.height());
    let side = w.min(h).max(1);
    let square = picture
        .crop_imm((w - side) / 2, (h - side) / 2, side, side)
        .resize_exact(px, px, ::image::imageops::FilterType::Triangle)
        .to_rgba8();
    let mut pixels = square.into_raw();
    let size = px as f32;
    for y in 0..px {
        for x in 0..px {
            let cover = corner_cover(x as f32 + 0.5, y as f32 + 0.5, size, radius);
            let i = ((y * px + x) * 4 + 3) as usize;
            pixels[i] = (f32::from(pixels[i]) * cover).round() as u8;
        }
    }
    image::Handle::from_rgba(px, px, pixels)
}

/// A wide picture (a film's preview, step 6): the middle of `path`,
/// `w` × `h` with rounded corners. None if it can't be read.
pub(crate) async fn wide_picture(path: std::path::PathBuf, w: u32, h: u32, radius: f32) -> Option<image::Handle> {
    tokio::task::spawn_blocking(move || {
        let picture = ::image::open(&path).ok()?;
        let (pw, ph) = (picture.width().max(1), picture.height().max(1));
        // The largest middle part with the wanted shape.
        let (cw, ch) = if pw * h > ph * w {
            (ph * w / h, ph)
        } else {
            (pw, pw * h / w)
        };
        let part = picture
            .crop_imm((pw - cw) / 2, (ph - ch) / 2, cw.max(1), ch.max(1))
            .resize_exact(w, h, ::image::imageops::FilterType::Triangle)
            .to_rgba8();
        let mut pixels = part.into_raw();
        for y in 0..h {
            for x in 0..w {
                let inside = rect_cover(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32, radius);
                let i = ((y * w + x) * 4 + 3) as usize;
                pixels[i] = (f32::from(pixels[i]) * inside).round() as u8;
            }
        }
        Some(image::Handle::from_rgba(w, h, pixels))
    })
    .await
    .ok()
    .flatten()
}

/// How much of the pixel at (x, y) is inside a rounded `w` × `h` box.
fn rect_cover(x: f32, y: f32, w: f32, h: f32, radius: f32) -> f32 {
    let r = radius.min(w / 2.0).min(h / 2.0);
    let cx = x.clamp(r, w - r);
    let cy = y.clamp(r, h - r);
    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
    (r - d + 0.5).clamp(0.0, 1.0)
}

/// How much of the pixel at (x, y) is inside the rounded square (0 to 1;
/// in between along the edge, so the curve is smooth).
fn corner_cover(x: f32, y: f32, size: f32, radius: f32) -> f32 {
    let r = radius.min(size / 2.0);
    let cx = x.clamp(r, size - r);
    let cy = y.clamp(r, size - r);
    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
    (r - d + 0.5).clamp(0.0, 1.0)
}

/// The bars' heights (0.15 to 1), the same every time for the same song
/// (they only look like sound; nothing is measured).
pub(crate) fn bar_heights(track: &Track, count: usize) -> Vec<f32> {
    // FNV-1a over the song's name and artist, then a simple shuffle.
    let mut seed: u64 = 0xcbf2_9ce4_8422_2325;
    for b in track.title.bytes().chain(track.artist.bytes()) {
        seed ^= u64::from(b);
        seed = seed.wrapping_mul(0x0100_0000_01b3);
    }
    (0..count)
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let random = (seed % 1000) as f32 / 1000.0;
            // A little louder in the middle, like most songs.
            let middle = 1.0 - 2.0 * ((i as f32 / (count.max(2) - 1) as f32) - 0.5).abs();
            ((0.4 + 0.6 * random) * (0.8 + 0.2 * middle)).clamp(0.3, 1.0)
        })
        .collect()
}

/// The row of bars: how far along a song is (`played`, 0 to 1). Rounded
/// like little capsules; `seek` (if given) makes each bar a place to jump
/// to.
pub(crate) fn wave<'a, M: Clone + 'a>(
    look: Look,
    heights: &[f32],
    played: f32,
    height: f32,
    gap: f32,
    seek: Option<fn(f32) -> M>,
) -> Element<'a, M> {
    let count = heights.len().max(1);
    let bars: Vec<Element<'a, M>> = heights
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let lit = (i as f32 + 0.5) / count as f32 <= played;
            let colour = if lit {
                look.accent
            } else {
                Color {
                    a: 0.18,
                    ..look.ink
                }
            };
            let bar = container(
                container(Space::new())
                    .width(Length::Fill)
                    .height((height * h).max(3.0))
                    .style(move |_: &Theme| container::Style {
                        background: Some(iced::Background::Color(colour)),
                        border: iced::Border {
                            // Fully round ends.
                            radius: 99.0.into(),
                            ..iced::Border::default()
                        },
                        ..container::Style::default()
                    }),
            )
            // Half the gap on each side, so the whole row is clickable.
            .padding([0.0, gap / 2.0])
            .width(Length::FillPortion(1))
            .height(height)
            .align_y(Alignment::Center);
            let fraction = i as f32 / (count - 1).max(1) as f32;
            match seek {
                Some(seek) => mouse_area(bar)
                    .on_press(seek(fraction))
                    .interaction(iced::mouse::Interaction::Pointer)
                    .into(),
                None => bar.into(),
            }
        })
        .collect();
    iced::widget::Row::with_children(bars)
        .width(Length::Fill)
        .into()
}

/// "Artist · Album", or whichever of them there is.
pub(crate) fn byline(track: &Track) -> String {
    // A film of our own player: its folder ("Movies").
    if let Some(folder) = track
        .url
        .as_deref()
        .filter(|u| meridian_shell::player::is_video_url(u))
        .and_then(|u| u.strip_prefix("file://"))
        .map(percent_decode)
        .and_then(|p| {
            std::path::Path::new(&p)
                .parent()
                .and_then(|d| d.file_name())
                .map(|n| n.to_string_lossy().into_owned())
        })
    {
        return folder;
    }
    match (track.artist.is_empty(), track.album.is_empty()) {
        (false, false) => format!("{} · {}", track.artist, track.album),
        (false, true) => track.artist.clone(),
        (true, false) => track.album.clone(),
        (true, true) => String::new(),
    }
}

// ----------------------------------------------------------- the shelf

pub(crate) struct Shelf {
    look: Look,
    screen_w: f32,
    track: Option<Track>,
    now: Instant,
    /// The cover, and which address it came from.
    cover: Option<(String, image::Handle)>,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Close,
    Nothing,
    Resized(iced::Size),
    Track(Option<Track>),
    Cover(String, Option<image::Handle>),
    /// The elapsed time moves on (once a second, only while open).
    Tick,
    PlayPause,
    Previous,
    Next,
    /// Jump to this far along the song (0 to 1).
    Seek(f32),
    /// The [ ] button: the big panel (Amana's own player only, D105).
    Expand,
    Done,
}

pub(crate) fn open() -> (Shelf, Task<Message>) {
    set_open(true);
    (
        Shelf {
            look: Look::load().solid(),
            screen_w: 1280.0,
            track: None,
            now: Instant::now(),
            cover: None,
        },
        Task::none(),
    )
}

/// The shelf has gone (the pill goes back to showing the song).
pub(crate) fn closed() {
    set_open(false);
}

pub(crate) fn update(s: &mut Shelf, message: Message) -> Task<Message> {
    s.now = Instant::now();
    let player = s.track.as_ref().map(|t| t.player.clone());
    match message {
        Message::Resized(size) => s.screen_w = size.width,
        Message::Track(track) => {
            // Nothing playing any more: nothing to show (but a player just
            // starting may not have said anything yet).
            let Some(track) = track else {
                return if s.track.is_some() {
                    Task::done(Message::Close)
                } else {
                    Task::none()
                };
            };
            let art = art_source(&track);
            s.track = Some(track);
            if let Some(art) = art {
                if s.cover.as_ref().map(|(a, _)| a) != Some(&art) {
                    return Task::perform(cover(art.clone(), COVER * 2, 24.0), move |h| {
                        Message::Cover(art.clone(), h)
                    });
                }
            } else {
                s.cover = None;
            }
        }
        Message::Cover(art, handle) => {
            s.cover = handle.map(|h| (art, h));
        }
        Message::PlayPause => {
            if let Some(p) = player {
                if meridian_shell::player::is_ours(&p) {
                    return Task::perform(
                        async {
                            let _ = tokio::task::spawn_blocking(meridian_shell::player::play_pause).await;
                        },
                        |()| Message::Done,
                    );
                }
                return Task::perform(mpris::play_pause(p), |()| Message::Done);
            }
        }
        Message::Previous => {
            if let Some(p) = player {
                return Task::perform(mpris::previous(p), |()| Message::Done);
            }
        }
        Message::Next => {
            if let Some(p) = player {
                return Task::perform(mpris::next(p), |()| Message::Done);
            }
        }
        Message::Seek(fraction) => {
            if let Some(t) = &s.track {
                if t.can_seek && t.length > 0 {
                    let to = (t.length as f64 * f64::from(fraction)) as i64;
                    return Task::perform(
                        mpris::set_position(t.player.clone(), t.track_id.clone(), to),
                        |()| Message::Done,
                    );
                }
            }
        }
        // The panels helper swaps the shelf for the big panel.
        Message::Close | Message::Nothing | Message::Tick | Message::Done | Message::Expand => {}
    }
    Task::none()
}

fn round_button<'a>(
    look: Look,
    symbol: Symbol,
    size: f32,
    main: bool,
    press: Message,
) -> Element<'a, Message> {
    let ink = if main { look.on_accent } else { look.text };
    let icon_px = if main { 18 } else { 16 };
    let icon = image(symbols::handle(symbol, icon_px, crate::style::rgb(ink)))
        .width(icon_px as f32)
        .height(icon_px as f32);
    button(
        container(icon)
            .width(Length::Fill)
            .height(Length::Fill)
            .center(Length::Fill),
    )
    .width(size)
    .height(size)
    .padding(0)
    .style(move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if main {
                Some(iced::Background::Color(Color {
                    a: if hover { 0.85 } else { 1.0 },
                    ..look.accent
                }))
            } else {
                hover.then_some(iced::Background::Color(Color {
                    a: 0.12,
                    ..look.text
                }))
            },
            border: iced::Border {
                radius: (size / 2.0).into(),
                ..iced::Border::default()
            },
            ..button::Style::default()
        }
    })
    .on_press(press)
    .into()
}

pub(crate) fn view(s: &Shelf) -> Element<'_, Message> {
    let look = s.look;
    let width = (s.screen_w * 0.9).min(MAX_W);
    let bold = iced::Font {
        weight: iced::font::Weight::Semibold,
        ..crate::style::font()
    };
    let Some(track) = &s.track else {
        return mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(Message::Close)
            .into();
    };

    let cover: Element<'_, Message> = match &s.cover {
        Some((_, h)) => image(h.clone())
            .width(COVER as f32)
            .height(COVER as f32)
            .into(),
        None => container(
            image(symbols::handle(
                Symbol::Music,
                22,
                crate::style::rgb(look.text_2),
            ))
            .width(22)
            .height(22),
        )
        .center(COVER as f32)
        .style(move |_: &Theme| container::Style {
            background: Some(iced::Background::Color(Color {
                a: 0.10,
                ..look.text
            })),
            border: iced::Border {
                radius: 12.0.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
        .into(),
    };
    let words = column![
        text(track.title.clone())
            .size(13)
            .font(bold)
            .color(look.text)
            .wrapping(iced::widget::text::Wrapping::None),
        text(byline(track))
            .size(11)
            .color(look.text_2)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(2)
    .width(Length::Fill)
    .clip(true);
    let playing = track.status == Status::Playing;
    let controls = row![
        round_button(look, Symbol::Previous, 28.0, false, Message::Previous),
        round_button(
            look,
            if playing { Symbol::Pause } else { Symbol::Play },
            32.0,
            true,
            Message::PlayPause
        ),
        round_button(look, Symbol::Next, 28.0, false, Message::Next),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    // Amana's own player has the big panel: the [ ] button in the corner
    // (the buttons move left to make room).
    let ours = meridian_shell::player::is_ours(&track.player);
    let controls = container(controls).padding(iced::Padding {
        right: if ours { 18.0 } else { 0.0 },
        ..iced::Padding::ZERO
    });
    let upper = row![cover, words, controls]
        .spacing(12)
        .align_y(Alignment::Center);

    // How far along: the elapsed time, the bars, the length.
    let position = track.position_now(s.now);
    let played = if track.length > 0 {
        (position as f64 / track.length as f64) as f32
    } else {
        0.0
    };
    let mono = iced::Font::MONOSPACE;
    let elapsed = text(mpris::time_text(position))
        .size(9.5)
        .font(mono)
        .color(look.accent)
        .width(28);
    let seekable = track.can_seek && track.length > 0;
    let wave = wave(
        look,
        &bar_heights(track, BARS),
        played,
        BARS_H,
        4.0,
        seekable.then_some(Message::Seek),
    );
    let total = text(if track.length > 0 {
        mpris::time_text(track.length)
    } else {
        String::new()
    })
    .size(9.5)
    .font(mono)
    .color(look.text_2)
    .width(28)
    .align_x(iced::alignment::Horizontal::Right);
    let lower = row![elapsed, wave, total]
        .spacing(8)
        .align_y(Alignment::Center);

    let shelf = container(column![upper, lower].spacing(12))
        .padding(iced::Padding {
            top: 12.0,
            right: 14.0,
            bottom: 14.0,
            left: 14.0,
        })
        .width(width)
        .style(move |t: &Theme| {
            let base = look.panel()(t);
            container::Style {
                border: iced::Border {
                    // Flush under the bar: only the bottom corners round.
                    radius: iced::border::Radius {
                        top_left: 0.0,
                        top_right: 0.0,
                        bottom_right: 14.0,
                        bottom_left: 14.0,
                    },
                    width: 0.0,
                    ..base.border
                },
                ..base
            }
        });
    let shelf: Element<'_, Message> = if ours {
        let expand = button(
            image(symbols::handle(
                Symbol::Expand,
                14,
                crate::style::rgb(look.text_2),
            ))
            .width(14)
            .height(14),
        )
        .width(24)
        .height(24)
        .padding(5)
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(iced::Background::Color(Color {
                    a: 0.12,
                    ..look.text
                })),
            border: iced::Border {
                radius: 6.0.into(),
                ..iced::Border::default()
            },
            ..button::Style::default()
        })
        .on_press(Message::Expand);
        stack![
            shelf,
            container(expand)
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .padding(iced::Padding {
                    top: 6.0,
                    right: 4.0,
                    ..iced::Padding::ZERO
                })
        ]
        .into()
    } else {
        shelf.into()
    };
    let background =
        mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::Close);
    let x = ((s.screen_w - width) / 2.0).max(0.0);
    stack![
        background,
        pin(mouse_area(shelf).on_press(Message::Nothing)).position(Point::new(x, 0.0))
    ]
    .into()
}

pub(crate) fn subscription(s: &Shelf) -> Subscription<Message> {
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
    let playing = s
        .track
        .as_ref()
        .is_some_and(|t| t.status == Status::Playing);
    let mut subs = vec![keys, Subscription::run(mpris::feed).map(Message::Track)];
    if playing {
        subs.push(iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick));
    }
    Subscription::batch(subs)
}

// ----------------------------------------------------------- the menu

/// The pill's right-click menu: one choice, Stop & Close.
pub(crate) struct Menu {
    look: Look,
    x: f32,
    screen_w: f32,
    player: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) enum MenuMessage {
    Close,
    Nothing,
    Resized(iced::Size),
    /// The player now playing, if any.
    Player(Option<String>),
    StopAndClose,
}

pub(crate) fn open_menu(x: f32) -> Menu {
    Menu {
        look: Look::load().solid(),
        x,
        screen_w: 1280.0,
        player: None,
    }
}

impl Menu {
    /// Nothing is playing: Stop & Close only takes the pill away.
    pub(crate) fn has_player(&self) -> bool {
        self.player.is_some()
    }
}

pub(crate) fn update_menu(m: &mut Menu, message: MenuMessage) -> Task<MenuMessage> {
    match message {
        MenuMessage::Resized(size) => m.screen_w = size.width,
        MenuMessage::Player(player) => m.player = player,
        MenuMessage::StopAndClose => {
            // The "Media Player" pill from the drawer goes too.
            set_ready(false);
            if let Some(p) = m.player.clone() {
                // The pill goes away until this player plays again.
                set_hidden(Some(&p));
                let ours = meridian_shell::player::is_ours(&p);
                return Task::perform(
                    async move {
                        // A film: where it was left is noted first, and its
                        // corner picture (PiP) goes.
                        if ours {
                            let _ = tokio::task::spawn_blocking(meridian_shell::player::note_where)
                                .await;
                            crate::media_watch::show_at(crate::media_watch::Show::Hidden).await;
                        }
                        mpris::pause(p).await;
                    },
                    |()| MenuMessage::Close,
                );
            }
            return Task::done(MenuMessage::Close);
        }
        MenuMessage::Close | MenuMessage::Nothing => {}
    }
    Task::none()
}

pub(crate) fn view_menu(m: &Menu) -> Element<'_, MenuMessage> {
    let look = m.look;
    let width = 160.0;
    let choice = button(text(t("Stop & Close")).size(13).color(look.text))
        .width(Length::Fill)
        .padding([6, 10])
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(iced::Background::Color(Color {
                    a: 0.12,
                    ..look.text
                })),
            text_color: look.text,
            border: iced::Border {
                radius: 6.0.into(),
                ..iced::Border::default()
            },
            ..button::Style::default()
        })
        .on_press(MenuMessage::StopAndClose);
    let card = container(choice)
        .padding(4)
        .width(width)
        .style(look.panel());
    let x = crate::panel::left(m.x, width, m.screen_w);
    crate::panel::layer(
        look,
        card.into(),
        x,
        MenuMessage::Close,
        MenuMessage::Nothing,
    )
}

pub(crate) fn subscription_menu() -> Subscription<MenuMessage> {
    let keys = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(MenuMessage::Close),
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(MenuMessage::Resized(size)),
        _ => None,
    });
    Subscription::batch([
        keys,
        Subscription::run(mpris::feed).map(|t| MenuMessage::Player(t.map(|t| t.player))),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str) -> Track {
        Track {
            player: "p".into(),
            title: title.into(),
            artist: "Someone".into(),
            album: String::new(),
            art: None,
            status: Status::Playing,
            length: 1,
            position: 0,
            at: Instant::now(),
            rate: 1.0,
            track_id: String::new(),
            can_seek: false,
            url: None,
            volume: 1.0,
            shuffle: false,
            repeat: mpris::Repeat::Off,
        }
    }

    #[test]
    fn bars_are_the_same_for_a_song_and_differ_between_songs() {
        let a = bar_heights(&song("One"), BARS);
        assert_eq!(a, bar_heights(&song("One"), BARS));
        assert_ne!(a, bar_heights(&song("Two"), BARS));
        assert_eq!(a.len(), BARS);
        assert!(a.iter().all(|h| (0.3..=1.0).contains(h)));
    }

    #[test]
    fn the_byline_leaves_out_what_is_missing() {
        let mut t = song("x");
        assert_eq!(byline(&t), "Someone");
        t.album = "Blue".into();
        assert_eq!(byline(&t), "Someone · Blue");
        t.artist.clear();
        assert_eq!(byline(&t), "Blue");
    }

    #[test]
    fn file_addresses_are_read_back() {
        assert_eq!(
            percent_decode("/home/a/My%20Song.jpg"),
            "/home/a/My Song.jpg"
        );
        assert_eq!(percent_decode("/x%2"), "/x%2");
    }

    #[test]
    fn corners_are_cut_round() {
        // The very corner is outside, the middle inside.
        assert_eq!(corner_cover(0.5, 0.5, 48.0, 12.0), 0.0);
        assert_eq!(corner_cover(24.0, 24.0, 48.0, 12.0), 1.0);
    }
}
