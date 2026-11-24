//! The desktop right-click menu, the clipboard list (Ctrl+Alt+V) and the
//! Send to desktop menu (blueprint 4.6, 4.8 and 4.5; decision D23).
//!
//! The compositor starts one of these at the pointer; it closes after a
//! choice, on Escape, or on a click anywhere else. All three share the menu
//! style: 8 px radius, a border tinted toward the accent, and the
//! highlighted row with a stronger background and a 2 px accent bar.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use iced::widget::{
    button, column, container, image, mouse_area, pin, row, stack, text, Column, Space,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Point, Size, Subscription, Task,
    Theme,
};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;

use crate::desktops::{self, MenuState};
use crate::style::Look;
use crate::symbols::{self, Symbol};

const MENU_W: f32 = 230.0;
const SUB_W: f32 = 320.0;
const ROW_H: f32 = 32.0;
const EDIT_ROW_H: f32 = 40.0;
const CLIP_ROW_H: f32 = 46.0;
/// Characters of a copied text shown on its line.
const CLIP_CHARS: usize = 38;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Right-click on the desktop.
    Desktop,
    /// Ctrl+Alt+V: the clipboard list alone.
    Clipboard,
    /// The Send to desktop button of a window.
    Send { window: u64 },
}

/// One line of the main menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    /// Opens the All apps drawer.
    Applications,
    /// Opens Nexus (Milestone 11; before it existed it was greyed out,
    /// your answer of 2026-11-18).
    Nexus,
    /// The Cut / Copy / Paste row.
    Edit,
    ShowDesktop,
    Arrange,
    /// Starts the screenshot tool (Milestone 9).
    Screenshot,
    Clipboard,
    Desktop(u8),
}

const EDITS: [(&str, Symbol, &str); 3] = [
    ("cut", Symbol::Cut, "Cut"),
    ("copy", Symbol::Copy, "Copy"),
    ("paste", Symbol::Paste, "Paste"),
];

/// One line for the menu: line breaks become spaces, long text ends in "…".
pub fn one_line(text: &str, max_chars: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max_chars {
        return flat;
    }
    let mut cut: String = flat.chars().take(max_chars.saturating_sub(1)).collect();
    cut = cut.trim_end().to_string();
    cut.push('…');
    cut
}

/// Where a menu of `size` goes when opened at `at` on a screen of
/// `screen`: at the pointer, moved back inside the screen if needed
/// (mirrored for right-to-left: the menu's right edge at the pointer).
pub fn place(at: Point, size: Size, screen: Size, rtl: bool) -> Point {
    let x = if rtl { at.x - size.width } else { at.x };
    Point::new(
        x.min(screen.width - size.width - 4.0).max(4.0),
        at.y.min(screen.height - size.height - 4.0).max(4.0),
    )
}

struct Menu {
    look: Look,
    rtl: bool,
    mode: Mode,
    at: Point,
    screen: Size,
    state: Option<MenuState>,
    highlighted: usize,
    /// Which of Cut / Copy / Paste is highlighted on the Edit row.
    edit_col: usize,
    sub_open: bool,
    sub_highlighted: usize,
    /// "Copied again, ready to paste" is showing.
    confirmed: bool,
    icons: RefCell<HashMap<(Symbol, bool), image::Handle>>,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Loaded(MenuState),
    Hover(usize),
    Pick(usize),
    EditHover(usize),
    Edit(usize),
    SubHover(usize),
    Recopy(usize),
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
    Close,
    Resized(Size),
    Done,
    Nothing,
}

impl Menu {
    fn items(&self) -> Vec<Item> {
        let Some(state) = &self.state else {
            return Vec::new();
        };
        match self.mode {
            // Blueprint 4.6, with your order of 2026-11-18: Applications,
            // then Nexus.
            Mode::Desktop => vec![
                Item::Applications,
                Item::Nexus,
                Item::Edit,
                Item::ShowDesktop,
                Item::Arrange,
                Item::Screenshot,
                Item::Clipboard,
            ],
            Mode::Clipboard => Vec::new(),
            Mode::Send { .. } => (1..=state.count)
                .filter(|d| *d != state.current)
                .map(Item::Desktop)
                .collect(),
        }
    }

    fn clips(&self) -> &[(String, String)] {
        self.state.as_ref().map_or(&[], |s| s.clipboard.as_slice())
    }

    fn icon(&self, symbol: Symbol, enabled: bool) -> Element<'_, Message> {
        let look = self.look;
        let handle = self
            .icons
            .borrow_mut()
            .entry((symbol, enabled))
            .or_insert_with(|| {
                let c = if enabled { look.text } else { look.text_2 };
                let rgb = (
                    (c.r * 255.0) as u8,
                    (c.g * 255.0) as u8,
                    (c.b * 255.0) as u8,
                );
                symbols::handle(symbol, 18, rgb)
            })
            .clone();
        image(handle).width(18).height(18).into()
    }

    fn label(&self, item: Item) -> String {
        let shown = self.state.as_ref().is_some_and(|s| s.desktop_shown);
        match item {
            Item::Applications => "Applications".into(),
            Item::Nexus => "Nexus".into(),
            Item::Edit => String::new(),
            Item::ShowDesktop if shown => "Show windows".into(),
            Item::ShowDesktop => "Show desktop".into(),
            Item::Arrange => "Arrange windows".into(),
            Item::Screenshot => "Take a screenshot".into(),
            Item::Clipboard => "Clipboard".into(),
            Item::Desktop(d) => format!("Desktop {d}"),
        }
    }

    /// Greyed-out items do nothing: Cut / Copy / Paste with no window
    /// open, Clipboard with nothing copied yet.
    fn enabled(&self, item: Item) -> bool {
        match item {
            Item::Edit => self.has_windows(),
            Item::Clipboard => !self.clips().is_empty(),
            _ => true,
        }
    }

    /// The small symbol on the leading side of an item.
    fn symbol(item: Item) -> Option<Symbol> {
        match item {
            Item::Applications => Some(Symbol::Apps),
            Item::Nexus => Some(Symbol::Folder),
            Item::ShowDesktop => Some(Symbol::Screen),
            Item::Arrange => Some(Symbol::Arrange),
            Item::Screenshot => Some(Symbol::Camera),
            Item::Clipboard => Some(Symbol::History),
            Item::Edit | Item::Desktop(_) => None,
        }
    }

    /// Symbol and label side by side (mirrored for right-to-left).
    fn icon_label(&self, item: Item) -> Element<'_, Message> {
        let enabled = self.enabled(item);
        let label: Element<'_, Message> = text(self.label(item)).size(13).into();
        let Some(symbol) = Self::symbol(item) else {
            return label;
        };
        let icon = self.icon(symbol, enabled);
        if self.rtl {
            row![label, icon]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
        } else {
            row![icon, label]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
        }
    }

    fn has_windows(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.has_windows)
    }

    fn main_size(&self) -> Size {
        let rows: f32 = self
            .items()
            .iter()
            .map(|i| if *i == Item::Edit { EDIT_ROW_H } else { ROW_H })
            .sum();
        let title = if matches!(self.mode, Mode::Send { .. }) {
            30.0
        } else {
            0.0
        };
        // Two dividers: below Nexus and below the Cut / Copy / Paste row.
        let divider = if self.mode == Mode::Desktop {
            18.0
        } else {
            0.0
        };
        Size::new(MENU_W, rows + title + divider + 10.0)
    }

    fn sub_size(&self) -> Size {
        let rows = self.clips().len().max(1) as f32;
        let title = if self.mode == Mode::Clipboard {
            30.0
        } else {
            0.0
        };
        Size::new(SUB_W, rows * CLIP_ROW_H + title + 10.0)
    }

    fn act(&mut self, item: Item) -> Task<Message> {
        if !self.enabled(item) {
            return Task::none();
        }
        match item {
            // Nexus opens on this desktop (Milestone 11).
            Item::Nexus => {
                Task::perform(desktops::launch(vec!["meridian-nexus".into()], 0), |()| {
                    Message::Done
                })
            }
            Item::Applications => Task::perform(desktops::call("ShowApps", ()), |()| Message::Done),
            Item::Edit => self.edit(self.edit_col),
            Item::ShowDesktop => {
                Task::perform(desktops::call("ToggleShowDesktop", ()), |()| Message::Done)
            }
            Item::Arrange => {
                Task::perform(desktops::call("ArrangeWindows", ()), |()| Message::Done)
            }
            Item::Screenshot => {
                // The tool waits for this menu to be gone before it
                // freezes the screen.
                if let Err(err) = std::process::Command::new("/proc/self/exe")
                    .args(["screenshot", "--after-menu"])
                    .spawn()
                {
                    tracing::warn!("screenshot: {err}");
                }
                iced::exit()
            }
            Item::Clipboard => {
                self.sub_open = true;
                self.sub_highlighted = 0;
                Task::none()
            }
            Item::Desktop(d) => match self.mode {
                Mode::Send { window } => {
                    Task::perform(desktops::call("SendWindow", (window, d)), |()| {
                        Message::Done
                    })
                }
                _ => Task::none(),
            },
        }
    }

    fn edit(&self, col: usize) -> Task<Message> {
        if !self.has_windows() {
            return Task::none();
        }
        let action = EDITS.get(col).map_or("copy", |e| e.0);
        // Close first: the compositor waits a moment, then gives the window
        // its keyboard back and presses the keys.
        Task::perform(desktops::call("Edit", (action.to_string(),)), |()| {
            Message::Done
        })
    }

    fn recopy(&mut self, index: usize) -> Task<Message> {
        if index >= self.clips().len() {
            return Task::none();
        }
        self.confirmed = true;
        Task::batch([
            Task::perform(desktops::call("Recopy", (index as u32,)), |()| {
                Message::Nothing
            }),
            Task::perform(tokio::time::sleep(Duration::from_millis(1100)), |()| {
                Message::Done
            }),
        ])
    }

    fn sub_active(&self) -> bool {
        self.mode == Mode::Clipboard || self.sub_open
    }
}

fn update(m: &mut Menu, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(state) => {
            m.state = Some(state);
        }
        Message::Hover(i) => {
            m.highlighted = i;
            // Pointing at Clipboard opens its submenu; at anything else
            // closes it.
            m.sub_open = m.items().get(i) == Some(&Item::Clipboard) && m.enabled(Item::Clipboard);
        }
        Message::Pick(i) => {
            if let Some(item) = m.items().get(i).copied() {
                return m.act(item);
            }
        }
        Message::EditHover(col) => {
            m.edit_col = col;
            m.highlighted = m.items().iter().position(|i| *i == Item::Edit).unwrap_or(0);
            m.sub_open = false;
        }
        Message::Edit(col) => return m.edit(col),
        Message::SubHover(i) => m.sub_highlighted = i,
        Message::Recopy(i) => return m.recopy(i),
        Message::Up => {
            if m.sub_active() {
                m.sub_highlighted = m.sub_highlighted.saturating_sub(1);
            } else {
                m.highlighted = m.highlighted.saturating_sub(1);
            }
        }
        Message::Down => {
            if m.sub_active() {
                m.sub_highlighted = (m.sub_highlighted + 1).min(m.clips().len().saturating_sub(1));
            } else {
                m.highlighted = (m.highlighted + 1).min(m.items().len().saturating_sub(1));
            }
        }
        // Right and Left follow the reading direction.
        Message::Right | Message::Left => {
            let forward = matches!(message, Message::Right) != m.rtl;
            let current = m.items().get(m.highlighted).copied();
            match current {
                Some(Item::Edit) if !m.sub_open => {
                    m.edit_col = if forward {
                        (m.edit_col + 1).min(2)
                    } else {
                        m.edit_col.saturating_sub(1)
                    };
                }
                Some(Item::Clipboard) if forward && m.enabled(Item::Clipboard) => {
                    m.sub_open = true;
                    m.sub_highlighted = 0;
                }
                _ if !forward && m.mode == Mode::Desktop => m.sub_open = false,
                _ => {}
            }
        }
        Message::Enter => {
            if m.sub_active() {
                return m.recopy(m.sub_highlighted);
            }
            if let Some(item) = m.items().get(m.highlighted).copied() {
                return m.act(item);
            }
        }
        Message::Escape => {
            if m.sub_open && m.mode == Mode::Desktop {
                m.sub_open = false;
            } else {
                return iced::exit();
            }
        }
        Message::Close | Message::Done => return iced::exit(),
        Message::Resized(size) => m.screen = size,
        _ => {}
    }
    Task::none()
}

/// A row's look: highlighted rows get a stronger background and the 2 px
/// accent bar at their leading edge.
fn row_button<'a>(
    look: Look,
    rtl: bool,
    on: bool,
    enabled: bool,
    content: Element<'a, Message>,
    height: f32,
    press: Message,
) -> Element<'a, Message> {
    let bar = container(Space::new())
        .width(2)
        .height(18)
        .style(move |_: &Theme| container::Style {
            background: (on && enabled).then_some(Background::Color(look.accent)),
            ..container::Style::default()
        });
    // The content takes the row's whole width, so things in it can sit at
    // its far end (the Clipboard arrow).
    let content = container(content).width(Length::Fill).align_x(if rtl {
        Alignment::End
    } else {
        Alignment::Start
    });
    let inner = if rtl {
        row![content, bar]
    } else {
        row![bar, content]
    }
    .spacing(10)
    .align_y(Alignment::Center)
    .height(Length::Fill);
    let mut b = button(inner)
        .width(Length::Fill)
        .height(height)
        .padding(iced::Padding::from([0, 6]))
        .style(move |_, _| button::Style {
            background: (on && enabled).then_some(Background::Color(Color {
                a: 0.08,
                ..look.ink
            })),
            text_color: if enabled { look.text } else { look.text_2 },
            border: Border {
                radius: 5.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        });
    if enabled {
        b = b.on_press(press);
    }
    b.into()
}

fn panel<'a>(look: Look, content: Element<'a, Message>, width: f32) -> Element<'a, Message> {
    container(content)
        .width(width)
        .padding(5)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            border: Border {
                color: Color {
                    a: 0.45,
                    ..look.accent
                },
                width: 1.0,
                radius: look.radius.into(),
            },
            text_color: Some(look.text),
            ..container::Style::default()
        })
        .into()
}

fn title<'a>(look: Look, rtl: bool, label: &'a str) -> Element<'a, Message> {
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };
    container(text(label).size(12).font(bold).color(look.text_2))
        .height(30)
        .padding(iced::Padding::from([8, 12]))
        .width(Length::Fill)
        .align_x(if rtl {
            Alignment::End
        } else {
            Alignment::Start
        })
        .into()
}

fn main_menu(m: &Menu) -> Element<'_, Message> {
    let look = m.look;
    let mut list = Column::new();
    if let Mode::Send { .. } = m.mode {
        list = list.push(title(look, m.rtl, "Send to desktop"));
    }
    for (i, item) in m.items().into_iter().enumerate() {
        let on = i == m.highlighted;
        let element: Element<'_, Message> = match item {
            Item::Edit => {
                let enabled = m.has_windows();
                let mut buttons: Vec<Element<'_, Message>> = EDITS
                    .iter()
                    .enumerate()
                    .map(|(col, (_, symbol, _))| {
                        let lit = on && m.edit_col == col && enabled;
                        let mut b =
                            button(container(m.icon(*symbol, enabled)).center(Length::Fill))
                                .width(Length::Fill)
                                .height(EDIT_ROW_H - 6.0)
                                .style(move |_, status| button::Style {
                                    background: (lit
                                        || (enabled && status == button::Status::Hovered))
                                        .then_some(Background::Color(Color {
                                            a: 0.08,
                                            ..look.ink
                                        })),
                                    border: Border {
                                        radius: 5.0.into(),
                                        color: if lit { look.accent } else { Color::TRANSPARENT },
                                        width: if lit { 1.0 } else { 0.0 },
                                    },
                                    ..button::Style::default()
                                });
                        if enabled {
                            b = b.on_press(Message::Edit(col));
                        }
                        mouse_area(b).on_enter(Message::EditHover(col)).into()
                    })
                    .collect();
                if m.rtl {
                    buttons.reverse();
                }
                container(iced::widget::Row::with_children(buttons).spacing(6))
                    .height(EDIT_ROW_H)
                    .padding(iced::Padding::from([3, 4]))
                    .into()
            }
            Item::Clipboard => {
                let enabled = m.enabled(item);
                let chevron = if m.rtl {
                    m.icon(Symbol::ChevronLeft, enabled)
                } else {
                    m.icon(Symbol::Chevron, enabled)
                };
                let label = m.icon_label(item);
                let content: Element<'_, Message> = if m.rtl {
                    row![chevron, Space::new().width(Length::Fill), label]
                        .align_y(Alignment::Center)
                        .into()
                } else {
                    row![label, Space::new().width(Length::Fill), chevron]
                        .align_y(Alignment::Center)
                        .into()
                };
                let content = container(content).width(Length::Fill).into();
                mouse_area(row_button(
                    look,
                    m.rtl,
                    on || m.sub_open,
                    enabled,
                    content,
                    ROW_H,
                    Message::Pick(i),
                ))
                .on_enter(Message::Hover(i))
                .into()
            }
            _ => {
                let content = m.icon_label(item);
                mouse_area(row_button(
                    look,
                    m.rtl,
                    on,
                    m.enabled(item),
                    content,
                    ROW_H,
                    Message::Pick(i),
                ))
                .on_enter(Message::Hover(i))
                .into()
            }
        };
        list = list.push(element);
        // Dividers after the two "open" items (Applications and Nexus) and
        // after the Cut / Copy / Paste row (your request of 2026-11-18).
        if item == Item::Nexus || item == Item::Edit {
            list = list.push(
                container(container(Space::new()).height(1).width(Length::Fill).style(
                    move |_: &Theme| container::Style {
                        background: Some(Background::Color(look.line)),
                        ..container::Style::default()
                    },
                ))
                .padding(iced::Padding::from([4, 6])),
            );
        }
    }
    panel(look, list.into(), MENU_W)
}

fn clipboard_list(m: &Menu) -> Element<'_, Message> {
    let look = m.look;
    let mut list = Column::new();
    if m.mode == Mode::Clipboard {
        list = list.push(title(look, m.rtl, "Clipboard"));
    }
    if m.confirmed {
        list = list.push(
            container(
                text("Copied again, ready to paste")
                    .size(13)
                    .color(look.text),
            )
            .padding(14)
            .width(Length::Fill),
        );
    } else if m.clips().is_empty() {
        list = list.push(
            container(text("Nothing copied yet").size(13).color(look.text_2))
                .padding(14)
                .width(Length::Fill),
        );
    } else {
        for (i, (clip, source)) in m.clips().iter().enumerate() {
            let on = i == m.sub_highlighted;
            let align = if m.rtl {
                Alignment::End
            } else {
                Alignment::Start
            };
            let content: Element<'_, Message> = column![
                text(one_line(clip, CLIP_CHARS)).size(13).color(look.text),
                text(format!("from {source}")).size(11).color(look.text_2),
            ]
            .spacing(2)
            .align_x(align)
            .into();
            list = list.push(
                mouse_area(row_button(
                    look,
                    m.rtl,
                    on,
                    true,
                    content,
                    CLIP_ROW_H,
                    Message::Recopy(i),
                ))
                .on_enter(Message::SubHover(i)),
            );
        }
    }
    panel(look, list.into(), SUB_W)
}

fn view(m: &Menu) -> Element<'_, Message> {
    let catcher = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Message::Close)
    .on_right_press(Message::Close);
    let mut layers = stack![catcher];
    if m.state.is_none() {
        return layers.into();
    }
    if m.mode == Mode::Clipboard {
        let at = place(m.at, m.sub_size(), m.screen, m.rtl);
        layers =
            layers.push(pin(mouse_area(clipboard_list(m)).on_press(Message::Nothing)).position(at));
        return layers.into();
    }
    let main_at = place(m.at, m.main_size(), m.screen, m.rtl);
    layers =
        layers.push(pin(mouse_area(main_menu(m)).on_press(Message::Nothing)).position(main_at));
    if m.sub_open {
        // Beside the menu, level with the Clipboard row; on the other side
        // if there is no room.
        let sub = m.sub_size();
        let row_y = main_at.y + m.main_size().height - ROW_H - 5.0;
        let beside = if m.rtl {
            main_at.x - sub.width + 2.0
        } else {
            main_at.x + MENU_W - 2.0
        };
        let fits = beside >= 0.0 && beside + sub.width <= m.screen.width;
        let x = if fits {
            beside
        } else if m.rtl {
            main_at.x + MENU_W - 2.0
        } else {
            main_at.x - sub.width + 2.0
        };
        let y = row_y.min(m.screen.height - sub.height - 4.0).max(4.0);
        layers = layers.push(
            pin(mouse_area(clipboard_list(m)).on_press(Message::Nothing))
                .position(Point::new(x, y)),
        );
    }
    layers.into()
}

fn subscription(_: &Menu) -> Subscription<Message> {
    iced::event::listen_with(|event, _status, _window| {
        use iced::keyboard::{key::Named, Event, Key};
        match event {
            iced::Event::Keyboard(Event::KeyPressed {
                key: Key::Named(named),
                ..
            }) => match named {
                Named::ArrowUp => Some(Message::Up),
                Named::ArrowDown => Some(Message::Down),
                Named::ArrowLeft => Some(Message::Left),
                Named::ArrowRight => Some(Message::Right),
                Named::Enter => Some(Message::Enter),
                Named::Escape => Some(Message::Escape),
                _ => None,
            },
            // The first size comes with "opened", later ones with "resized".
            iced::Event::Window(
                iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
            ) => Some(Message::Resized(size)),
            _ => None,
        }
    })
}

pub fn run(mode: Mode, at: Point) -> anyhow::Result<()> {
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    iced_layershell::application(
        move || {
            (
                Menu {
                    look,
                    rtl,
                    mode,
                    at,
                    screen: Size::new(1280.0, 800.0),
                    state: None,
                    highlighted: 0,
                    edit_col: 1,
                    sub_open: false,
                    sub_highlighted: 0,
                    confirmed: false,
                    icons: RefCell::new(HashMap::new()),
                },
                Task::perform(desktops::menu_state(), Message::Loaded),
            )
        },
        || "meridian-desktop-menu".to_owned(),
        update,
        view,
    )
    .style(|_: &Menu, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Menu| Theme::Dark)
    .subscription(subscription)
    .settings(Settings {
        layer_settings: LayerShellSettings {
            // The whole screen, top bar included, so the pointer position
            // the compositor passes matches this surface's own.
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Overlay,
            exclusive_zone: -1,
            size: None,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            start_mode: StartMode::Active,
            ..LayerShellSettings::default()
        },
        default_font: crate::style::font(),
        ..Settings::default()
    })
    .run()
    .map_err(|e| anyhow::anyhow!("menu: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_for_the_menu() {
        assert_eq!(one_line("Hello\n  world", 40), "Hello world");
        assert_eq!(
            one_line("Bank reconciliation for March", 20),
            "Bank reconciliation…"
        );
        assert_eq!(one_line("short", 5), "short");
    }

    #[test]
    fn menus_stay_on_screen() {
        let screen = Size::new(1280.0, 800.0);
        let size = Size::new(230.0, 200.0);
        assert_eq!(
            place(Point::new(100.0, 100.0), size, screen, false),
            Point::new(100.0, 100.0)
        );
        // Near the bottom-right corner: pushed back inside.
        assert_eq!(
            place(Point::new(1270.0, 790.0), size, screen, false),
            Point::new(1046.0, 596.0)
        );
        // Right-to-left: the menu's right edge at the pointer.
        assert_eq!(
            place(Point::new(600.0, 100.0), size, screen, true),
            Point::new(370.0, 100.0)
        );
    }
}
