//! The Video Library (D105, step 6), like your pictures: a search box,
//! the folders (All, Movies, Shows, Clips... as they are in the Videos
//! folder), List or Grid. Each film has its preview picture with a thin
//! line showing how far it was watched; a click plays it (from where it
//! was left).
//!
//! The films are listed at once from what was found before; new ones are
//! then looked at by mpv one at a time in the background (length, size,
//! preview), so the list fills in as it goes.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use iced::widget::{button, column, container, image, row, stack, text, text_input, Space};
use iced::{Alignment, Color, Element, Length, Task, Theme};
use meridian_config::words::{t, tf};
use meridian_shell::videos::{self, Film};

use crate::media_full::Message;
use crate::media_library::segments;
use crate::media_shelf::wide_picture;
use crate::style::Look;
use crate::symbols::{self, Symbol};

/// The last list, kept between openings.
static FILMS: Mutex<Option<Arc<Vec<Film>>>> = Mutex::new(None);

const COLUMNS: usize = 3;
/// Pictures asked for at a time.
const AHEAD: usize = 40;

pub(crate) struct VidLib {
    pub(crate) films: Option<Arc<Vec<Film>>>,
    /// Where each film was left (seconds).
    resume: HashMap<PathBuf, f64>,
    pub(crate) search: String,
    /// The folder shown (None: all).
    pub(crate) folder: Option<String>,
    pictures: HashMap<PathBuf, image::Handle>,
    asked: HashSet<PathBuf>,
    /// A film is being looked at by mpv.
    probing: bool,
}

impl VidLib {
    pub(crate) fn new() -> VidLib {
        VidLib {
            films: FILMS.lock().ok().and_then(|f| f.clone()),
            resume: HashMap::new(),
            search: String::new(),
            folder: None,
            pictures: HashMap::new(),
            asked: HashSet::new(),
            probing: false,
        }
    }
}

/// Lists the Videos folder (quick) and where films were left.
pub(crate) fn read() -> Task<Message> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(|| {
                let films = meridian_shell::folders::videos()
                    .map(|root| videos::scan(&root))
                    .unwrap_or_default();
                (films, videos::resume_points())
            })
            .await
            .unwrap_or_default()
        },
        |(films, resume)| Message::Films(Arc::new(films), Arc::new(resume)),
    )
}

/// The next film to look at, if none is being looked at.
fn probe_next(lib: &mut VidLib) -> Task<Message> {
    if lib.probing {
        return Task::none();
    }
    let Some(film) = lib
        .films
        .as_ref()
        .and_then(|f| f.iter().find(|f| !f.probed).cloned())
    else {
        return Task::none();
    };
    lib.probing = true;
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || videos::probe(film))
                .await
                .ok()
        },
        |film| match film {
            Some(f) => Message::FilmProbed(Box::new(f)),
            None => Message::Done,
        },
    )
}

fn keep(lib: &mut VidLib, films: Arc<Vec<Film>>) {
    if let Ok(mut kept) = FILMS.lock() {
        *kept = Some(Arc::clone(&films));
    }
    lib.films = Some(films);
}

pub(crate) fn films_read(
    lib: &mut VidLib,
    films: Arc<Vec<Film>>,
    resume: Arc<HashMap<PathBuf, f64>>,
) -> Task<Message> {
    keep(lib, films);
    lib.resume = (*resume).clone();
    Task::batch([pictures(lib), probe_next(lib)])
}

/// One film looked at: kept, its picture asked for, the next one.
pub(crate) fn film_probed(lib: &mut VidLib, film: Film) -> Task<Message> {
    lib.probing = false;
    let mut list: Vec<Film> = lib.films.as_deref().cloned().unwrap_or_default();
    if let Some(slot) = list.iter_mut().find(|f| f.path == film.path) {
        *slot = film;
    }
    // Kept on disk as it goes, so a closed panel loses nothing.
    let all_done = list.iter().all(|f| f.probed);
    if all_done || list.iter().filter(|f| f.probed).count() % 5 == 0 {
        videos::remember(&list);
    }
    keep(lib, Arc::new(list));
    Task::batch([pictures(lib), probe_next(lib)])
}

/// Asks for the pictures not asked for yet (the first ones shown).
pub(crate) fn pictures(lib: &mut VidLib) -> Task<Message> {
    let Some(films) = lib.films.clone() else {
        return Task::none();
    };
    let wanted: Vec<PathBuf> = videos::shown(&films, lib.folder.as_deref(), &lib.search)
        .iter()
        .filter_map(|f| f.picture.clone())
        .filter(|p| !lib.asked.contains(p))
        .take(AHEAD)
        .collect();
    let tasks: Vec<Task<Message>> = wanted
        .into_iter()
        .map(|p| {
            lib.asked.insert(p.clone());
            let key = p.clone();
            Task::perform(wide_picture(p, 320, 180, 14.0), move |h| {
                Message::FilmPicture(key.clone(), h)
            })
        })
        .collect();
    Task::batch(tasks)
}

pub(crate) fn picture_read(lib: &mut VidLib, path: PathBuf, handle: Option<image::Handle>) {
    if let Some(h) = handle {
        lib.pictures.insert(path, h);
    }
}

/// How far a film was watched (0 to 1; 0: not started).
fn watched(lib: &VidLib, film: &Film) -> f32 {
    match lib.resume.get(&film.path) {
        Some(at) if film.length > 0.0 => (at / film.length).clamp(0.0, 1.0) as f32,
        _ => 0.0,
    }
}

/// A film's length: "2h 04m", "48m", "0:20" (nothing while not known yet).
fn length(film: &Film) -> String {
    if film.length >= 60.0 {
        meridian_shell::music::length_text((film.length * 1e6) as i64)
    } else if film.length > 0.0 {
        // A short clip: its seconds ("0:20").
        meridian_shell::mpris::time_text((film.length * 1e6) as i64)
    } else {
        String::new()
    }
}

/// The preview picture, `w` × `h`, with the watched line along its bottom.
fn preview<'a>(lib: &VidLib, look: Look, film: &Film, w: f32, h: f32) -> Element<'a, Message> {
    let picture: Element<'a, Message> = match film.picture.as_ref().and_then(|p| lib.pictures.get(p)) {
        Some(handle) => image(handle.clone()).width(w).height(h).into(),
        None => container(
            image(symbols::handle(
                Symbol::Play,
                (h * 0.4).max(10.0) as u32,
                crate::style::rgb(look.text_2),
            ))
            .width((h * 0.4).max(10.0))
            .height((h * 0.4).max(10.0)),
        )
        .center_x(w)
        .center_y(h)
        .style(move |_: &Theme| container::Style {
            background: Some(iced::Background::Color(Color { a: 0.10, ..look.text })),
            border: iced::Border {
                radius: (h * 0.12).into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
        .into(),
    };
    let done = watched(lib, film);
    if done <= 0.0 {
        return picture;
    }
    let bar_h = if h > 40.0 { 3.0 } else { 2.0 };
    let line = container(
        container(Space::new())
            .width(w * done)
            .height(bar_h)
            .style(move |_: &Theme| container::Style {
                background: Some(iced::Background::Color(look.accent)),
                ..container::Style::default()
            }),
    )
    .width(w)
    .height(h)
    .align_y(Alignment::End);
    stack![picture, line].into()
}

fn toolbar<'a>(lib: &VidLib, look: Look, grid: bool, count: usize) -> Element<'a, Message> {
    let search = text_input(t("Search videos…"), &lib.search)
        .on_input(Message::VidSearch)
        .size(12)
        .padding([6, 10])
        .width(170)
        .style(move |_, _| text_input::Style {
            background: iced::Background::Color(Color { a: 0.06, ..look.text }),
            border: iced::Border {
                radius: 9.0.into(),
                color: look.line,
                width: 1.0,
            },
            icon: look.text_2,
            placeholder: look.text_2,
            value: look.text,
            selection: Color { a: 0.35, ..look.accent },
        });
    let mut choices: Vec<(Option<String>, String)> = vec![(None, t("All").to_string())];
    if let Some(films) = &lib.films {
        // Up to four folders fit beside the search box.
        choices.extend(
            videos::folders(films)
                .into_iter()
                .take(4)
                .map(|f| (Some(f.clone()), f)),
        );
    }
    // A segment needs a copyable value: the folder's place in the list.
    let index = |f: &Option<String>| choices.iter().position(|(c, _)| c == f).unwrap_or(0);
    let chosen = index(&lib.folder);
    let values: Vec<Option<String>> = choices.iter().map(|(c, _)| c.clone()).collect();
    let folders = segments(
        look,
        choices
            .iter()
            .enumerate()
            .map(|(i, (_, label))| (i, label.clone()))
            .collect(),
        chosen,
        move |i| Message::VidFolder(values.get(i).cloned().flatten()),
    );
    let how_many = if count == 1 {
        t("1 video").to_string()
    } else {
        tf("{count} videos", &[("count", &count)])
    };
    let views = segments(
        look,
        vec![(false, t("List").to_string()), (true, t("Grid").to_string())],
        grid,
        Message::VidGrid,
    );
    container(
        row![
            search,
            folders,
            Space::new().width(Length::Fill),
            text(how_many)
                .size(11)
                .font(iced::Font::MONOSPACE)
                .color(look.text_2),
            views,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([8, 16])
    .into()
}

fn list<'a>(lib: &VidLib, look: Look, films: &[&Film]) -> Element<'a, Message> {
    let mono = iced::Font::MONOSPACE;
    let head = |label: &str, width: Length, right: bool| -> Element<'a, Message> {
        let mut words = text(label.to_uppercase()).size(10).color(look.text_2).width(width);
        if right {
            words = words.align_x(iced::alignment::Horizontal::Right);
        }
        words.into()
    };
    let header = container(
        row![
            head(t("Title"), Length::Fill, false),
            head(t("Folder"), Length::Fixed(100.0), false),
            head(t("Quality"), Length::Fixed(60.0), true),
            head(t("Type"), Length::Fixed(44.0), true),
            head(t("Length"), Length::Fixed(58.0), true),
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
    let rows: Vec<Element<'a, Message>> = films
        .iter()
        .map(|f| {
            let line = row![
                preview(lib, look, f, 40.0, 24.0),
                text(f.title.clone())
                    .size(12.5)
                    .font(iced::Font {
                        weight: iced::font::Weight::Semibold,
                        ..crate::style::font()
                    })
                    .color(look.text)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .width(Length::Fill),
                text(f.folder.clone())
                    .size(12)
                    .color(look.text_2)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .width(100),
                text(videos::quality(f.height))
                    .size(11)
                    .font(mono)
                    .color(look.accent)
                    .width(60)
                    .align_x(iced::alignment::Horizontal::Right),
                text(f.kind.clone())
                    .size(10.5)
                    .font(mono)
                    .color(look.text_2)
                    .width(44)
                    .align_x(iced::alignment::Horizontal::Right),
                text(length(f))
                    .size(11)
                    .font(mono)
                    .color(look.text_2)
                    .width(58)
                    .align_x(iced::alignment::Horizontal::Right),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .clip(true);
            button(line)
                .height(36)
                .width(Length::Fill)
                .padding([0, 6])
                .style(move |_, status| button::Style {
                    background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                        .then_some(iced::Background::Color(Color { a: 0.07, ..look.text })),
                    border: iced::Border {
                        radius: 8.0.into(),
                        ..iced::Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press(Message::PlayFilm(f.path.clone()))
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
        .height(Length::Fill),
    ]
    .spacing(6)
    .into()
}

fn grid<'a>(lib: &VidLib, look: Look, films: &[&Film]) -> Element<'a, Message> {
    let (w, h) = (184.0, 103.5);
    let cards: Vec<Element<'a, Message>> = films
        .iter()
        .map(|f| {
            let quality = videos::quality(f.height);
            let mut picture = vec![preview(lib, look, f, w, h)];
            if !quality.is_empty() {
                picture.push(
                    container(
                        container(text(quality).size(9.5).font(iced::Font::MONOSPACE).color(Color::WHITE))
                            .padding([2, 5])
                            .style(|_: &Theme| container::Style {
                                background: Some(iced::Background::Color(Color {
                                    a: 0.6,
                                    ..Color::BLACK
                                })),
                                border: iced::Border {
                                    radius: 4.0.into(),
                                    ..iced::Border::default()
                                },
                                ..container::Style::default()
                            }),
                    )
                    .width(w)
                    .padding(6)
                    .align_x(iced::alignment::Horizontal::Right)
                    .into(),
                );
            }
            let meta = if f.folder.is_empty() {
                length(f)
            } else if f.length > 0.0 {
                format!("{} · {}", f.folder, length(f))
            } else {
                f.folder.clone()
            };
            let words = column![
                text(f.title.clone())
                    .size(12)
                    .font(iced::Font {
                        weight: iced::font::Weight::Semibold,
                        ..crate::style::font()
                    })
                    .color(look.text)
                    .wrapping(iced::widget::text::Wrapping::None),
                text(meta)
                    .size(11)
                    .color(look.text_2)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(1)
            .clip(true);
            button(column![stack(picture), words].spacing(7))
                .width(Length::FillPortion(1))
                .padding(6)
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
                .on_press(Message::PlayFilm(f.path.clone()))
                .into()
        })
        .collect();
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    let mut cards = cards.into_iter().peekable();
    while cards.peek().is_some() {
        let mut line: Vec<Element<'a, Message>> = cards.by_ref().take(COLUMNS).collect();
        while line.len() < COLUMNS {
            line.push(Space::new().width(Length::FillPortion(1)).into());
        }
        rows.push(iced::widget::Row::with_children(line).spacing(10).into());
    }
    meridian_shell::style::scroll(look, container(iced::widget::Column::with_children(rows).spacing(10)).padding([4, 16]))
        .height(Length::Fill)
        .into()
}

/// The Video Library.
pub(crate) fn view<'a>(lib: &VidLib, look: Look, grid_view: bool) -> Element<'a, Message> {
    let note = |words: String| -> Element<'a, Message> {
        container(text(words).size(13).color(look.text_2))
            .center(Length::Fill)
            .into()
    };
    let Some(films) = lib.films.as_deref() else {
        return column![toolbar(lib, look, grid_view, 0), note(t("Looking for your videos…").into())].into();
    };
    let shown = videos::shown(films, lib.folder.as_deref(), &lib.search);
    let body = if films.is_empty() {
        note(t("Your Videos folder has no films yet.").into())
    } else if shown.is_empty() {
        note(tf("Nothing matches “{search}”.", &[("search", &lib.search.trim())]))
    } else if grid_view {
        grid(lib, look, &shown)
    } else {
        list(lib, look, &shown)
    };
    column![toolbar(lib, look, grid_view, shown.len()), body].into()
}
