//! The status panel (D84, your request): network, sound and battery in one
//! panel, opened by the one top bar button that shows their three icons.
//!
//! The main page follows your picture (D102): the charge pill and four
//! round buttons (Settings, Lock, Restart, Shut down); the volume,
//! microphone and screen brightness in cards; four tiles (Wi-Fi,
//! Bluetooth, Airplane, Do Not Disturb); and the power mode as a
//! three-part switch. The longer lists open on their own page inside the
//! panel: a tile's name, the arrow by the volume, or the charge pill opens
//! it, and the back arrow (or Escape) returns. A tile's round icon turns
//! it on or off.
//!
//! The parts themselves live in wifi_panel.rs, sound_panel.rs and
//! battery_panel.rs.

use iced::widget::{button, column, container, image, row, slider, text, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};

use crate::battery_panel::{self, BatteryPanel};
use crate::panel;
use crate::sound_panel::{self, Sound};
use crate::status::brightness::{self, Backlight};
use crate::style::Look;
use crate::symbols::{self, Symbol};
use crate::wifi_panel::{self, TileState, WifiPanel};
use meridian_config::words::t;

const W: f32 = 360.0;

/// Which page the panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Main,
    Wifi,
    Bluetooth,
    Sound,
    Battery,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Main => "",
            Page::Wifi => t("Wi-Fi"),
            Page::Bluetooth => t("Bluetooth"),
            Page::Sound => t("Sound"),
            Page::Battery => t("Battery"),
        }
    }
}

pub(crate) struct StatusPanel {
    look: Look,
    click_x: f32,
    screen_w: f32,
    page: Page,
    wifi: WifiPanel,
    sound: Sound,
    battery: BatteryPanel,
    /// The screen that can be dimmed (laptops), and the level while the
    /// slider is moved.
    backlight: Option<Backlight>,
    bright: Option<f32>,
    /// Messages' Do not disturb: `None` while unknown or with no chat.
    dnd: Option<bool>,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Wifi(wifi_panel::Message),
    Sound(sound_panel::Message),
    Battery(battery_panel::Message),
    Show(Page),
    Bright(f32),
    BrightDone,
    /// Do not disturb as read from Messages (or after the tile changed it).
    Dnd(Option<bool>),
    DndToggle,
    /// Escape: back to the main page, or close from there.
    Escape,
    Resized(iced::Size),
    Close,
    Nothing,
}

pub(crate) fn update(p: &mut StatusPanel, message: Message) -> Task<Message> {
    match message {
        Message::Wifi(m) => return wifi_panel::update(&mut p.wifi, m).map(Message::Wifi),
        Message::Sound(m) => return sound_panel::update(&mut p.sound, m).map(Message::Sound),
        Message::Battery(m) => {
            // Choosing a power mode goes back to the main page.
            if matches!(m, battery_panel::Message::Mode(_)) {
                p.page = Page::Main;
            }
            // A power choice (Lock, Restart...) closes the panel.
            let done = matches!(m, battery_panel::Message::Power(_));
            let task = battery_panel::update(&mut p.battery, m).map(Message::Battery);
            return if done {
                Task::batch([task, Task::done(Message::Close)])
            } else {
                task
            };
        }
        Message::Show(page) => p.page = page,
        Message::Bright(v) => {
            p.bright = Some(v);
            if let Some(b) = &p.backlight {
                let level = brightness::level_for(b, v);
                return Task::perform(brightness::set(b.name.clone(), level), |r| {
                    if let Err(e) = r {
                        tracing::warn!("brightness: {e}");
                    }
                    Message::Nothing
                });
            }
        }
        Message::BrightDone => {
            p.backlight = brightness::find();
            p.bright = None;
        }
        Message::Dnd(on) => p.dnd = on,
        Message::DndToggle => {
            if let Some(on) = p.dnd {
                return Task::perform(set_dnd(!on), Message::Dnd);
            }
        }
        Message::Escape if p.page != Page::Main => p.page = Page::Main,
        Message::Escape => return Task::done(Message::Close),
        Message::Resized(size) if size.width > 100.0 => p.screen_w = size.width,
        _ => {}
    }
    Task::none()
}

/// A small round button with a chevron: opens a page, or goes back.
fn arrow<'a>(look: Look, symbol: Symbol, press: Message) -> Element<'a, Message> {
    button(
        image(symbols::handle(symbol, 16, crate::style::rgb(look.text)))
            .width(16)
            .height(16),
    )
    .padding(5)
    .style(move |_, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(look.surface_3)),
        border: Border {
            radius: ((look.radius - 6.0).clamp(0.0, 6.0)).into(),
            ..Border::default()
        },
        ..button::Style::default()
    })
    .on_press(press)
    .into()
}

/// Height of a tile (Wi-Fi, Bluetooth, Airplane, Do Not Disturb).
const TILE_H: f32 = 58.0;
/// Size of a tile's round icon.
const ICON_CIRCLE: f32 = 32.0;

/// Inner corner rounding that follows the theme (square when corners are 0).
fn inner_radius(look: Look) -> f32 {
    (look.radius - 2.0).clamp(0.0, 12.0)
}

/// Pill corner rounding that stays sharp when the theme uses square corners.
fn pill_radius(look: Look, max: f32) -> f32 {
    if look.radius <= 1.0 {
        0.0
    } else {
        (look.radius + 4.0).min(max)
    }
}

/// A rounded card: the slider rows sit in these.
fn card<'a>(look: Look, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let radius = inner_radius(look);
    container(content)
        .width(Length::Fill)
        .padding(iced::Padding::from([6, 12]))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface_2)),
            border: Border {
                color: look.line,
                width: 1.0,
                radius: radius.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// The charge pill: "Plugged in · 100%". It opens the Battery page.
fn charge_pill(p: &StatusPanel) -> Option<Element<'_, Message>> {
    let look = p.look;
    let (symbol, words) = battery_panel::charge_line(&p.battery)?;
    let content = row![
        image(symbols::handle(symbol, 16, crate::style::rgb(look.text)))
            .width(16)
            .height(16),
        text(words).size(13).color(look.text),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    Some(
        button(content)
            .padding(iced::Padding::from([6, 12]))
            .style(move |_, status| button::Style {
                background: Some(Background::Color(
                    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        look.surface_3
                    } else {
                        look.surface_2
                    },
                )),
                text_color: look.text,
                border: Border {
                    color: look.line,
                    width: 1.0,
                    radius: pill_radius(look, 16.0).into(),
                },
                ..button::Style::default()
            })
            .on_press(Message::Show(Page::Battery))
            .into(),
    )
}

/// The screen brightness row: a sun, the slider and the percentage.
/// `None` when the screen can't be dimmed.
fn brightness_row(p: &StatusPanel) -> Option<Element<'_, Message>> {
    let look = p.look;
    let b = p.backlight.as_ref()?;
    let v = p.bright.unwrap_or_else(|| b.fraction());
    Some(
        row![
            container(
                image(symbols::handle(Symbol::Sun, 20, crate::style::rgb(look.text)))
                    .width(20)
                    .height(20)
            )
            .padding(4),
            slider(0.0..=1.0, v, Message::Bright)
                .step(0.01_f32)
                .on_release(Message::BrightDone)
                .style(sound_panel::slider_style(look)),
            container(
                text(format!("{}%", (v * 100.0).round() as u32))
                    .size(12)
                    .color(look.text_2)
            )
            .width(40)
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into(),
    )
}

/// One tile: the round icon turns it on or off; the name and its state
/// open its list (Wi-Fi, Bluetooth), or also turn it on or off.
fn tile<'a>(
    look: Look,
    symbol: Symbol,
    name: &'a str,
    state: TileState,
    toggle: Message,
    open: Option<Message>,
) -> Element<'a, Message> {
    let (on, enabled) = (state.on, state.present);
    let icon_colour = if on { look.on_accent } else { look.text };
    let circle = button(
        container(
            image(symbols::handle(symbol, 18, crate::style::rgb(icon_colour)))
                .width(18)
                .height(18),
        )
        .center(Length::Fill),
    )
    .width(ICON_CIRCLE)
    .height(ICON_CIRCLE)
    .padding(0)
    .style(move |_, status| button::Style {
        background: Some(Background::Color(if on {
            look.accent
        } else if enabled && status == button::Status::Hovered {
            look.surface
        } else {
            look.surface_3
        })),
        border: Border {
            radius: (ICON_CIRCLE / 2.0).into(),
            ..Border::default()
        },
        ..button::Style::default()
    })
    .on_press_maybe(enabled.then(|| toggle.clone()));
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::DEFAULT
    };
    let words = button(
        column![
            text(name).size(13).font(bold).color(look.text),
            text(crate::desktop_menu::one_line(&state.state, 18))
                .size(12)
                .color(look.text_2),
        ]
        .spacing(1),
    )
    .width(Length::Fill)
    .padding(0)
    .style(|_, _| button::Style::default())
    .on_press_maybe(enabled.then(|| open.unwrap_or(toggle)));
    container(
        row![circle, words]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(TILE_H)
    .padding(iced::Padding::from([0, 10]))
    .center_y(TILE_H)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(if on {
            Color { a: 0.14, ..look.accent }
        } else {
            look.surface_2
        })),
        border: Border {
            color: if on { look.accent } else { look.line },
            width: 1.0,
            radius: inner_radius(look).into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// POWER MODE and the chosen mode's name above a three-part switch:
/// Saver, Balanced, Performance (those the computer offers).
fn power_mode(p: &StatusPanel) -> Option<Element<'_, Message>> {
    let look = p.look;
    let (modes, active) = battery_panel::mode_switch(&p.battery)?;
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::DEFAULT
    };
    let active_name = battery_panel::active_mode(&p.battery).unwrap_or_default();
    let heading = row![
        text(t("Power mode").to_uppercase())
            .size(11)
            .font(bold)
            .color(look.text_2),
        Space::new().width(Length::Fill),
        text(active_name.to_uppercase())
            .size(11)
            .font(bold)
            .color(look.text_2),
    ];
    let segments = Row::with_children(modes.into_iter().map(|(id, name)| {
        let on = id == active;
        button(container(text(name).size(13)).center_x(Length::Fill))
            .width(Length::Fill)
            .padding(iced::Padding::from([7, 6]))
            .style(move |_, status| button::Style {
                background: if on {
                    Some(Background::Color(look.accent))
                } else {
                    matches!(status, button::Status::Hovered)
                        .then_some(Background::Color(look.surface_3))
                },
                text_color: if on { look.on_accent } else { look.text },
                border: Border {
                    radius: pill_radius(look, 16.0).into(),
                    ..Border::default()
                },
                ..button::Style::default()
            })
            .on_press(Message::Battery(battery_panel::Message::Mode(id.to_string())))
            .into()
    }))
    .spacing(4);
    let switch = container(segments)
        .width(Length::Fill)
        .padding(4)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface_2)),
            border: Border {
                color: look.line,
                width: 1.0,
                radius: pill_radius(look, 20.0).into(),
            },
            ..container::Style::default()
        });
    Some(column![heading, switch].spacing(8).into())
}

/// Do not disturb as a tile's state.
fn dnd_state(dnd: Option<bool>) -> TileState {
    match dnd {
        Some(on) => TileState {
            on,
            present: true,
            state: if on { t("On").into() } else { t("Off").into() },
        },
        None => TileState {
            on: false,
            present: false,
            state: t("Not set up").into(),
        },
    }
}

fn main_page(p: &StatusPanel) -> Element<'_, Message> {
    let look = p.look;
    let mut col = Column::new().spacing(10);
    // The charge on the left (it opens the Battery page), the round
    // buttons on the right.
    col = col.push(
        row![
            charge_pill(p).unwrap_or_else(|| Space::new().into()),
            Space::new().width(Length::Fill),
            battery_panel::power_circles(&p.battery).map(Message::Battery)
        ]
        .align_y(Alignment::Center),
    );
    // The volume, with the arrow to the Sound page (outputs, inputs).
    col = col.push(card(
        look,
        row![
            container(sound_panel::volume_row(&p.sound).map(Message::Sound)).width(Length::Fill),
            arrow(look, Symbol::Chevron, Message::Show(Page::Sound))
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    ));
    if let Some(mic) = sound_panel::mic_row(&p.sound, false) {
        col = col.push(card(look, mic.map(Message::Sound)));
    }
    if let Some(bright) = brightness_row(p) {
        col = col.push(card(look, bright));
    }
    // The four tiles, two by two.
    let wifi = tile(
        look,
        Symbol::Wifi(3),
        t("Wi-Fi"),
        p.wifi.wifi(),
        Message::Wifi(wifi_panel::Message::WifiTile),
        Some(Message::Show(Page::Wifi)),
    );
    let bluetooth = tile(
        look,
        Symbol::Bluetooth,
        t("Bluetooth"),
        p.wifi.bluetooth(),
        Message::Wifi(wifi_panel::Message::BtTile),
        Some(Message::Show(Page::Bluetooth)),
    );
    let airplane = tile(
        look,
        Symbol::Airplane,
        t("Airplane"),
        p.wifi.airplane(),
        Message::Wifi(wifi_panel::Message::AirplaneTile),
        None,
    );
    let dnd = tile(
        look,
        Symbol::Moon,
        t("Do Not Disturb"),
        dnd_state(p.dnd),
        Message::DndToggle,
        None,
    );
    col = col.push(
        column![
            row![wifi, bluetooth].spacing(8),
            row![airplane, dnd].spacing(8)
        ]
        .spacing(8),
    );
    if let Some(problem) = wifi_panel::problem(&p.wifi) {
        col = col.push(problem.map(Message::Wifi));
    }
    if let Some(mode) = power_mode(p) {
        col = col.push(Space::new().height(2)).push(mode);
    }
    // Without a battery there is no Battery page: the busiest apps show
    // here, as before.
    if !p.battery.has_battery() {
        if let Some(busy) = battery_panel::busy(&p.battery) {
            col = col.push(busy.map(Message::Battery));
        }
    }
    col.into()
}

/// Reads Messages' Do not disturb (`None` with no chat on this computer).
async fn read_dnd() -> Option<bool> {
    tokio::task::spawn_blocking(|| {
        use meridian_messages::{MessageSource, Presence};
        let s = meridian_shell::home_source::HomeSource::open_mine()?;
        Some(s.presence(&s.me().id) == Presence::DoNotDisturb)
    })
    .await
    .ok()
    .flatten()
}

/// Turns Messages' Do not disturb on or off (the same status as in
/// Messages, D77), then reads it back.
async fn set_dnd(on: bool) -> Option<bool> {
    tokio::task::spawn_blocking(move || {
        use meridian_messages::{MessageSource, Presence};
        let mut s = meridian_shell::home_source::HomeSource::open_mine()?;
        s.set_presence(if on {
            Presence::DoNotDisturb
        } else {
            Presence::Active
        });
        Some(s.presence(&s.me().id) == Presence::DoNotDisturb)
    })
    .await
    .ok()
    .flatten()
}

/// A list page: the back arrow and the page's name at the top.
fn list_page<'a>(
    p: &'a StatusPanel,
    extra: Option<Element<'a, Message>>,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    let look = p.look;
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::DEFAULT
    };
    let mut top = row![
        arrow(look, Symbol::ChevronLeft, Message::Show(Page::Main)),
        text(p.page.title()).size(15).font(bold).color(look.text),
        Space::new().width(Length::Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if let Some(extra) = extra {
        top = top.push(extra);
    }
    let mut col = Column::new().spacing(12).push(top);
    if matches!(p.page, Page::Wifi | Page::Bluetooth) {
        if let Some(problem) = wifi_panel::problem(&p.wifi) {
            col = col.push(problem.map(Message::Wifi));
        }
    }
    col.push(body).into()
}

pub(crate) fn view(p: &StatusPanel) -> Element<'_, Message> {
    let look = p.look;
    let scan = || Some(wifi_panel::scan_button(&p.wifi).map(Message::Wifi));
    let content = match p.page {
        Page::Main => main_page(p),
        Page::Wifi => list_page(p, scan(), wifi_panel::networks(&p.wifi).map(Message::Wifi)),
        Page::Bluetooth => list_page(p, scan(), wifi_panel::devices(&p.wifi).map(Message::Wifi)),
        Page::Sound => list_page(p, None, sound_panel::details(&p.sound).map(Message::Sound)),
        Page::Battery => list_page(
            p,
            None,
            battery_panel::details(&p.battery).map(Message::Battery),
        ),
    };
    let x = panel::left(p.click_x, W, p.screen_w);
    panel::layer(
        look,
        panel::frame(look, content, W),
        x,
        Message::Close,
        Message::Nothing,
    )
}

pub(crate) fn subscription(p: &StatusPanel) -> Subscription<Message> {
    let keys = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(Message::Escape),
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(Message::Resized(size)),
        _ => None,
    });
    Subscription::batch([
        keys,
        wifi_panel::subscription(&p.wifi).map(Message::Wifi),
        // The microphone is listened to only while its meter shows.
        sound_panel::subscription(p.page == Page::Sound).map(Message::Sound),
        battery_panel::subscription().map(Message::Battery),
    ])
}

/// The panel's layer name (the compositor animates it by this name).
pub(crate) const NAMESPACE: &str = "meridian-status-panel";

/// Opens the panel under `click_x`.
pub(crate) fn open(click_x: f32) -> (StatusPanel, Task<Message>) {
    let look = Look::load();
    let (wifi, w) = wifi_panel::new(look);
    let (sound, s) = sound_panel::new(look);
    let (battery, b) = battery_panel::new(look);
    (
        StatusPanel {
            look,
            click_x,
            screen_w: 1280.0,
            page: Page::Main,
            wifi,
            sound,
            battery,
            backlight: brightness::find(),
            bright: None,
            dnd: None,
        },
        Task::batch([
            w.map(Message::Wifi),
            s.map(Message::Sound),
            b.map(Message::Battery),
            Task::perform(read_dnd(), Message::Dnd),
        ]),
    )
}
