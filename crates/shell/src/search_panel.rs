//! Universal search (blueprint 4.11, Milestone 9 part 5): Ctrl+Space,
//! Ctrl+K or the magnifier on the top bar open a search box under the bar.
//! It finds apps (the drawer's catalogue, typo-tolerant, including what an
//! app does, so "keyboard" finds Shortcuts) and files in the home folder by
//! name. Enter opens the top result. People and settings join in Milestones
//! 11 and 14.
//!
//! A sum ("12*8", "200 + 10%") shows its answer as the first result,
//! worked out like the Calculator; Enter or a click copies it (D96).
//!
//! It is shown by the panels helper (panels.rs, D92), which keeps running
//! between uses. Asking for it while it is open closes it instead, so the
//! shortcut works like a switch (the same as Super for the drawer).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use iced::widget::{
    button, column, container, image, mouse_area, scrollable, stack, text, text_input, Column,
    Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use meridian_icons::FileKind;

use crate::apps::App;
use crate::search;
use crate::style::Look;
use crate::symbols::{self, Symbol};
use meridian_shell::settings_pages::PAGES;
use meridian_config::words::{t, tf};

const WIDTH: f32 = 560.0;
const ROW_H: f32 = 40.0;
const ICON_PX: u32 = 24;
pub(crate) const SEARCH_ID: &str = "search";
const LIST_ID: &str = "results";
/// Results shown at most, and per kind.
const MAX_RESULTS: usize = 8;
const MAX_APPS: usize = 5;
const MAX_FILES: usize = 6;
/// Files and folders looked at in the home folder at most, so the search
/// stays instant even with a big home folder.
const WALK_LIMIT: usize = 5000;
/// How many folders deep the search goes.
const WALK_DEPTH: usize = 6;
/// Apps are what people look for most; on an equally good match, an app
/// comes before a file.
const APP_BONUS: u32 = 100;

/// One result: an app (index into the catalogue) or a file (index into the
/// files found).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    App(usize),
    File(usize),
    /// A Settings page (Milestone 14), index into `settings_pages::PAGES`.
    Setting(usize),
    /// The answer to a typed sum (D96).
    Answer,
}

/// At most this many Settings pages among the results.
const MAX_SETTINGS: usize = 3;

/// A file's name as words, so "tax-return_2025.pdf" is found by "return":
/// dashes, underscores and dots become spaces.
pub fn file_words(name: &str) -> String {
    name.chars()
        .map(|c| if matches!(c, '-' | '_' | '.') { ' ' } else { c })
        .collect()
}

/// The results for a query, best first: up to five apps and six files,
/// eight in all. An empty query shows nothing.
pub fn rank(query: &str, apps: &[App], files: &[PathBuf]) -> Vec<Hit> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let mut app_hits: Vec<(u32, Hit, &str)> = apps
        .iter()
        .enumerate()
        .filter_map(|(i, app)| {
            let names =
                std::iter::once(app.name.as_str()).chain(app.aliases.iter().map(String::as_str));
            let s = search::best_score(query, names);
            (s > 0).then_some((s + APP_BONUS, Hit::App(i), app.name.as_str()))
        })
        .collect();
    app_hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.cmp(b.2)));
    app_hits.truncate(MAX_APPS);

    // Settings pages, by their title and words; after apps on a tie.
    let mut setting_hits: Vec<(u32, Hit, &str)> = PAGES
        .iter()
        .enumerate()
        .filter_map(|(i, page)| {
            let s = search::best_score(query, page.names());
            (s > 0).then_some((s + APP_BONUS / 2, Hit::Setting(i), page.title()))
        })
        .collect();
    setting_hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.cmp(b.2)));
    setting_hits.truncate(MAX_SETTINGS);

    let mut file_hits: Vec<(u32, Hit, &str)> = files
        .iter()
        .enumerate()
        .filter_map(|(i, path)| {
            let name = path.file_name()?.to_str()?;
            let s = search::score(query, &file_words(name));
            (s > 0).then_some((s, Hit::File(i), name))
        })
        .collect();
    file_hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.cmp(b.2)));
    file_hits.truncate(MAX_FILES);

    let mut all = app_hits;
    all.extend(setting_hits);
    all.extend(file_hits);
    // A stable sort keeps apps first among equals.
    all.sort_by_key(|h| std::cmp::Reverse(h.0));
    all.truncate(MAX_RESULTS);
    all.into_iter().map(|(_, hit, _)| hit).collect()
}

/// The files in `home`, by name only: hidden files and folders (names
/// starting with a dot) are skipped, and at most `limit` entries are looked
/// at, `depth` folders deep. Folders closest to home come first.
pub fn walk(home: &Path, limit: usize, depth: usize) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut looked_at = 0;
    // Breadth first: home, then its folders, then theirs.
    let mut level = vec![home.to_path_buf()];
    for _ in 0..depth {
        let mut next = Vec::new();
        for folder in level {
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            let mut entries: Vec<_> = entries.flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                if looked_at >= limit {
                    return files;
                }
                looked_at += 1;
                if entry.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                // Links are not followed, so a link to / cannot run away.
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    // Folders are results too; they open in Nexus
                    // (Milestone 11).
                    files.push(entry.path());
                    next.push(entry.path());
                } else if kind.is_file() {
                    files.push(entry.path());
                }
            }
        }
        if next.is_empty() {
            break;
        }
        level = next;
    }
    files
}

/// Where a file is, shown beside its name: "~/Documents/Taxes".
pub fn folder_label(path: &Path, home: &Path) -> String {
    let parent = path.parent().unwrap_or(home);
    match parent.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => parent.display().to_string(),
    }
}

// ---------------------------------------------------------------------------
// The window.

pub(crate) struct Search {
    look: Look,
    rtl: bool,
    home: PathBuf,
    apps: Vec<App>,
    files: Vec<PathBuf>,
    tiles: HashMap<usize, image::Handle>,
    file_icons: HashMap<FileKind, image::Handle>,
    /// Nexus's folder (blueprint: the purple gradient).
    folder_icon: Option<image::Handle>,
    query: String,
    /// The typed sum and its answer, when the query is a sum.
    answer: Option<(String, String)>,
    hits: Vec<Hit>,
    selected: usize,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Query(String),
    Files(Vec<PathBuf>),
    Submit,
    Up,
    Down,
    Hover(usize),
    Open(usize),
    Close,
    Launched,
    Nothing,
}

impl Search {
    fn refresh(&mut self) {
        self.answer = meridian_shell::calc_math::sum(&self.query);
        self.hits = rank(&self.query, &self.apps, &self.files);
        if self.answer.is_some() {
            self.hits.insert(0, Hit::Answer);
            self.hits.truncate(MAX_RESULTS);
        }
        self.selected = self.selected.min(self.hits.len().saturating_sub(1));
    }

    fn open(&self, position: usize) -> Task<Message> {
        let argv = match self.hits.get(position) {
            Some(Hit::App(i)) => self.apps[*i].exec.clone(),
            // Folders in Nexus; files with their usual app, as chosen on
            // this computer.
            Some(Hit::File(i)) => vec![
                if self.files[*i].is_dir() {
                    "meridian-nexus".to_string()
                } else {
                    "xdg-open".to_string()
                },
                self.files[*i].to_string_lossy().into_owned(),
            ],
            Some(Hit::Setting(i)) => vec![
                "meridian-settings".to_string(),
                "--page".to_string(),
                PAGES[*i].id.to_string(),
            ],
            Some(Hit::Answer) => {
                // Copy the answer (not "Error"), then close.
                return match &self.answer {
                    // The compositor keeps it: this box's own clipboard
                    // would go away with the box.
                    Some((_, a)) if a != "Error" => Task::perform(
                        crate::desktops::copy_text(a.replace(',', "")),
                        |()| Message::Launched,
                    ),
                    _ => Task::none(),
                };
            }
            None => return Task::none(),
        };
        if argv.is_empty() {
            return Task::none();
        }
        Task::perform(crate::desktops::launch(argv, 0), |()| Message::Launched)
    }

    fn reveal(&self) -> Task<Message> {
        // The list shows every result (at most eight), so only keep the
        // highlighted row in view if the screen is very short.
        iced::widget::operation::scroll_to(
            LIST_ID,
            scrollable::AbsoluteOffset {
                x: 0.0,
                y: (self.selected as f32 * ROW_H - 3.0 * ROW_H).max(0.0),
            },
        )
    }
}

pub(crate) fn update(s: &mut Search, message: Message) -> Task<Message> {
    match message {
        Message::Query(q) => {
            s.query = q;
            s.selected = 0;
            s.refresh();
        }
        Message::Files(files) => {
            s.files = files;
            s.refresh();
        }
        Message::Submit => return s.open(s.selected),
        Message::Up => {
            s.selected = s.selected.saturating_sub(1);
            return s.reveal();
        }
        Message::Down => {
            if !s.hits.is_empty() {
                s.selected = (s.selected + 1).min(s.hits.len() - 1);
            }
            return s.reveal();
        }
        Message::Hover(p) => s.selected = p,
        Message::Open(p) => return s.open(p),
        Message::Launched => return Task::done(Message::Close),
        Message::Nothing => {}
        _ => {}
    }
    Task::none()
}

pub(crate) fn view(s: &Search) -> Element<'_, Message> {
    let look = s.look;
    let align = if s.rtl {
        Alignment::End
    } else {
        Alignment::Start
    };

    // The box.
    let icon = image(symbols::handle(
        Symbol::Search,
        18,
        crate::style::rgb(look.text_2),
    ))
    .width(18)
    .height(18);
    let input = text_input(t("Search apps and files"), &s.query)
        .id(SEARCH_ID)
        .on_input(Message::Query)
        .on_submit(Message::Submit)
        .size(15)
        .padding(iced::Padding::from([8, 4]))
        .align_x(align)
        .style(move |_, _| text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            icon: look.text_2,
            placeholder: look.text_2,
            value: look.text,
            selection: Color {
                a: 0.4,
                ..look.accent
            },
        });
    let mut parts: Vec<Element<'_, Message>> = vec![icon.into(), input.into()];
    if s.rtl {
        parts.reverse();
    }
    let field = container(
        iced::widget::Row::with_children(parts)
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .height(48)
    .padding(iced::Padding::from([0, 14]))
    .align_y(Alignment::Center);

    let mut body = column![field];

    // The results.
    if !s.query.trim().is_empty() {
        body = body.push(container(Space::new()).height(1).width(Length::Fill).style(
            move |_: &Theme| container::Style {
                background: Some(Background::Color(look.line)),
                ..container::Style::default()
            },
        ));
        let mut list = Column::new().padding(6);
        for (p, hit) in s.hits.iter().enumerate() {
            list = list.push(result_row(s, p, *hit));
        }
        if s.hits.is_empty() {
            list = list.push(
                container(
                    text(tf("Nothing matches \u{201c}{v1}\u{201d}", &[("v1", &(s.query.trim()))]))
                    .size(14)
                    .color(look.text_2),
                )
                .padding(14)
                .width(Length::Fill)
                .align_x(Alignment::Center),
            );
        }
        body = body.push(meridian_shell::style::scroll(look, list).id(LIST_ID));
    }

    // The accent glow along the top edge (the visual pass, D29).
    let card = container(
        column![
            container(look.glow_edge()).padding([0.0, look.radius + 2.0]),
            body
        ]
        .width(Length::Fill),
    )
    .width(WIDTH)
    .style(move |_: &Theme| container::Style {
        background: Some(look.depth()),
        border: Border {
            color: Color {
                a: 0.55,
                ..look.accent
            },
            width: 1.0,
            radius: look.radius.into(),
        },
        text_color: Some(look.text),
        ..container::Style::default()
    });

    // A see-through background that closes the search when clicked, and
    // the box centred under the bar.
    let background = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Message::Close);
    let placed = column![
        Space::new().height(crate::panel::top(look)),
        container(mouse_area(card).on_press(Message::Nothing))
            .width(Length::Fill)
            .align_x(Alignment::Center),
    ];
    stack![background, placed].into()
}

fn result_row(s: &Search, p: usize, hit: Hit) -> Element<'_, Message> {
    let look = s.look;
    let highlighted = p == s.selected;
    let (icon, name, detail): (Element<'_, Message>, String, String) = match hit {
        Hit::App(i) => {
            let app = &s.apps[i];
            let icon = match s.tiles.get(&i) {
                Some(h) => image(h.clone())
                    .width(ICON_PX as f32)
                    .height(ICON_PX as f32)
                    .into(),
                None => Space::new().width(ICON_PX as f32).into(),
            };
            (icon, app.name.clone(), t("App").to_string())
        }
        Hit::File(i) => {
            let path = &s.files[i];
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let icon = match if path.is_dir() {
                s.folder_icon.as_ref()
            } else {
                s.file_icons.get(&FileKind::from_name(&name))
            } {
                Some(h) => image(h.clone())
                    .width(ICON_PX as f32)
                    .height(ICON_PX as f32)
                    .into(),
                None => Space::new().width(ICON_PX as f32).into(),
            };
            (icon, name, folder_label(path, &s.home))
        }
        Hit::Setting(i) => {
            // Settings' own tile.
            let icon = match s
                .apps
                .iter()
                .position(|a| a.id == "meridian-settings.desktop")
                .and_then(|i| s.tiles.get(&i))
            {
                Some(h) => image(h.clone())
                    .width(ICON_PX as f32)
                    .height(ICON_PX as f32)
                    .into(),
                None => Space::new().width(ICON_PX as f32).into(),
            };
            (icon, PAGES[i].title().to_string(), t("Settings").to_string())
        }
        Hit::Answer => {
            let (sum, answer) = s.answer.clone().unwrap_or_default();
            // The Calculator's own tile.
            let icon = match s
                .apps
                .iter()
                .position(|a| a.id == "meridian-calculator.desktop")
                .and_then(|i| s.tiles.get(&i))
            {
                Some(h) => image(h.clone())
                    .width(ICON_PX as f32)
                    .height(ICON_PX as f32)
                    .into(),
                None => Space::new().width(ICON_PX as f32).into(),
            };
            let detail = if answer == "Error" {
                String::new()
            } else {
                t("Enter to copy").to_string()
            };
            (icon, format!("{sum} = {answer}"), detail)
        }
    };
    // The 2 px accent bar on the highlighted row's leading edge, as in the
    // drawer.
    let bar = container(Space::new())
        .width(2)
        .height(22)
        .style(move |_: &Theme| container::Style {
            background: highlighted.then_some(Background::Color(look.accent)),
            ..container::Style::default()
        });
    let mut parts: Vec<Element<'_, Message>> = vec![
        bar.into(),
        icon,
        text(name).size(14).color(look.text).into(),
        Space::new().width(Length::Fill).into(),
        text(detail).size(12).color(look.text_2).into(),
    ];
    if s.rtl {
        parts.reverse();
    }
    let content = container(
        iced::widget::Row::with_children(parts)
            .spacing(10)
            .align_y(Alignment::Center),
    )
    .height(Length::Fill)
    .padding(iced::Padding::from([0, 6]).right(10))
    .align_y(Alignment::Center);
    mouse_area(
        button(content)
            .width(Length::Fill)
            .height(ROW_H)
            .padding(0)
            .style(move |_, _| button::Style {
                background: highlighted.then_some(Background::Color(Color {
                    a: 0.08,
                    ..look.ink
                })),
                text_color: look.text,
                border: Border {
                    radius: (look.radius - 4.0).clamp(0.0, 6.0).into(),
                    ..Border::default()
                },
                ..button::Style::default()
            })
            .on_press(Message::Open(p)),
    )
    .on_enter(Message::Hover(p))
    .into()
}

pub(crate) fn subscription(_: &Search) -> Subscription<Message> {
    iced::event::listen_with(|event, _status, _window| {
        use iced::keyboard::{key::Named, Event, Key};
        match event {
            iced::Event::Keyboard(Event::KeyPressed {
                key: Key::Named(named),
                ..
            }) => match named {
                Named::ArrowUp => Some(Message::Up),
                Named::ArrowDown => Some(Message::Down),
                Named::Escape => Some(Message::Close),
                _ => None,
            },
            _ => None,
        }
    })
}

/// The search box's layer name (the compositor animates it by this name).
pub(crate) const NAMESPACE: &str = "meridian-search";

/// The app pictures, made once and kept while the apps stay the same (they
/// are the slow part of opening).
pub(crate) struct Kept {
    apps: Vec<App>,
    tiles: HashMap<usize, image::Handle>,
}

/// Opens the search box. `kept` holds the app pictures between openings;
/// the app list is read again each time (an app may have been installed).
pub(crate) fn open(kept: &mut Option<Kept>) -> (Search, Task<Message>) {
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    let apps = crate::apps::load();
    if kept.as_ref().is_none_or(|k| k.apps != apps) {
        let tiles = apps
            .iter()
            .enumerate()
            .map(|(i, a)| (i, symbols::app_tile(a, ICON_PX)))
            .collect();
        *kept = Some(Kept {
            apps: apps.clone(),
            tiles,
        });
    }
    let tiles = kept.as_ref().map(|k| k.tiles.clone()).unwrap_or_default();
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"));
    let file_icons = FileKind::all()
        .into_iter()
        .map(|k| {
            let pixels = meridian_icons::file_icon_rgba(k, ICON_PX)
                .unwrap_or_else(|| vec![0; (ICON_PX * ICON_PX * 4) as usize]);
            (k, image::Handle::from_rgba(ICON_PX, ICON_PX, pixels))
        })
        .collect();
    let walk_home = home.clone();
    (
        Search {
            look,
            rtl,
            home,
            apps,
            files: Vec::new(),
            tiles,
            file_icons,
            folder_icon: Some({
                let tokens = meridian_config::Tokens::installed_or_built_in();
                let c = |c: meridian_config::Color| (c.r, c.g, c.b);
                image::Handle::from_rgba(
                    ICON_PX,
                    ICON_PX,
                    meridian_shell::nexus::art::folder(
                        ICON_PX,
                        c(tokens.folder.top),
                        c(tokens.folder.bottom),
                    ),
                )
            }),
            query: String::new(),
            answer: None,
            hits: Vec::new(),
            selected: 0,
        },
        // The home folder is read in the background, so typing can start
        // at once. (The search box gets the typing once it is on screen.)
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || walk(&walk_home, WALK_LIMIT, WALK_DEPTH))
                    .await
                    .unwrap_or_default()
            },
            Message::Files,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{Category, Tile};

    fn app(name: &str, aliases: &[&str]) -> App {
        App {
            id: name.to_lowercase(),
            name: name.into(),
            aliases: aliases.iter().map(|a| (*a).to_string()).collect(),
            category: Category::System,
            tile: Tile {
                symbol: meridian_icons::AppSymbol::Fallback,
                rgb: (1, 2, 3),
                dark_symbol: false,
            },
            tile_key: String::new(),
            exec: vec![name.to_lowercase()],
            own_icon: None,
        }
    }

    fn catalogue() -> Vec<App> {
        vec![
            app("Brave", &["brave-browser", "web", "internet"]),
            app(
                "Shortcuts",
                &["meridian-shortcuts", "keyboard", "keys", "hotkeys"],
            ),
            app("VLC", &["vlc", "video", "music"]),
            app("Terminal", &["foot", "shell"]),
        ]
    }

    fn files() -> Vec<PathBuf> {
        [
            "/home/a/Documents/tax-return_2025.pdf",
            "/home/a/Documents/Brave notes.txt",
            "/home/a/Music/holiday.mp3",
            "/home/a/Pictures/keyboard-layout.png",
        ]
        .iter()
        .map(PathBuf::from)
        .collect()
    }

    #[test]
    fn settings_pages_are_found_by_name_and_words() {
        let hits = rank("bluetooth", &catalogue(), &files());
        assert!(hits.contains(&Hit::Setting(1)), "{hits:?}");
        let hits = rank("firewall", &catalogue(), &files());
        assert_eq!(hits.first(), Some(&Hit::Setting(10)));
        // An app still comes before a Settings page with the same name.
        let hits = rank("shortcuts", &catalogue(), &files());
        assert_eq!(hits.first(), Some(&Hit::App(1)));
    }

    #[test]
    fn nothing_typed_shows_nothing() {
        assert!(rank("", &catalogue(), &files()).is_empty());
        assert!(rank("   ", &catalogue(), &files()).is_empty());
    }

    #[test]
    fn apps_are_found_by_what_they_do() {
        // "keyboard" finds Shortcuts first, then the picture named after it.
        let hits = rank("keyboard", &catalogue(), &files());
        assert_eq!(hits.first(), Some(&Hit::App(1)));
        assert!(hits.contains(&Hit::File(3)));
    }

    #[test]
    fn an_app_beats_a_file_with_the_same_name() {
        let hits = rank("brave", &catalogue(), &files());
        assert_eq!(hits, vec![Hit::App(0), Hit::File(1)]);
    }

    #[test]
    fn files_are_found_by_any_word_and_with_typos() {
        assert_eq!(rank("return", &catalogue(), &files()), vec![Hit::File(0)]);
        assert_eq!(rank("holdiay", &catalogue(), &files()), vec![Hit::File(2)]);
        assert!(rank("zzzz", &catalogue(), &files()).is_empty());
    }

    #[test]
    fn typos_still_find_apps() {
        assert_eq!(rank("temrinal", &catalogue(), &files())[0], Hit::App(3));
    }

    #[test]
    fn at_most_eight_results() {
        let many: Vec<PathBuf> = (0..30)
            .map(|n| PathBuf::from(format!("/h/report-{n}.txt")))
            .collect();
        let hits = rank("report", &catalogue(), &many);
        assert_eq!(hits.len(), MAX_FILES);
        assert!(hits.len() <= MAX_RESULTS);
    }

    #[test]
    fn file_names_become_words() {
        assert_eq!(file_words("tax-return_2025.pdf"), "tax return 2025 pdf");
    }

    #[test]
    fn folders_are_shown_from_home() {
        let home = Path::new("/home/a");
        assert_eq!(
            folder_label(Path::new("/home/a/Documents/Taxes/x.pdf"), home),
            "~/Documents/Taxes"
        );
        assert_eq!(folder_label(Path::new("/home/a/x.pdf"), home), "~");
    }

    #[test]
    fn the_walk_skips_hidden_things_and_stops_at_the_limit() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("meridian-walk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Documents/deep"))?;
        std::fs::create_dir_all(root.join(".cache"))?;
        std::fs::write(root.join("top.txt"), "")?;
        std::fs::write(root.join(".secret"), "")?;
        std::fs::write(root.join(".cache/hidden.txt"), "")?;
        std::fs::write(root.join("Documents/a.pdf"), "")?;
        std::fs::write(root.join("Documents/deep/b.pdf"), "")?;

        let names = |v: Vec<PathBuf>| -> Vec<String> {
            v.iter()
                .map(|p| {
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect()
        };
        // Closest to home first; folders too (they open in Nexus); nothing
        // hidden.
        assert_eq!(
            names(walk(&root, 100, 6)),
            ["Documents", "top.txt", "a.pdf", "deep", "b.pdf"]
        );
        // Two levels deep only.
        assert_eq!(
            names(walk(&root, 100, 2)),
            ["Documents", "top.txt", "a.pdf", "deep"]
        );
        // The limit counts everything looked at, hidden or not.
        assert!(walk(&root, 2, 6).len() <= 2);
        std::fs::remove_dir_all(&root)
    }
}
