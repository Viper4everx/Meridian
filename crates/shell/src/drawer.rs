//! The All apps drawer (blueprint 4.3, with your changes in decision D21):
//! centred, list only, search at the bottom, right-click "Open on
//! desktop". Since D65 (your example picture): one A–Z list without
//! category headings, bigger rows, square corners, in the theme's
//! colours.
//!
//! It keeps running between uses (D89, from the review's advice): the
//! compositor starts it hidden when the session begins and sends SIGUSR1 to
//! show or hide it (Super tap, Ctrl+Alt+D) and SIGUSR2 to hide it (a click
//! beside it). Showing creates its panel again with the apps, pictures and
//! look already loaded, so it opens at once. The panel is only as big as the
//! drawer itself; the compositor dims the screen behind it.

use std::collections::HashMap;

use iced::widget::{
    button, column, container, image, mouse_area, pin, scrollable, stack, text, text_input, Column,
    Space,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Point, Subscription, Task, Theme,
};
use iced_layershell::reexport::{
    Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings, OutputOption,
};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;

use crate::apps::App;
use crate::search;
use crate::style::Look;
use crate::symbols::{self, Symbol};
use meridian_config::words::{t, tf};

const WIDTH: f32 = 580.0;
const HEIGHT: f32 = 380.0;
const ROW_H: f32 = 40.0;
const SEARCH_H: f32 = 64.0;
const TILE_PX: u32 = 24;
/// Space around the rows inside the list.
const LIST_PAD: f32 = 12.0;
const LIST_ID: &str = "apps";
const SEARCH_ID: &str = "search";

/// One line of the list.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Line {
    /// Index into `Drawer::apps`, and the app's position in the list.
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
    /// The drawer's panel while it shows; None while hidden.
    window: Option<iced::window::Id>,
}

#[to_layer_message(multi)]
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
    /// From the compositor: show if hidden, hide if showing (SIGUSR1).
    Toggle,
    /// From the compositor: hide (SIGUSR2, a click beside the drawer).
    Hide,
    /// The look changed in Appearance Studio.
    LookChanged,
    /// The panel is on screen: the search box gets the typing.
    Opened,
    /// Background refresh of installed apps finished.
    AppsLoaded(Vec<App>),
}

impl Drawer {
    /// The list as shown: A–Z by name, or ranked by the search.
    fn lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        if self.query.trim().is_empty() {
            let mut order: Vec<usize> = (0..self.apps.len()).collect();
            order.sort_by_key(|&i| self.apps[i].name.to_lowercase());
            lines.extend(
                order
                    .into_iter()
                    .enumerate()
                    .map(|(pos, i)| Line::App(i, pos)),
            );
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
        self.lines().len()
    }

    fn app_at(&self, position: usize) -> Option<usize> {
        self.lines().into_iter().find_map(|l| match l {
            Line::App(i, p) if p == position => Some(i),
            Line::App(..) => None,
        })
    }

    /// Scrolls so the highlighted app is visible.
    fn reveal(&self) -> Task<Message> {
        // The list's top padding, then one row per app.
        let y = LIST_PAD + ROW_H * self.selected as f32;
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

impl Drawer {
    /// Shows the drawer immediately using cached apps, then refreshes the
    /// installed app list in the background.
    fn show(&mut self) -> Task<Message> {
        if self.window.is_some() {
            return Task::none();
        }
        self.query.clear();
        self.selected = 0;
        self.menu = None;
        self.scroll_y = 0.0;
        let id = iced::window::Id::unique();
        self.window = Some(id);
        Task::batch([
            Task::done(Message::NewLayerShell {
                settings: NewLayerShellSettings {
                    size: Some((WIDTH as u32, HEIGHT as u32)),
                    layer: Layer::Overlay,
                    // No anchor: centred. Exclusive zone 0 keeps it clear
                    // of the top bar, as before.
                    anchor: Anchor::empty(),
                    exclusive_zone: Some(0),
                    margin: None,
                    keyboard_interactivity: KeyboardInteractivity::Exclusive,
                    output_option: OutputOption::Active,
                    events_transparent: false,
                    namespace: Some("meridian-drawer".to_string()),
                },
                id,
            }),
            Task::perform(crate::desktops::count(), Message::Desktops),
            Task::perform(
                async {
                    tokio::task::spawn_blocking(crate::apps::load)
                        .await
                        .unwrap_or_default()
                },
                Message::AppsLoaded,
            ),
        ])
    }

    /// Hides the drawer: its panel goes, everything else stays loaded.
    fn hide(&mut self) -> Task<Message> {
        self.menu = None;
        match self.window.take() {
            Some(id) => Task::done(Message::RemoveWindow(id)),
            None => Task::none(),
        }
    }
}

/// The app pictures, made once (they are the slow part of opening).
fn tiles_for(apps: &[App]) -> HashMap<usize, image::Handle> {
    apps.iter()
        .enumerate()
        .map(|(i, a)| (i, symbols::app_tile(a, TILE_PX)))
        .collect()
}

fn update(d: &mut Drawer, message: Message) -> Task<Message> {
    match message {
        Message::Toggle => {
            return if d.window.is_some() {
                d.hide()
            } else {
                d.show()
            };
        }
        Message::Hide => return d.hide(),
        Message::Opened => {
            return Task::batch([
                iced::widget::operation::focus(SEARCH_ID),
                iced::widget::operation::scroll_to(
                    LIST_ID,
                    scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                ),
            ]);
        }
        Message::LookChanged => {
            d.look = Look::load();
            d.tiles = tiles_for(&d.apps);
        }
        Message::AppsLoaded(apps) => {
            if apps != d.apps {
                d.tiles = tiles_for(&apps);
                d.apps = apps;
            }
        }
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
                return d.hide();
            }
        }
        Message::Close | Message::Launched => return d.hide(),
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
    let radius = (look.radius - 4.0).clamp(0.0, 10.0);
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let alpha = if highlighted {
            0.13
        } else if hovered {
            0.06
        } else {
            0.0
        };
        button::Style {
            background: (alpha > 0.0).then_some(Background::Color(Color {
                a: alpha,
                ..look.ink
            })),
            text_color: look.text,
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

fn view(d: &Drawer, _window: iced::window::Id) -> Element<'_, Message> {
    let look = d.look;
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };
    let mut list = Column::new().padding(LIST_PAD);
    let lines = d.lines();
    for line in &lines {
        let Line::App(i, p) = *line;
        let app = &d.apps[i];
        let highlighted = p == d.selected;
        let tile: Element<'_, Message> = match d.tiles.get(&i) {
            Some(h) => image(h.clone())
                .width(TILE_PX as f32)
                .height(TILE_PX as f32)
                .into(),
            None => Space::new().width(TILE_PX as f32).into(),
        };
        let side = if d.rtl {
            Alignment::End
        } else {
            Alignment::Start
        };
        let name = text(app.name.clone()).size(14).color(look.text);
        let mut parts: Vec<Element<'_, Message>> = vec![tile, name.into()];
        if d.rtl {
            parts.reverse();
        }
        let content = iced::widget::Row::with_children(parts)
            .spacing(14)
            .align_y(Alignment::Center);
        // Centred vertically in the row.
        let content = container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(side)
            .align_y(Alignment::Center);
        list = list.push(
            mouse_area(
                button(content)
                    .width(Length::Fill)
                    .height(ROW_H)
                    .padding(iced::Padding::from([0, 12]))
                    .style(row_style(look, highlighted))
                    .on_press(Message::Open(p)),
            )
            .on_enter(Message::Hover(p))
            .on_right_press(Message::Context(p)),
        );
    }
    if lines.is_empty() {
        list = list.push(
            container(
                text(tf("No apps match \u{201c}{v1}\u{201d}", &[("v1", &(d.query.trim()))]))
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
    let input = text_input(t("Search apps"), &d.query)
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
    // A filled search field, like the example picture, wrapped in the
    // drawer outline's colour (your request).
    let field = container(
        iced::widget::Row::with_children(search_parts)
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .height(44)
    .width(Length::Fill)
    .padding(iced::Padding::from([0, 14]))
    .align_y(Alignment::Center)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(Color {
            a: 0.06,
            ..look.ink
        })),
        // The theme's line colour and roundness (D94, your choice).
        border: Border {
            color: look.line,
            width: 1.0,
            radius: (look.radius - 4.0).max(0.0).into(),
        },
        ..container::Style::default()
    });
    let search = container(field)
        .height(SEARCH_H)
        .padding(iced::Padding::from([0, 12]))
        .align_y(Alignment::Center);
    // The line above the search area, in the drawer outline's colour.
    let divider = container(Space::new())
        .height(1)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(crate::style::strong_line(look))),
            ..container::Style::default()
        });

    let body = column![
        // The accent glow along the top edge (the visual pass, D29).
        container(look.glow_edge()).padding([0.0, look.radius + 2.0]),
        meridian_shell::style::scroll(look, list)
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
                background: Some(look.depth()),
                border: Border {
                    color: look.line,
                    width: 1.0,
                    radius: (look.radius - 1.0).max(0.0).into(),
                },
                ..container::Style::default()
            }),
    )
    .padding(1)
    .width(WIDTH)
    .height(HEIGHT)
    // The card's edge: the theme's (stronger) line colour and its
    // roundness, not the accent (D94, your choice).
    .style(move |_: &Theme| container::Style {
        border: Border {
            color: crate::style::strong_line(look),
            width: 1.0,
            radius: look.radius.into(),
        },
        ..container::Style::default()
    });

    // The panel is the drawer's own size; the compositor dims the screen
    // behind it and closes it on a click beside it (D89).
    let centred = container(mouse_area(card).on_press(Message::Nothing))
        .width(Length::Fill)
        .height(Length::Fill);
    let mut layers = stack![centred];
    if let Some((app, at)) = d.menu {
        let mut items = column![container(
            text(t("Open on desktop"))
                .size(12)
                .font(bold)
                .color(look.text_2)
        )
        .padding(iced::Padding::from([6, 12]))]
        .width(180);
        for desktop in 1..=d.desktops {
            items = items.push(
                button(text(tf("Desktop {desktop}", &[("desktop", &desktop)])).size(13))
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
            .push(pin(mouse_area(menu).on_press(Message::Nothing)).position(menu_spot(at, d.desktops)));
    }
    mouse_area(layers).on_move(Message::Cursor).into()
}

/// Where the "Open on desktop" menu goes: at the pointer, moved in so it
/// fits inside the drawer (the panel is only the drawer's size, D89).
fn menu_spot(at: Point, desktops: u8) -> Point {
    let (w, h) = (MENU_W, MENU_TOP + MENU_ROW * f32::from(desktops.max(1)));
    Point::new(
        at.x.min(WIDTH - w - 4.0).max(4.0),
        at.y.min(HEIGHT - h - 4.0).max(4.0),
    )
}

/// The menu's width, its heading and its rows' heights (about).
const MENU_W: f32 = 180.0;
const MENU_TOP: f32 = 38.0;
const MENU_ROW: f32 = 30.0;

/// The compositor's signals: SIGUSR1 shows or hides, SIGUSR2 hides.
fn signals() -> impl futures_util::Stream<Item = Message> {
    iced::stream::channel(4, async |mut out| {
        use futures_util::SinkExt;
        use tokio::signal::unix::{signal, SignalKind};
        let (Ok(mut toggle), Ok(mut hide)) = (
            signal(SignalKind::user_defined1()),
            signal(SignalKind::user_defined2()),
        ) else {
            return;
        };
        loop {
            let message = tokio::select! {
                _ = toggle.recv() => Message::Toggle,
                _ = hide.recv() => Message::Hide,
            };
            if out.send(message).await.is_err() {
                return;
            }
        }
    })
}

fn subscription(_: &Drawer) -> Subscription<Message> {
    Subscription::batch([
        keys(),
        Subscription::run(signals),
        Subscription::run(crate::style::appearance_changes).map(|()| Message::LookChanged),
    ])
}

fn keys() -> Subscription<Message> {
    iced::event::listen_with(|event, _status, _window| {
        use iced::keyboard::{key::Named, Event, Key};
        match event {
            iced::Event::Window(iced::window::Event::Opened { .. }) => Some(Message::Opened),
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

/// `show`: show the drawer right away (the compositor started it because
/// Super was tapped); otherwise it starts hidden, ready for later.
pub fn run(show: bool) -> anyhow::Result<()> {
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    let apps = crate::apps::load();
    iced_layershell::daemon(
        move || {
            let mut drawer = Drawer {
                look,
                rtl,
                tiles: tiles_for(&apps),
                apps: apps.clone(),
                query: String::new(),
                selected: 0,
                menu: None,
                cursor: Point::ORIGIN,
                desktops: 3,
                scroll_y: 0.0,
                list_h: HEIGHT - SEARCH_H - 1.0,
                window: None,
            };
            let task = if show { drawer.show() } else { Task::none() };
            (drawer, task)
        },
        || "meridian-drawer".to_owned(),
        update,
        view,
    )
    .style(|_: &Drawer, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Drawer, _| Theme::Dark)
    .subscription(subscription)
    .settings(Settings {
        layer_settings: LayerShellSettings {
            // Nothing on screen until asked: the panel is made when shown.
            start_mode: StartMode::Background,
            ..LayerShellSettings::default()
        },
        default_font: crate::style::font(),
        ..Settings::default()
    })
    .run()
    .map_err(|e| anyhow::anyhow!("drawer: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_stays_inside_the_drawer() {
        // Near the bottom right corner: moved in.
        let p = menu_spot(Point::new(570.0, 370.0), 3);
        assert!(p.x + MENU_W <= WIDTH && p.y + MENU_TOP + 3.0 * MENU_ROW <= HEIGHT);
        // In the middle: left where the pointer is.
        assert_eq!(menu_spot(Point::new(100.0, 80.0), 3), Point::new(100.0, 80.0));
    }
}
