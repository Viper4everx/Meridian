//! The top bar: desktop pills on the left, nothing in the center, tools and
//! status on the right (mirrored for right-to-left languages).

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use iced::widget::{button, container, image, row, text, Row, Space};
use iced::{Alignment, Color, Element, Font, Length, Subscription, Task, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;

use crate::desktops::{self, DesktopEvent};
use crate::pills::Pills;
use crate::status::battery::{self, BatteryState};
use crate::status::clock;
use crate::status::network::{self, NetState};
use crate::status::sound::{self, SoundState};
use crate::style::{Look, SYMBOL_PX};
use crate::symbols::{self, Symbol};

struct Bar {
    look: Look,
    rtl: bool,
    pills: Pills,
    net: NetState,
    sound: Option<SoundState>,
    battery: Option<BatteryState>,
    clock: String,
    /// The open panel or the battery indicator's menu.
    menu: Option<std::process::Child>,
    /// The pointer's place on the bar (panels open under it).
    pointer_x: f32,
    /// Drawn symbols, kept so each is drawn once.
    icons: RefCell<HashMap<Symbol, image::Handle>>,
    /// The slanted ends of parallelogram islands (left, right).
    ends: RefCell<HashMap<bool, image::Handle>>,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Desktops(DesktopEvent),
    SwitchTo(u8),
    Switched,
    Tick,
    Net(NetState),
    Sound(Option<SoundState>),
    Battery(Option<BatteryState>),
    Clock(String),
    /// Where the pointer is on the bar (panels open under it).
    Pointer(f32),
    /// Open a panel ("clock") under the pointer.
    Panel(&'static str),
    /// The magnifier: universal search.
    Search,
    /// Appearance Studio changed the look: redraw in it.
    Restyle,
    /// The camera: the screenshot tool.
    Screenshot,
}

impl Bar {
    /// Closes the panel this bar opened, if it is still open.
    fn close_menu(&mut self) {
        if let Some(mut child) = self.menu.take() {
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    fn icon(&self, symbol: Symbol) -> Element<'_, Message> {
        let handle = self
            .icons
            .borrow_mut()
            .entry(symbol)
            .or_insert_with(|| symbols::handle(symbol, SYMBOL_PX, (255, 255, 255)))
            .clone();
        image(handle)
            .width(Length::Fixed(SYMBOL_PX as f32))
            .height(Length::Fixed(SYMBOL_PX as f32))
            .into()
    }
}

fn update(bar: &mut Bar, message: Message) -> Task<Message> {
    match message {
        Message::Desktops(DesktopEvent::State { current, count }) => bar.pills.set(current, count),
        Message::Desktops(DesktopEvent::Arrived(desktop)) => {
            bar.pills.arrived(desktop, Instant::now())
        }
        Message::SwitchTo(desktop) => {
            return Task::perform(desktops::switch(desktop), |()| Message::Switched)
        }
        Message::Switched | Message::Tick => {}
        Message::Restyle => {
            bar.look = Look::load();
            bar.ends.borrow_mut().clear();
            let style = bar.look.top_bar;
            return Task::batch([
                Task::done(Message::MarginChange(crate::bar_style::margins(style))),
                Task::done(Message::ExclusiveZoneChange(
                    crate::bar_style::exclusive_zone(style, bar.look.bar_height),
                )),
            ]);
        }
        Message::Net(state) => bar.net = state,
        Message::Sound(state) => bar.sound = state,
        Message::Battery(state) => bar.battery = state,
        Message::Clock(now) => bar.clock = now,
        Message::Pointer(x) => bar.pointer_x = x,
        Message::Panel(kind) => {
            bar.close_menu();
            match std::process::Command::new("/proc/self/exe")
                .args(["panel", kind, &format!("{:.0}", bar.pointer_x)])
                .spawn()
            {
                Ok(child) => bar.menu = Some(child),
                Err(err) => tracing::warn!("panel {kind}: {err}"),
            }
        }
        Message::Screenshot => {
            // A panel left open would be in the picture.
            bar.close_menu();
            if let Err(err) = std::process::Command::new("/proc/self/exe")
                .arg("screenshot")
                .spawn()
            {
                tracing::warn!("screenshot: {err}");
            }
        }
        Message::Search => {
            bar.close_menu();
            match std::process::Command::new("/proc/self/exe")
                .arg("search")
                .spawn()
            {
                Ok(child) => bar.menu = Some(child),
                Err(err) => tracing::warn!("search: {err}"),
            }
        }
        _ => {}
    }
    Task::none()
}

/// A status icon that opens its panel; a soft highlight on hover.
fn bar_button<'a>(
    look: Look,
    content: Element<'a, Message>,
    press: Message,
) -> Element<'a, Message> {
    button(content)
        .padding(iced::Padding::from([3, 5]))
        .style(move |_, s| button::Style {
            background: matches!(s, button::Status::Hovered | button::Status::Pressed).then_some(
                iced::Background::Color(Color {
                    a: 0.14,
                    ..look.white
                }),
            ),
            text_color: look.white,
            border: iced::Border {
                radius: 6.0.into(),
                ..iced::Border::default()
            },
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

fn label(content: String, look: Look) -> Element<'static, Message> {
    text(content).size(13).color(look.white).into()
}

fn view(bar: &Bar) -> Element<'_, Message> {
    let look = bar.look;
    let now = Instant::now();
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };

    let pills: Vec<Element<'_, Message>> = bar
        .pills
        .in_order(bar.rtl)
        .into_iter()
        .map(|(desktop, current)| {
            button(
                text(desktop.to_string())
                    .size(12)
                    .font(bold)
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center),
            )
            .width(26)
            .height(20)
            .padding(iced::Padding::from([2, 0]))
            .style(look.pill(current, bar.pills.glow(desktop, now)))
            .on_press(Message::SwitchTo(desktop))
            .into()
        })
        .collect();

    let divider: Element<'_, Message> = container(Space::new())
        .width(1)
        .height(16)
        .style(look.divider())
        .into();

    // Right group, in reading order for left-to-right languages.
    let mut status: Vec<Element<'_, Message>> = vec![
        bar.icon(Symbol::Messages),
        bar_button(look, bar.icon(Symbol::Search), Message::Search),
        bar_button(look, bar.icon(Symbol::Camera), Message::Screenshot),
        divider,
    ];
    let net = bar.icon(match bar.net {
        NetState::Wifi(level) => Symbol::Wifi(level),
        NetState::Wired => Symbol::Wired,
        NetState::Offline => Symbol::WifiOff,
    });
    status.push(bar_button(look, net, Message::Panel("wifi")));
    if let Some(s) = bar.sound {
        let icon = bar.icon(if s.muted {
            Symbol::SpeakerMuted
        } else {
            Symbol::Speaker(s.level)
        });
        status.push(bar_button(look, icon, Message::Panel("sound")));
    }
    // The battery indicator, always present: it opens the power menu
    // (decision D21). Without a battery it shows a plug.
    let mut battery: Vec<Element<'_, Message>> = match bar.battery {
        Some(b) => vec![
            bar.icon(Symbol::Battery {
                percent: b.percent,
                charging: b.charging,
            }),
            label(format!("{}%", b.percent), look),
        ],
        None => vec![bar.icon(Symbol::Plug)],
    };
    if bar.rtl {
        battery.reverse();
    }
    status.push(
        button(
            Row::with_children(battery)
                .spacing(4)
                .align_y(Alignment::Center),
        )
        .padding(iced::Padding::from([3, 6]))
        .style(move |_, s| button::Style {
            background: matches!(s, button::Status::Hovered | button::Status::Pressed).then_some(
                iced::Background::Color(Color {
                    a: 0.14,
                    ..look.white
                }),
            ),
            text_color: look.white,
            border: iced::Border {
                radius: 6.0.into(),
                ..iced::Border::default()
            },
            ..button::Style::default()
        })
        .on_press(Message::Panel("battery"))
        .into(),
    );
    // The clock opens the Clock panel (notifications and calendar).
    status.push(
        button(label(bar.clock.clone(), look))
            .padding(iced::Padding::from([3, 6]))
            .style(move |_, s| button::Style {
                background: matches!(s, button::Status::Hovered | button::Status::Pressed)
                    .then_some(iced::Background::Color(Color {
                        a: 0.14,
                        ..look.white
                    })),
                text_color: look.white,
                border: iced::Border {
                    radius: 6.0.into(),
                    ..iced::Border::default()
                },
                ..button::Style::default()
            })
            .on_press(Message::Panel("clock"))
            .into(),
    );
    if bar.rtl {
        status.reverse();
    }

    let left = Row::with_children(pills)
        .spacing(4)
        .align_y(Alignment::Center);
    let right = Row::with_children(status)
        .spacing(14)
        .align_y(Alignment::Center);
    let filler = Space::new().width(Length::Fill);
    use meridian_config::appearance::{IslandShape, TopBarStyle};
    let body: Element<'_, Message> = if look.top_bar == TopBarStyle::Islands {
        // Two separate islands on a see-through bar.
        let (first, second) = if bar.rtl {
            (bar.island(right.into()), bar.island(left.into()))
        } else {
            (bar.island(left.into()), bar.island(right.into()))
        };
        row![first, filler, second]
            .align_y(Alignment::Center)
            .height(Length::Fill)
            .into()
    } else {
        let content = if bar.rtl {
            row![right, filler, left]
        } else {
            row![left, filler, right]
        };
        let radius = crate::bar_style::radius(look.top_bar, IslandShape::Rounded);
        container(content.align_y(Alignment::Center).height(Length::Fill))
            .padding(iced::Padding::from([0, 10]))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |t: &Theme| container::Style {
                border: iced::Border {
                    radius: radius.into(),
                    ..iced::Border::default()
                },
                ..look.bar()(t)
            })
            .into()
    };
    // The whole bar notes where the pointer is, so a panel can open right
    // under the icon that was clicked.
    iced::widget::mouse_area(body)
        .on_move(|p| Message::Pointer(p.x))
        .into()
}

impl Bar {
    /// One island of the Islands design, in the chosen shape.
    fn island<'a>(&'a self, content: Element<'a, Message>) -> Element<'a, Message> {
        use meridian_config::appearance::{IslandShape, TopBarStyle};
        let look = self.look;
        let shape = look.island_shape;
        let radius = crate::bar_style::radius(TopBarStyle::Islands, shape);
        let pad = if shape == IslandShape::Parallelogram {
            4
        } else {
            12
        };
        let body = container(content)
            .padding(iced::Padding::from([0, pad]))
            .height(Length::Fill)
            .align_y(Alignment::Center)
            .style(move |t: &Theme| container::Style {
                border: iced::Border {
                    radius: radius.into(),
                    ..iced::Border::default()
                },
                ..look.bar()(t)
            });
        if shape != IslandShape::Parallelogram {
            return body.into();
        }
        let end = |left: bool| {
            let handle = self
                .ends
                .borrow_mut()
                .entry(left)
                .or_insert_with(|| {
                    let c = look.bar_background;
                    let rgb = (
                        (c.r * 255.0).round() as u8,
                        (c.g * 255.0).round() as u8,
                        (c.b * 255.0).round() as u8,
                    );
                    let px = crate::bar_style::slanted_end(left, look.bar_height, rgb, c.a);
                    image::Handle::from_rgba(crate::bar_style::SKEW, look.bar_height, px)
                })
                .clone();
            image(handle)
                .width(crate::bar_style::SKEW as f32)
                .height(look.bar_height as f32)
        };
        row![end(true), body, end(false)].into()
    }
}

// ----------------------------------------------------------- status feeds
// Each is a never-ending stream; iced runs it in the background.

fn network_feed() -> impl futures_util::Stream<Item = NetState> {
    iced::stream::channel(4, async |mut out| {
        let conn = loop {
            match zbus::Connection::system().await {
                Ok(c) => break c,
                Err(_) => tokio::time::sleep(network::EVERY).await,
            }
        };
        let mut last = None;
        loop {
            let now = network::read(&conn).await;
            if last != Some(now) {
                last = Some(now);
                let _ = out.try_send(now);
            }
            tokio::time::sleep(network::EVERY).await;
        }
    })
}

fn sound_feed() -> impl futures_util::Stream<Item = Option<SoundState>> {
    iced::stream::channel(4, async |mut out| {
        let mut last: Option<Option<SoundState>> = None;
        loop {
            let now = sound::read().await;
            if last != Some(now) {
                last = Some(now);
                let _ = out.try_send(now);
            }
            tokio::time::sleep(sound::EVERY).await;
        }
    })
}

fn battery_feed() -> impl futures_util::Stream<Item = Option<BatteryState>> {
    iced::stream::channel(4, async |mut out| {
        let conn = zbus::Connection::system().await.ok();
        let mut last = None;
        loop {
            let now = match &conn {
                Some(c) => battery::read(c).await,
                None => None,
            };
            if last != Some(now) {
                last = Some(now);
                let _ = out.try_send(now);
            }
            tokio::time::sleep(battery::EVERY).await;
        }
    })
}

/// Every 20 s: which programs used the most processor time over the last
/// minute, for the Battery panel (status/busy.rs). Sends nothing to the bar.
fn busy_feed() -> impl futures_util::Stream<Item = Message> {
    use crate::status::busy;
    iced::stream::channel(1, async |_out| {
        let mut samples: std::collections::VecDeque<busy::Sample> = Default::default();
        loop {
            let now = tokio::task::spawn_blocking(busy::sample)
                .await
                .unwrap_or_default();
            samples.push_back(now);
            while samples.len() > busy::KEEP {
                samples.pop_front();
            }
            if let (Some(old), Some(new), Some(path)) =
                (samples.front(), samples.back(), busy::file())
            {
                let _ = std::fs::write(path, busy::to_text(&busy::busiest(old, new)));
            }
            tokio::time::sleep(busy::EVERY).await;
        }
    })
}

fn clock_feed() -> impl futures_util::Stream<Item = String> {
    iced::stream::channel(4, async |mut out| loop {
        let _ = out.try_send(clock::read().await);
        tokio::time::sleep(clock::until_next_minute(std::time::SystemTime::now())).await;
    })
}

fn subscription(bar: &Bar) -> Subscription<Message> {
    let mut subs = vec![
        Subscription::run(desktops::events).map(Message::Desktops),
        Subscription::run(network_feed).map(Message::Net),
        Subscription::run(sound_feed).map(Message::Sound),
        Subscription::run(battery_feed).map(Message::Battery),
        Subscription::run(clock_feed).map(Message::Clock),
        Subscription::run(busy_feed),
        Subscription::run(crate::style::appearance_changes).map(|()| Message::Restyle),
    ];
    // Redraw smoothly only while a pill pulses.
    if bar.pills.clone().animating(Instant::now()) {
        subs.push(iced::time::every(Duration::from_millis(16)).map(|_| Message::Tick));
    }
    Subscription::batch(subs)
}

pub fn run() -> anyhow::Result<()> {
    let look = Look::load();
    iced_layershell::application(
        move || Bar {
            look,
            rtl: crate::style::is_rtl(),
            pills: Pills::default(),
            net: NetState::Offline,
            sound: None,
            battery: None,
            clock: String::new(),
            menu: None,
            pointer_x: 0.0,
            icons: RefCell::new(HashMap::new()),
            ends: RefCell::new(HashMap::new()),
        },
        || "meridian-top-bar".to_owned(),
        update,
        view,
    )
    .style(|_: &Bar, _: &Theme| iced::theme::Style {
        // See-through: the bar's own background is translucent.
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Bar| Theme::Dark)
    .subscription(subscription)
    .settings(Settings {
        layer_settings: LayerShellSettings {
            anchor: Anchor::Top | Anchor::Left | Anchor::Right,
            layer: Layer::Top,
            exclusive_zone: crate::bar_style::exclusive_zone(look.top_bar, look.bar_height),
            size: Some((0, look.bar_height)),
            margin: crate::bar_style::margins(look.top_bar),
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode: StartMode::Active,
            ..LayerShellSettings::default()
        },
        default_font: crate::style::font(),
        ..Settings::default()
    })
    .run()
    .map_err(|e| anyhow::anyhow!("top bar: {e}"))
}
