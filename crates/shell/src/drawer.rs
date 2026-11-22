//! The All apps drawer (blueprint 4.3, with your changes in decision D21):
//! centred, list only, categories, search at the bottom, right-click
//! "Open on desktop". Started by the compositor on Super tap or Ctrl+Alt+D,
//! and closed again by it on the next tap.

use std::collections::HashMap;

use iced::widget::{
    button, column, container, image, mouse_area, pin, scrollable, stack, text, text_input, Column,
    Space,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Point, Subscription, Task, Theme,
};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;

use crate::apps::{App, Category};
use crate::search;
use crate::style::Look;
use crate::symbols::{self, Symbol};

const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 540.0;
const ROW_H: f32 = 40.0;
const HEADING_H: f32 = 30.0;
const SEARCH_H: f32 = 52.0;
const TILE_PX: u32 = 24;
const LIST_ID: &str = "apps";
const SEARCH_ID: &str = "search";

/// One line of the list.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Line {
    Heading(Category),
    /// Index into `Drawer::apps`, and the app's position among app lines.
    App(usize, usize),
}

struct Drawer {
    look: Look,
    rtl: bool,
    apps: Vec<App>,
    tiles: HashMap<usize, image::Handle>,
    query: String,
    /// Position of the highlighted app among the app lines.
    selected: usize,
    /// "Open on desktop" menu: which app (index into `apps`), and where.
    menu: Option<(usize, Point)>,
    cursor: Point,
    desktops: u8,
    scroll_y: f32,
    list_h: f32,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Query(String),
    Submit,
    Up,
    Down,
    Hover(usize),
    Open(usize),
    Context(usize),
    OpenOn(usize, u8),
    CloseMenu,
    Escape,
    Close,
    Cursor(Point),
    Scrolled(scrollable::Viewport),
    Desktops(u8),
    Launched,
    Nothing,
}

impl Drawer {
    /// The list as shown: grouped by category, or ranked by the search.
    fn lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        if self.query.trim().is_empty() {
            let mut position = 0;
            for category in Category::ALL {
                let mut first = true;
                for (i, app) in self
                    .apps
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.category == category)
                {
                    let _ = app;
                    if first {
                        lines.push(Line::Heading(category));
                        first = false;
                    }
                    lines.push(Line::App(i, position));
                    position += 1;
                }
            }
        } else {
            let mut ranked: Vec<(u32, usize)> = self
                .apps
                .iter()
                .enumerate()
                .map(|(i, app)| {
                    let names = std::iter::once(app.name.as_str())
                        .chain(app.aliases.iter().map(String::as_str));
                    (search::best_score(&self.query, names), i)
                })
                .filter(|(score, _)| *score > 0)
                .collect();
            ranked.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then(self.apps[a.1].name.cmp(&self.apps[b.1].name))
            });
            lines.extend(
                ranked
                    .into_iter()
                    .enumerate()
                    .map(|(pos, (_, i))| Line::App(i, pos)),
            );
        }
        lines
    }

    fn app_count(&self) -> usize {
        self.lines()
            .iter()
            .filter(|l| matches!(l, Line::App(..)))
            .count()
    }

    fn app_at(&self, position: usize) -> Option<usize> {
        self.lines().into_iter().find_map(|l| match l {
            Line::App(i, p) if p == position => Some(i),
            _ => None,
        })
    }

    /// Scrolls so the highlighted app is visible.
    fn reveal(&self) -> Task<Message> {
        let mut y = 0.0;
        for line in self.lines() {
            match line {
                Line::Heading(_) => y += HEADING_H,
                Line::App(_, p) if p == self.selected => break,
                Line::App(..) => y += ROW_H,
            }
        }
        let target = if y < self.scroll_y {
            Some(y)
        } else if y + ROW_H > self.scroll_y + self.list_h {
            Some(y + ROW_H - self.list_h)
        } else {
            None
        };
        match target {
            Some(y) => iced::widget::operation::scroll_to(
                LIST_ID,
                scrollable::AbsoluteOffset {
                    x: 0.0,
                    y: y.max(0.0),
                },
            ),
            None => Task::none(),
        }
    }

    fn open(&self, app: usize, desktop: u8) -> Task<Message> {
        let Some(app) = self.apps.get(app) else {
            return Task::none();
        };
        Task::perform(crate::desktops::launch(app.exec.clone(), desktop), |()| {
            Message::Launched
        })
    }
}

fn update(d: &mut Drawer, message: Message) -> Task<Message> {
    match message {
        Message::Query(q) => {
            d.query = q;
            d.selected = 0;
            d.menu = None;
            return iced::widget::operation::scroll_to(
                LIST_ID,
                scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
            );
        }
        Message::Submit => {
            if let Some(app) = d.app_at(d.selected) {
                return d.open(app, 0);
            }
        }
        Message::Up => {
            d.selected = d.selected.saturating_sub(1);
            return d.reveal();
        }
        Message::Down => {
            let count = d.app_count();
            if count > 0 {
                d.selected = (d.selected + 1).min(count - 1);
            }
            return d.reveal();
        }
        Message::Hover(p) => {
            if d.menu.is_none() {
                d.selected = p;
            }
        }
        Message::Open(p) => {
            if let Some(app) = d.app_at(p) {
                return d.open(app, 0);
            }
        }
        Message::Context(p) => {
            if let Some(app) = d.app_at(p) {
                d.selected = p;
                d.menu = Some((app, d.cursor));
            }
        }
        Message::OpenOn(app, desktop) => return d.open(app, desktop),
        Message::CloseMenu => d.menu = None,
        Message::Escape => {
            if d.menu.take().is_none() {
                return iced::exit();
            }
        }
        Message::Close | Message::Launched => return iced::exit(),
        Message::Cursor(p) => d.cursor = p,
        Message::Scrolled(viewport) => {
            d.scroll_y = viewport.absolute_offset().y;
            d.list_h = viewport.bounds().height;
        }
        Message::Desktops(n) => d.desktops = n.max(1),
        Message::Nothing => {}
        _ => {}
    }
    Task::none()
}

fn row_style(look: Look, highlighted: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, _| button::Style {
        background: highlighted.then_some(Background::Color(Color {
            a: 0.08,
            ..look.ink
        })),
        text_color: look.text,
        border: Border {
            radius: 6.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

fn view(d: &Drawer) -> Element<'_, Message> {
    let look = d.look;
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };
    let mut list = Column::new().padding(iced::Padding::from([6, 8]));
    let lines = d.lines();
    for line in &lines {
        let item: Element<'_, Message> = match *line {
            Line::Heading(category) => container(
                text(category.title())
                    .size(12)
                    .font(bold)
                    .color(look.text_2),
            )
            .height(HEADING_H)
            .padding(iced::Padding::from([10, 10]).bottom(2))
            .width(Length::Fill)
            .align_x(if d.rtl {
                Alignment::End
            } else {
                Alignment::Start
            })
            .into(),
            Line::App(i, p) => {
                let app = &d.apps[i];
                let highlighted = p == d.selected;
                // The 2 px accent bar on the highlighted row's leading edge.
                let bar = container(Space::new())
                    .width(2)
                    .height(22)
                    .style(move |_: &Theme| container::Style {
                        background: highlighted.then_some(Background::Color(look.accent)),
                        ..container::Style::default()
                    });
                let tile: Element<'_, Message> = match d.tiles.get(&i) {
                    Some(h) => image(h.clone())
                        .width(TILE_PX as f32)
                        .height(TILE_PX as f32)
                        .into(),
                    None => Space::new().width(TILE_PX as f32).into(),
                };
                let name = text(app.name.clone()).size(14).color(look.text);
                let mut parts: Vec<Element<'_, Message>> = vec![bar.into(), tile, name.into()];
                if d.rtl {
                    parts.reverse();
                }
                let content = iced::widget::Row::with_children(parts)
                    .spacing(10)
                    .align_y(Alignment::Center);
                let content: Element<'_, Message> = if d.rtl {
                    container(content)
                        .width(Length::Fill)
                        .align_x(Alignment::End)
                        .into()
                } else {
                    content.into()
                };
                // Centred vertically in the row.
                let content = container(content)
                    .height(Length::Fill)
                    .align_y(Alignment::Center);
                mouse_area(
                    button(content)
                        .width(Length::Fill)
                        .height(ROW_H)
                        .padding(iced::Padding::from([0, 6]))
                        .style(row_style(look, highlighted))
                        .on_press(Message::Open(p)),
                )
                .on_enter(Message::Hover(p))
                .on_right_press(Message::Context(p))
                .into()
            }
        };
        list = list.push(item);
    }
    if !lines.iter().any(|l| matches!(l, Line::App(..))) {
        list = list.push(
            container(
                text(format!("No apps match \u{201c}{}\u{201d}", d.query.trim()))
                    .size(14)
                    .color(look.text_2),
            )
            .padding(16)
            .width(Length::Fill)
            .align_x(Alignment::Center),
        );
    }

    let search_icon = image(symbols::handle(
        Symbol::Search,
        18,
        crate::style::rgb(look.text_2),
    ))
    .width(18)
    .height(18);
    let input = text_input("Search apps", &d.query)
        .id(SEARCH_ID)
        .on_input(Message::Query)
        .on_submit(Message::Submit)
        .size(14)
        .padding(iced::Padding::from([8, 4]))
        .align_x(if d.rtl {
            Alignment::End
        } else {
            Alignment::Start
        })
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
    let mut search_parts: Vec<Element<'_, Message>> = vec![search_icon.into(), input.into()];
    if d.rtl {
        search_parts.reverse();
    }
    let search = container(
        iced::widget::Row::with_children(search_parts)
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .height(SEARCH_H)
    .padding(iced::Padding::from([0, 16]))
    .align_y(Alignment::Center);
    let divider = container(Space::new())
        .height(1)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.line)),
            ..container::Style::default()
        });

    let body = column![
        scrollable(list)
            .id(LIST_ID)
            .height(Length::Fill)
            .on_scroll(Message::Scrolled),
        divider,
        search
    ];
    // The accent outline, like the focused window: a 1 px accent ring
    // around the card's own 1 px border.
    let card = container(
        container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(look.surface)),
                border: Border {
                    color: Color {
                        a: 0.55,
                        ..look.accent
                    },
                    width: 1.0,
                    radius: look.radius.into(),
                },
                ..container::Style::default()
            }),
    )
    .padding(1)
    .width(WIDTH)
    .height(HEIGHT)
    .style(move |_: &Theme| container::Style {
        border: Border {
            color: look.accent,
            width: 1.0,
            radius: (look.radius + 1.0).into(),
        },
        ..container::Style::default()
    });

    let dim = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_: &Theme| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.30,
                    ..Color::BLACK
                })),
                ..container::Style::default()
            }),
    )
    .on_press(Message::Close);
    let centred = container(mouse_area(card).on_press(Message::Nothing))
        .width(Length::Fill)
        .height(Length::Fill)
        .center(Length::Fill);

    let mut layers = stack![dim, centred];
    if let Some((app, at)) = d.menu {
        let mut items = column![container(
            text("Open on desktop")
                .size(12)
                .font(bold)
                .color(look.text_2)
        )
        .padding(iced::Padding::from([6, 12]))]
        .width(180);
        for desktop in 1..=d.desktops {
            items = items.push(
                button(text(format!("Desktop {desktop}")).size(13))
                    .width(Length::Fill)
                    .padding(iced::Padding::from([6, 12]))
                    .style(move |_, status| button::Style {
                        background: matches!(
                            status,
                            button::Status::Hovered | button::Status::Pressed
                        )
                        .then_some(Background::Color(Color {
                            a: 0.08,
                            ..look.ink
                        })),
                        text_color: look.text,
                        ..button::Style::default()
                    })
                    .on_press(Message::OpenOn(app, desktop)),
            );
        }
        let menu = container(items.padding(4)).style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface_2)),
            border: Border {
                color: Color {
                    a: 0.45,
                    ..look.accent
                },
                width: 1.0,
                radius: look.radius.into(),
            },
            ..container::Style::default()
        });
        layers = layers
            .push(
                mouse_area(
                    container(Space::new())
                        .width(Length::Fill)
                        .height(Length::Fill),
                )
                .on_press(Message::CloseMenu),
            )
            .push(pin(mouse_area(menu).on_press(Message::Nothing)).position(at));
    }
    mouse_area(layers).on_move(Message::Cursor).into()
}

fn subscription(_: &Drawer) -> Subscription<Message> {
    iced::event::listen_with(|event, _status, _window| {
        use iced::keyboard::{key::Named, Event, Key};
        match event {
            iced::Event::Keyboard(Event::KeyPressed {
                key: Key::Named(named),
                ..
            }) => match named {
                Named::ArrowUp => Some(Message::Up),
                Named::ArrowDown => Some(Message::Down),
                Named::Escape => Some(Message::Escape),
                _ => None,
            },
            _ => None,
        }
    })
}

pub fn run() -> anyhow::Result<()> {
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    let apps = crate::apps::load();
    iced_layershell::application(
        move || {
            let tiles = apps
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    (
                        i,
                        symbols::tile(a.tile.symbol, a.tile.rgb, a.tile.dark_symbol, TILE_PX),
                    )
                })
                .collect();
            (
                Drawer {
                    look,
                    rtl,
                    apps: apps.clone(),
                    tiles,
                    query: String::new(),
                    selected: 0,
                    menu: None,
                    cursor: Point::ORIGIN,
                    desktops: 3,
                    scroll_y: 0.0,
                    list_h: HEIGHT - SEARCH_H - 1.0,
                },
                Task::batch([
                    iced::widget::operation::focus(SEARCH_ID),
                    Task::perform(crate::desktops::count(), Message::Desktops),
                ]),
            )
        },
        || "meridian-drawer".to_owned(),
        update,
        view,
    )
    .style(|_: &Drawer, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Drawer| Theme::Dark)
    .subscription(subscription)
    .settings(Settings {
        layer_settings: LayerShellSettings {
            // The whole screen below the top bar (exclusive zone 0 keeps the
            // bar's space free), so clicking beside the drawer closes it.
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Overlay,
            exclusive_zone: 0,
            size: None,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            start_mode: StartMode::Active,
            ..LayerShellSettings::default()
        },
        default_font: crate::style::font(),
        ..Settings::default()
    })
    .run()
    .map_err(|e| anyhow::anyhow!("drawer: {e}"))
}
