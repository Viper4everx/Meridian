//! The status panel (D84, your request): network, sound and battery in one
//! panel, opened by the one top bar button that shows their three icons.
//!
//! The main page is short: the charge and the power buttons, the volume
//! and microphone, the Wi-Fi, Bluetooth and Airplane tiles, and the power
//! mode. The longer lists open on their own page inside the panel (your
//! answer): the small arrow on a tile, by the volume or by the charge opens
//! it, and the back arrow (or Escape) returns.
//!
//! The parts themselves live in wifi_panel.rs, sound_panel.rs and
//! battery_panel.rs.

use iced::widget::{button, column, container, image, row, stack, text, Column, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::to_layer_message;

use crate::battery_panel::{self, BatteryPanel};
use crate::panel;
use crate::sound_panel::{self, Sound};
use crate::style::Look;
use crate::symbols::{self, Symbol};
use crate::wifi_panel::{self, TileState, WifiPanel};

const W: f32 = 360.0;

/// Which page the panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    Wifi,
    Bluetooth,
    Sound,
    Battery,
    PowerMode,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Main => "",
            Page::Wifi => "Wi-Fi",
            Page::Bluetooth => "Bluetooth",
            Page::Sound => "Sound",
            Page::Battery => "Battery",
            Page::PowerMode => "Power Mode",
        }
    }
}

struct StatusPanel {
    look: Look,
    click_x: f32,
    screen_w: f32,
    page: Page,
    wifi: WifiPanel,
    sound: Sound,
    battery: BatteryPanel,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Wifi(wifi_panel::Message),
    Sound(sound_panel::Message),
    Battery(battery_panel::Message),
    Show(Page),
    /// Escape: back to the main page, or close from there.
    Escape,
    Resized(iced::Size),
    Close,
    Nothing,
}

fn update(p: &mut StatusPanel, message: Message) -> Task<Message> {
    match message {
        Message::Wifi(m) => return wifi_panel::update(&mut p.wifi, m).map(Message::Wifi),
        Message::Sound(m) => return sound_panel::update(&mut p.sound, m).map(Message::Sound),
        Message::Battery(m) => {
            // Choosing a power mode goes back to the main page.
            if matches!(m, battery_panel::Message::Mode(_)) {
                p.page = Page::Main;
            }
            return battery_panel::update(&mut p.battery, m).map(Message::Battery);
        }
        Message::Show(page) => p.page = page,
        Message::Escape if p.page != Page::Main => p.page = Page::Main,
        Message::Escape | Message::Close => return iced::exit(),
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
            radius: 6.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    })
    .on_press(press)
    .into()
}

/// Height of a Wi-Fi, Bluetooth or Airplane Mode row.
const PILL_H: f32 = 40.0;

/// A Wi-Fi, Bluetooth or Airplane Mode row, a full-width pill (your
/// choice): the icon, the name and its state ("Wi-Fi · HomeNet"), and an
/// arrow on the right that opens the list page. Pressing the row turns it
/// on or off.
fn tile<'a>(
    look: Look,
    symbol: Symbol,
    label: &'a str,
    t: TileState,
    press: Message,
    open: Option<Message>,
) -> Element<'a, Message> {
    let enabled = t.present;
    let on = t.on;
    let content = row![
        image(symbols::handle(symbol, 18, crate::style::rgb(look.text)))
            .width(18)
            .height(18),
        text(label).size(13),
        text(format!(
            "\u{00B7}  {}",
            crate::desktop_menu::one_line(&t.state, 24)
        ))
        .size(12)
        .color(if on { look.text } else { look.text_2 }),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let base: Element<'a, Message> = button(container(content).center_y(Length::Fill))
        .width(Length::Fill)
        .height(PILL_H)
        .padding(iced::Padding::from([0, 14]))
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if on {
                Color {
                    a: 0.30,
                    ..look.accent
                }
            } else if enabled && status == button::Status::Hovered {
                look.surface_3
            } else {
                look.surface_2
            })),
            text_color: if enabled { look.text } else { look.text_2 },
            border: Border {
                color: if on { look.accent } else { look.line },
                width: 1.0,
                radius: (PILL_H / 2.0).into(),
            },
            ..button::Style::default()
        })
        .on_press_maybe(enabled.then_some(press))
        .into();
    match open {
        Some(open) if enabled => stack![
            base,
            container(arrow(look, Symbol::Chevron, open))
                .align_right(Length::Fill)
                .center_y(PILL_H)
                .padding(iced::Padding::from([0, 8]))
        ]
        .into(),
        _ => base,
    }
}

fn main_page(p: &StatusPanel) -> Element<'_, Message> {
    let look = p.look;
    let mut col = Column::new().spacing(12);
    // The charge on the left (it opens the Battery page), the power
    // buttons in the top right corner.
    let charge: Element<'_, Message> = match battery_panel::charge(&p.battery) {
        Some(c) => row![
            c.map(Message::Battery),
            arrow(look, Symbol::Chevron, Message::Show(Page::Battery))
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        None => Space::new().into(),
    };
    col = col.push(
        row![
            charge,
            Space::new().width(Length::Fill),
            battery_panel::power_circles(&p.battery).map(Message::Battery)
        ]
        .align_y(Alignment::Center),
    );
    // The volume, with the arrow to the Sound page (outputs, inputs).
    col = col.push(
        row![
            container(sound_panel::volume_row(&p.sound).map(Message::Sound)).width(Length::Fill),
            arrow(look, Symbol::Chevron, Message::Show(Page::Sound))
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    );
    if let Some(mic) = sound_panel::mic_row(&p.sound, false) {
        // Lined up with the volume slider above (the arrow's width).
        col = col.push(row![mic.map(Message::Sound), Space::new().width(30)].spacing(4));
    }
    col = col.push(
        column![
            tile(
                look,
                Symbol::Wifi(3),
                "Wi-Fi",
                p.wifi.wifi(),
                Message::Wifi(wifi_panel::Message::WifiTile),
                Some(Message::Show(Page::Wifi))
            ),
            tile(
                look,
                Symbol::Bluetooth,
                "Bluetooth",
                p.wifi.bluetooth(),
                Message::Wifi(wifi_panel::Message::BtTile),
                Some(Message::Show(Page::Bluetooth))
            ),
            tile(
                look,
                Symbol::Airplane,
                "Airplane Mode",
                p.wifi.airplane(),
                Message::Wifi(wifi_panel::Message::AirplaneTile),
                None
            ),
        ]
        .spacing(6),
    );
    if let Some(problem) = wifi_panel::problem(&p.wifi) {
        col = col.push(problem.map(Message::Wifi));
    }
    // Power Mode: one row like the ones above; it opens the three modes
    // (your request, D86).
    if let Some(mode) = battery_panel::active_mode(&p.battery) {
        col = col.push(tile(
            look,
            Symbol::Gauge,
            "Power Mode",
            TileState {
                on: false,
                present: true,
                state: mode.to_string(),
            },
            Message::Show(Page::PowerMode),
            Some(Message::Show(Page::PowerMode)),
        ));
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

fn view(p: &StatusPanel) -> Element<'_, Message> {
    let look = p.look;
    let scan = || Some(wifi_panel::scan_button(&p.wifi).map(Message::Wifi));
    let content = match p.page {
        Page::Main => main_page(p),
        Page::Wifi => list_page(p, scan(), wifi_panel::networks(&p.wifi).map(Message::Wifi)),
        Page::Bluetooth => list_page(p, scan(), wifi_panel::devices(&p.wifi).map(Message::Wifi)),
        Page::Sound => list_page(p, None, sound_panel::details(&p.sound).map(Message::Sound)),
        Page::PowerMode => list_page(
            p,
            None,
            battery_panel::mode_list(&p.battery).map(Message::Battery),
        ),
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

fn subscription(p: &StatusPanel) -> Subscription<Message> {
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

pub fn run(click_x: f32) -> anyhow::Result<()> {
    let look = Look::load();
    iced_layershell::application(
        move || {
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
                },
                Task::batch([
                    w.map(Message::Wifi),
                    s.map(Message::Sound),
                    b.map(Message::Battery),
                ]),
            )
        },
        || "meridian-status-panel".to_owned(),
        update,
        view,
    )
    .style(|_: &StatusPanel, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &StatusPanel| Theme::Dark)
    .subscription(subscription)
    .settings(panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("status panel: {e}"))
}
