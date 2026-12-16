//! The big media panel's Library tab (D105, step 3), like your pictures:
//! a search box, All / Saved / Recent, how many albums, the order, and
//! List / Grid. Click an album to play it from its first song.
//!
//! The albums are read from the Music folder in the background each time
//! the panel opens (only new or changed songs are read again, see
//! `music.rs`); the last reading is kept while the panels helper runs, so
//! the Library shows at once.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use iced::widget::{
    button, column, container, image, pick_list, row, text, text_input, Space,
};
use iced::{Alignment, Color, Element, Length, Task, Theme};
use meridian_config::words::{t, tf};
use meridian_shell::music::{self, Album, Filter, Kept, Order};

use crate::media_full::Message;
use crate::media_shelf::cover;
use crate::style::Look;
use crate::symbols::{self, Symbol};

/// The last reading of the Music folder, kept between openings.
static ALBUMS: Mutex<Option<Arc<Vec<Album>>>> = Mutex::new(None);

const ROW_H: f32 = 36.0;
const CARD_H: f32 = 158.0;
const COLUMNS: usize = 5;
/// Covers asked for at a time, from the first one in view.
const AHEAD: usize = 30;

pub(crate) struct Lib {
    /// None while the first reading is going on.
    pub(crate) albums: Option<Arc<Vec<Album>>>,
    pub(crate) search: String,
    pub(crate) filter: Filter,
    /// Covers, by album.
    covers: HashMap<String, image::Handle>,
    asked: HashSet<String>,
    /// How far the list is scrolled (pixels), to know which covers show.
    scrolled: f32,
}

impl Lib {
    pub(crate) fn new() -> Lib {
        Lib {
            albums: ALBUMS.lock().ok().and_then(|a| a.clone()),
            search: String::new(),
            filter: Filter::All,
            covers: HashMap::new(),
            asked: HashSet::new(),
            scrolled: 0.0,
        }
    }

    /// The album a song file belongs to.
    pub(crate) fn album_with(&self, path: &std::path::Path) -> Option<&Album> {
        music::album_with(self.albums.as_deref()?, path)
    }

    pub(crate) fn album(&self, key: &str) -> Option<&Album> {
        self.albums.as_deref()?.iter().find(|a| a.key == key)
    }
}

/// Reads the Music folder (in the background).
pub(crate) fn read() -> Task<Message> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(|| {
                meridian_shell::folders::music()
                    .map(|root| music::scan(&root))
                    .unwrap_or_default()
            })
            .await
            .unwrap_or_default()
        },
        |albums| Message::Albums(Arc::new(albums)),
    )
}

/// New albums read: kept, and the covers in view asked for.
pub(crate) fn albums_read(lib: &mut Lib, kept: &Kept, albums: Arc<Vec<Album>>) -> Task<Message> {
    if let Ok(mut a) = ALBUMS.lock() {
        *a = Some(Arc::clone(&albums));
    }
    lib.albums = Some(albums);
    covers_in_view(lib, kept)
}

/// Asks for the covers of the albums in view (and a few after).
pub(crate) fn covers_in_view(lib: &mut Lib, kept: &Kept) -> Task<Message> {
    let Some(albums) = lib.albums.clone() else {
        return Task::none();
    };
    let list = music::shown(&albums, kept, lib.filter, &lib.search);
    let first = if kept.grid {
        (lib.scrolled / CARD_H) as usize * COLUMNS
    } else {
        (lib.scrolled / ROW_H) as usize
    };
    let wanted: Vec<(String, std::path::PathBuf)> = list
        .iter()
        .skip(first)
        .take(AHEAD)
        .filter(|a| !lib.asked.contains(&a.key))
        .filter_map(|a| Some((a.key.clone(), a.art.clone()?)))
        .collect();
    let tasks: Vec<Task<Message>> = wanted
        .into_iter()
        .map(|(key, art)| {
            lib.asked.insert(key.clone());
            Task::perform(cover(art.display().to_string(), 200, 22.0), move |h| {
                Message::AlbumCover(key.clone(), h)
            })
        })
        .collect();
    Task::batch(tasks)
}

pub(crate) fn cover_read(lib: &mut Lib, key: String, handle: Option<image::Handle>) {
    if let Some(h) = handle {
        lib.covers.insert(key, h);
    }
}

pub(crate) fn scrolled(lib: &mut Lib, kept: &Kept, y: f32) -> Task<Message> {
    lib.scrolled = y;
    covers_in_view(lib, kept)
}

/// The order, as the list shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OrderChoice(pub(crate) Order);

impl std::fmt::Display for OrderChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            Order::Title => t("A–Z"),
            Order::Artist => t("Artist"),
            Order::Year => t("Year"),
            Order::Newest => t("Newest"),
        })
    }
}

const ORDERS: [OrderChoice; 4] = [
    OrderChoice(Order::Title),
    OrderChoice(Order::Artist),
    OrderChoice(Order::Year),
    OrderChoice(Order::Newest),
];

/// A row of choices that look like one pill, the chosen one lit.
pub(crate) fn segments<'a, T: Copy + PartialEq + 'a>(
    look: Look,
    choices: Vec<(T, String)>,
    chosen: T,
    press: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    let buttons: Vec<Element<'a, Message>> = choices
        .into_iter()
        .map(|(value, label)| {
            let on = value == chosen;
            button(
                text(label)
                    .size(11.5)
                    .color(if on { look.text } else { look.text_2 }),
            )
            .padding([4, 10])
            .style(move |_, status| button::Style {
                background: (on
                    || matches!(status, button::Status::Hovered | button::Status::Pressed))
                .then_some(iced::Background::Color(Color {
                    a: if on { 0.14 } else { 0.07 },
                    ..look.text
                })),
                border: iced::Border {
                    radius: 7.0.into(),
                    ..iced::Border::default()
                },
                ..button::Style::default()
            })
            .on_press(press(value))
            .into()
        })
        .collect();
    container(iced::widget::Row::with_children(buttons).spacing(2))
        .padding(3)
        .style(move |_: &Theme| container::Style {
            border: iced::Border {
                radius: 10.0.into(),
                color: look.line,
                width: 1.0,
            },
            ..container::Style::default()
        })
        .into()
}

fn placeholder<'a>(look: Look, size: f32, radius: f32) -> Element<'a, Message> {
    let icon = (size * 0.4).round().max(10.0);
    container(
        image(symbols::handle(
            Symbol::Music,
            icon as u32,
            crate::style::rgb(look.text_2),
        ))
        .width(icon)
        .height(icon),
    )
    .center(size)
    .style(move |_: &Theme| container::Style {
        background: Some(iced::Background::Color(Color {
            a: 0.10,
            ..look.text
        })),
        border: iced::Border {
            radius: radius.into(),
            ..iced::Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

fn album_cover<'a>(lib: &Lib, look: Look, album: &Album, size: f32) -> Element<'a, Message> {
    match lib.covers.get(&album.key) {
        Some(h) => image(h.clone()).width(size).height(size).into(),
        None => placeholder(look, size, (size * 0.11).max(5.0)),
    }
}

fn toolbar<'a>(lib: &Lib, kept: &Kept, look: Look, count: usize) -> Element<'a, Message> {
    let search = text_input(t("Search albums…"), &lib.search)
        .on_input(Message::LibSearch)
        .size(12)
        .padding([6, 10])
        .width(170)
        .style(move |_, _| text_input::Style {
            background: iced::Background::Color(Color {
                a: 0.06,
                ..look.text
            }),
            border: iced::Border {
                radius: 9.0.into(),
                color: look.line,
                width: 1.0,
            },
            icon: look.text_2,
            placeholder: look.text_2,
            value: look.text,
            selection: Color {
                a: 0.35,
                ..look.accent
            },
        });
    let filters = segments(
        look,
        vec![
            (Filter::All, t("All").to_string()),
            (Filter::Saved, t("Saved").to_string()),
            (Filter::Recent, t("Recent").to_string()),
        ],
        lib.filter,
        Message::LibFilter,
    );
    let how_many = if count == 1 {
        t("1 album").to_string()
    } else {
        tf("{count} albums", &[("count", &count)])
    };
    let order = pick_list(ORDERS, Some(OrderChoice(kept.order)), Message::LibOrder)
        .text_size(11.5)
        .padding([4, 8])
        .style(move |_, _| pick_list::Style {
            text_color: look.text,
            placeholder_color: look.text_2,
            handle_color: look.text_2,
            background: iced::Background::Color(Color {
                a: 0.06,
                ..look.text
            }),
            border: iced::Border {
                radius: 8.0.into(),
                color: look.line,
                width: 1.0,
            },
        });
    let views = segments(
        look,
        vec![
            (false, t("List").to_string()),
            (true, t("Grid").to_string()),
        ],
        kept.grid,
        Message::LibGrid,
    );
    container(
        row![
            search,
            filters,
            Space::new().width(Length::Fill),
            text(how_many)
                .size(11)
                .font(iced::Font::MONOSPACE)
                .color(look.text_2),
            order,
            views,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([8, 16])
    .into()
}

fn list<'a>(lib: &Lib, look: Look, albums: &[&Album]) -> Element<'a, Message> {
    let mono = iced::Font::MONOSPACE;
    let head = |label: &str, width: Length, right: bool| -> Element<'a, Message> {
        let mut words = text(label.to_uppercase())
            .size(10)
            .color(look.text_2)
            .width(width);
        if right {
            words = words.align_x(iced::alignment::Horizontal::Right);
        }
        words.into()
    };
    let header = container(
        row![
            head(t("Album"), Length::Fill, false),
            head(t("Artist"), Length::Fixed(150.0), false),
            head(t("Year"), Length::Fixed(44.0), true),
            head(t("Type"), Length::Fixed(46.0), true),
            head(t("Time"), Length::Fixed(54.0), true),
        ]
        .spacing(8),
    )
    .padding([0, 22]);
    // A thin line under the column names, as in your picture.
    let header = column![
        header,
        container(
            container(Space::new().width(Length::Fill).height(1)).style(move |_: &Theme| {
                container::Style {
                    background: Some(iced::Background::Color(look.line)),
                    ..container::Style::default()
                }
            })
        )
        .padding([0, 16]),
    ]
    .spacing(6);
    let rows: Vec<Element<'a, Message>> = albums
        .iter()
        .map(|a| {
            let line = row![
                album_cover(lib, look, a, 24.0),
                text(a.title.clone())
                    .size(12.5)
                    .font(iced::Font {
                        weight: iced::font::Weight::Semibold,
                        ..crate::style::font()
                    })
                    .color(look.text)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .width(Length::Fill),
                text(a.artist.clone())
                    .size(12)
                    .color(look.text_2)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .width(150),
                text(a.year.map(|y| y.to_string()).unwrap_or_default())
                    .size(11)
                    .font(mono)
                    .color(look.text_2)
                    .width(44)
                    .align_x(iced::alignment::Horizontal::Right),
                text(a.kind.clone())
                    .size(10.5)
                    .font(mono)
                    .color(look.accent)
                    .width(46)
                    .align_x(iced::alignment::Horizontal::Right),
                text(music::length_text(a.length))
                    .size(11)
                    .font(mono)
                    .color(look.text_2)
                    .width(54)
                    .align_x(iced::alignment::Horizontal::Right),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .clip(true);
            button(line)
                .height(ROW_H)
                .width(Length::Fill)
                .padding([0, 6])
                .style(move |_, status| button::Style {
                    background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                        .then_some(iced::Background::Color(Color {
                            a: 0.07,
                            ..look.text
                        })),
                    border: iced::Border {
                        radius: 8.0.into(),
                        ..iced::Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press(Message::PlayAlbum(a.key.clone()))
                .into()
        })
        .collect();
    column![
        header,
        meridian_shell::style::scroll(look, 
            container(iced::widget::Column::with_children(rows)).padding(iced::Padding {
                top: 0.0,
                right: 16.0,
                bottom: 8.0,
                left: 16.0,
            })
        )
        .on_scroll(|v| Message::LibScrolled(v.absolute_offset().y))
        .height(Length::Fill),
    ]
    .spacing(6)
    .into()
}

fn grid<'a>(lib: &Lib, look: Look, albums: &[&Album]) -> Element<'a, Message> {
    let cards: Vec<Element<'a, Message>> = albums
        .iter()
        .map(|a| {
            let words = column![
                text(a.title.clone())
                    .size(12)
                    .font(iced::Font {
                        weight: iced::font::Weight::Semibold,
                        ..crate::style::font()
                    })
                    .color(look.text)
                    .wrapping(iced::widget::text::Wrapping::None),
                text(a.artist.clone())
                    .size(11)
                    .color(look.text_2)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(1)
            .clip(true);
            button(column![album_cover(lib, look, a, 96.0), words].spacing(7))
                .width(Length::FillPortion(1))
                .height(CARD_H - 10.0)
                .padding(7)
                .style(move |_, status| {
                    let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: Some(iced::Background::Color(Color {
                            a: if hover { 0.09 } else { 0.04 },
                            ..look.text
                        })),
                        border: iced::Border {
                            radius: 12.0.into(),
                            color: look.line,
                            width: 1.0,
                        },
                        ..button::Style::default()
                    }
                })
                .on_press(Message::PlayAlbum(a.key.clone()))
                .into()
        })
        .collect();
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    let mut cards = cards.into_iter().peekable();
    while cards.peek().is_some() {
        let mut line: Vec<Element<'a, Message>> = cards.by_ref().take(COLUMNS).collect();
        // A short last row keeps the cards the same width.
        while line.len() < COLUMNS {
            line.push(Space::new().width(Length::FillPortion(1)).into());
        }
        rows.push(iced::widget::Row::with_children(line).spacing(10).into());
    }
    meridian_shell::style::scroll(look, container(iced::widget::Column::with_children(rows).spacing(10)).padding([4, 16]))
        .on_scroll(|v| Message::LibScrolled(v.absolute_offset().y))
        .height(Length::Fill)
        .into()
}

/// The Library tab.
pub(crate) fn view<'a>(lib: &Lib, kept: &Kept, look: Look) -> Element<'a, Message> {
    let note = |words: String| -> Element<'a, Message> {
        container(text(words).size(13).color(look.text_2))
            .center(Length::Fill)
            .into()
    };
    let Some(albums) = lib.albums.as_deref() else {
        return column![
            toolbar(lib, kept, look, 0),
            note(t("Reading your music…").into())
        ]
        .into();
    };
    let shown = music::shown(albums, kept, lib.filter, &lib.search);
    let body = if albums.is_empty() {
        note(t("Your Music folder has no songs yet.").into())
    } else if shown.is_empty() {
        note(match lib.filter {
            _ if !lib.search.trim().is_empty() => tf(
                "Nothing matches “{search}”.",
                &[("search", &lib.search.trim())],
            ),
            Filter::Saved => t("Albums you save with the heart show here.").into(),
            Filter::Recent => t("Albums you play show here.").into(),
            Filter::All => String::new(),
        })
    } else if kept.grid {
        grid(lib, look, &shown)
    } else {
        list(lib, look, &shown)
    };
    column![toolbar(lib, kept, look, shown.len()), body].into()
}
