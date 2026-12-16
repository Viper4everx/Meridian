//! The top bar: desktop pills on the left, nothing in the center, tools and
//! status on the right (mirrored for right-to-left languages).

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use iced::widget::{button, container, image, row, stack, text, Row, Space};
use iced::{Alignment, Color, Element, Font, Length, Subscription, Task, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings};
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
    /// The panels helper, if this bar had to start it (D92); normally the
    /// window engine starts it with the session.
    helper: Option<std::process::Child>,
    /// The pointer's place on the bar (panels open under it).
    pointer_x: f32,
    /// Unread direct messages: the red badge on Messages (D40).
    unread: usize,
    /// The first count has come (so the sound plays only for new ones).
    unread_known: bool,
    /// Remote help, as the service last told (Milestone 13).
    remote: Option<meridian_remote::Status>,
    /// The remote help question or summary, while it is showing.
    remote_dialog: Option<std::process::Child>,
    /// Drawn symbols, kept so each is drawn once (by symbol and colour:
    /// the theme's bar text colour, D88).
    icons: RefCell<HashMap<IconKey, image::Handle>>,
    /// The end and joint pieces of parallelogram islands, by (kind: 0/1
    /// slanted left/right end, 2/3 upright left/right end, 4 joint; colour
    /// of the island, and of the next one for joints: 0 plain, 1 accent
    /// edge, 2 second accent edge).
    ends: RefCell<HashMap<(u8, usize, usize), image::Handle>>,
    /// Slanted pill pictures (D88), by fill and edge colour.
    slants: RefCell<HashMap<SlantKey, image::Handle>>,
    /// What's playing (D104): the media pill in the middle shows it.
    media: Option<meridian_shell::mpris::Track>,
    /// The player Stop & Close put away (no pill until it plays again).
    media_hidden: Option<String>,
    /// The shelf under the pill is open (the pill says "Now Playing").
    media_open: bool,
    /// The Media Player was opened from the drawer: a "Media Player" pill
    /// even with nothing playing.
    media_ready: bool,
    /// The song's cover as a small circle, and the address it came from.
    media_cover: Option<(String, image::Handle)>,
    /// Settings → Display → Reduce motion: the pill's bars stand still.
    reduce_motion: bool,
    /// When this bar started: the pill's bars move by the time since.
    started: Instant,
}

/// A slanted pill's fill and edge colours.
type SlantKey = ((u8, u8, u8), Option<(u8, u8, u8)>);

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
    /// The pointer glided onto a panel's icon (D103): if another panel is
    /// open, this one opens instead.
    Hover(&'static str),
    /// The magnifier: universal search.
    Search,
    /// Appearance Studio changed the look: redraw in it.
    Restyle,
    /// Unread direct messages (Milestone 12), and my status.
    Unread(usize, meridian_messages::Presence),
    /// Remote help changed (Milestone 13).
    Remote(meridian_remote::Status),
    /// What's playing changed (D104).
    Media(Option<meridian_shell::mpris::Track>),
    MediaCover(String, Option<image::Handle>),
    /// The shelf opened or closed, or Stop & Close was chosen.
    MediaNotes,
    /// A click on the pill (the shelf), a right click (Stop & Close).
    MediaClick,
    MediaMenu,
    /// A click on the "Media Player" pill (nothing playing): the Library.
    MediaLibrary,
}

impl Bar {
    /// Closes the panel this bar opened, if it is still open.
    /// True if the search box this bar opened is still open.
    /// Asks the panels helper (D92); starts it if it isn't running.
    fn ask_panels(&mut self, request: &str) {
        if crate::panels::ask(request) {
            return;
        }
        // One this bar started before has stopped: tidy it away.
        if let Some(mut child) = self.helper.take() {
            if matches!(child.try_wait(), Ok(None)) {
                self.helper = Some(child);
            }
        }
        let args: Vec<&str> = request.split_whitespace().collect();
        let args = if args.first() == Some(&"search") {
            args
        } else {
            [&["panel"], &args[..]].concat()
        };
        match std::process::Command::new("/proc/self/exe")
            .args(args)
            .spawn()
        {
            Ok(child) => self.helper = Some(child),
            Err(err) => tracing::warn!("panels: {err}"),
        }
    }

    fn icon(&self, symbol: Symbol) -> Element<'_, Message> {
        self.icon_color(symbol, self.look.white)
    }

    fn icon_color(&self, symbol: Symbol, color: Color) -> Element<'_, Message> {
        let rgb = crate::style::rgb(color);
        let handle = self
            .icons
            .borrow_mut()
            .entry((symbol, rgb))
            .or_insert_with(|| symbols::handle(symbol, SYMBOL_PX, rgb))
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
        Message::Unread(n, mine) => {
            // A new direct message: the Messages sound, even while Messages
            // is closed (D77), unless muted or Do not disturb.
            if bar.unread_known && n > bar.unread {
                meridian_shell::message_sounds::play(mine);
            }
            bar.unread = n;
            bar.unread_known = true;
        }
        Message::Remote(status) => {
            // A question from IT, or a session that just finished: make
            // sure the dialog in the middle of the screen is showing.
            let needs_dialog = matches!(
                status.phase,
                meridian_remote::Phase::AskingToView | meridian_remote::Phase::AskingToControl
            ) || status.summary.is_some();
            let running = bar
                .remote_dialog
                .as_mut()
                .is_some_and(|c| matches!(c.try_wait(), Ok(None)));
            if needs_dialog && !running {
                match std::process::Command::new("/proc/self/exe")
                    .arg("remote-help")
                    .spawn()
                {
                    Ok(child) => bar.remote_dialog = Some(child),
                    Err(err) => tracing::warn!("remote help dialog: {err}"),
                }
            }
            bar.remote = Some(status);
        }
        Message::Media(track) => {
            // Stop & Close lasts until that player starts playing again.
            if let (Some(hidden), Some(t)) = (&bar.media_hidden, &track) {
                let was_playing = bar.media.as_ref().is_some_and(|m| {
                    m.player == t.player && m.status == meridian_shell::mpris::Status::Playing
                });
                if *hidden == t.player
                    && t.status == meridian_shell::mpris::Status::Playing
                    && !was_playing
                {
                    bar.media_hidden = None;
                    crate::media_shelf::set_hidden(None);
                }
            }
            let art = track.as_ref().and_then(crate::media_shelf::art_source);
            bar.media = track;
            match art {
                Some(art) if bar.media_cover.as_ref().map(|(a, _)| a) != Some(&art) => {
                    // Drawn twice as big as shown, so it stays sharp.
                    return Task::perform(
                        crate::media_shelf::cover(art.clone(), 32, 16.0),
                        move |h| Message::MediaCover(art.clone(), h),
                    );
                }
                Some(_) => {}
                None => bar.media_cover = None,
            }
        }
        Message::MediaCover(art, handle) => bar.media_cover = handle.map(|h| (art, h)),
        Message::MediaNotes => {
            bar.media_open = crate::media_shelf::is_open();
            bar.media_ready = crate::media_shelf::is_ready();
            bar.media_hidden = crate::media_shelf::hidden();
            bar.reduce_motion = crate::media_shelf::reduce_motion();
        }
        Message::MediaClick => {
            // Shown at once; the helper's note confirms it.
            bar.media_open = !bar.media_open;
            bar.ask_panels("media");
        }
        Message::MediaLibrary => bar.ask_panels("media-library"),
        Message::MediaMenu => bar.ask_panels(&format!("media-menu {:.0}", bar.pointer_x)),
        Message::Pointer(x) => bar.pointer_x = x,
        Message::Panel(kind) => bar.ask_panels(&format!("{kind} {:.0}", bar.pointer_x)),
        Message::Hover(kind) => {
            // Only the running helper is asked; nothing starts for a hover.
            crate::panels::ask(&format!("hover {kind} {:.0}", bar.pointer_x));
        }
        // A second click on the magnifier closes the search box (the
        // helper sees to that).
        Message::Search => bar.ask_panels("search"),
        _ => {}
    }
    Task::none()
}

/// A status icon that opens its panel; a soft highlight on hover.
/// A bigger, invisible place to click around a top bar button (found
/// while testing: the icons had to be hit exactly). It reaches the bar's
/// full height; nothing it draws changes. A click on the button itself
/// stays the button's, so nothing opens twice.
fn reach<'a>(content: Element<'a, Message>, press: Message) -> Element<'a, Message> {
    let hover = match press {
        Message::Panel(kind) => Some(Message::Hover(kind)),
        _ => None,
    };
    let area = iced::widget::mouse_area(
        container(content)
            .height(Length::Fill)
            .align_y(Alignment::Center),
    )
    .on_press(press)
    .interaction(iced::mouse::Interaction::Pointer);
    match hover {
        Some(hover) => area.on_enter(hover).into(),
        None => area.into(),
    }
}

fn bar_button<'a>(
    look: Look,
    content: Element<'a, Message>,
    press: Message,
) -> Element<'a, Message> {
    reach(bar_button_only(look, content, press.clone()), press)
}

fn bar_button_only<'a>(
    look: Look,
    content: Element<'a, Message>,
    press: Message,
) -> Element<'a, Message> {
    let radius = (look.radius - 4.0).clamp(0.0, 8.0);
    button(content)
        .padding(iced::Padding::from([4, 7]))
        .style(move |_, s| {
            let (alpha, ring) = match s {
                button::Status::Pressed => (0.20, 0.16),
                button::Status::Hovered => (0.11, 0.10),
                _ => (0.0, 0.0),
            };
            button::Style {
                background: (alpha > 0.0).then_some(iced::Background::Color(Color {
                    a: alpha,
                    ..look.white
                })),
                text_color: look.white,
                border: iced::Border {
                    color: Color {
                        a: ring,
                        ..look.white
                    },
                    width: if ring > 0.0 { 1.0 } else { 0.0 },
                    radius: radius.into(),
                },
                ..button::Style::default()
            }
        })
        .on_press(press)
        .into()
}

/// A drawn top bar symbol: which one, and its colour.
type IconKey = (Symbol, (u8, u8, u8));

/// The gap between neighbouring islands, in pixels.
const ISLAND_GAP: u32 = 4;

/// Items in a row, in reading order (reversed for right-to-left).
fn group(rtl: bool, mut items: Vec<Element<'_, Message>>, spacing: u32) -> Row<'_, Message> {
    if rtl {
        items.reverse();
    }
    Row::with_children(items)
        .spacing(spacing)
        .align_y(Alignment::Center)
}

/// Width and height of a slanted pill, and how far it leans.
const SLANT_W: u32 = 30;
const SLANT_H: u32 = 20;
const SLANT: f32 = 6.0;

/// A desktop pill as a leaning parallelogram (Mecha Cockpit, D88): a
/// picture under the number. The others get a thin edge in the second
/// accent, like the theme's picture.
fn slanted_pill(bar: &Bar, desktop: u8, current: bool) -> Element<'_, Message> {
    let look = bar.look;
    let rgb = crate::style::rgb;
    let (fill, edge, text_colour) = if current {
        (rgb(look.pill), None, look.pill_text)
    } else {
        (
            rgb(look.pill_idle.unwrap_or(look.bar_background)),
            Some(rgb(look.accent_2)),
            look.white,
        )
    };
    let handle = bar
        .slants
        .borrow_mut()
        .entry((fill, edge))
        .or_insert_with(|| {
            image::Handle::from_rgba(
                SLANT_W,
                SLANT_H,
                crate::bar_style::slanted_pill(SLANT_W, SLANT_H, SLANT, fill, edge),
            )
        })
        .clone();
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..look.font
    };
    let number = button(
        text(desktop.to_string())
            .size(12)
            .font(bold)
            .color(text_colour)
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center),
    )
    .width(SLANT_W as f32)
    .height(SLANT_H as f32)
    .padding(iced::Padding::from([2, 0]))
    .style(|_, _| button::Style::default())
    .on_press(Message::SwitchTo(desktop));
    iced::widget::stack![
        image(handle).width(SLANT_W as f32).height(SLANT_H as f32),
        number
    ]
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
            if look.pill_slant {
                return reach(
                    slanted_pill(bar, desktop, current),
                    Message::SwitchTo(desktop),
                );
            }
            let pill: Element<'_, Message> = button(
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
            .into();
            reach(pill, Message::SwitchTo(desktop))
        })
        .collect();

    let divider: Element<'_, Message> = container(Space::new())
        .width(1)
        .height(16)
        .style(look.divider())
        .into();

    // Right side, in reading order for left-to-right languages, in three
    // groups: tools, the computer's state, and the clock. The Islands
    // designs give each group its own island (like your picture); the
    // others show them in one row.
    // Messages, with a red badge counting unread direct messages (D40).
    let messages: Element<'_, Message> = {
        let icon = bar_button_only(look, bar.icon(Symbol::Messages), Message::Panel("messages"));
        let shown = if bar.unread == 0 {
            icon
        } else {
            stack![
                icon,
                container(badge(bar.unread))
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Right)
            ]
            .into()
        };
        reach(shown, Message::Panel("messages"))
    };
    let mut tools: Vec<Element<'_, Message>> = Vec::new();
    // Remote help: an orange, red or grey pill (Milestone 13).
    if let Some(ind) = bar.remote.as_ref().and_then(|s| s.phase.indicator()) {
        let colour = Color::from_rgb8(ind.rgb.0, ind.rgb.1, ind.rgb.2);
        tools.push(
            button(
                row![
                    container(Space::new().width(7).height(7)).style(|_: &Theme| {
                        container::Style {
                            background: Some(iced::Background::Color(Color::WHITE)),
                            border: iced::Border {
                                radius: 4.0.into(),
                                ..iced::Border::default()
                            },
                            ..container::Style::default()
                        }
                    }),
                    text(ind.label).size(12).color(Color::WHITE)
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([3, 10])
            .style(move |_, s| button::Style {
                background: Some(iced::Background::Color(Color {
                    a: if matches!(s, button::Status::Hovered | button::Status::Pressed) {
                        0.85
                    } else {
                        1.0
                    },
                    ..colour
                })),
                text_color: Color::WHITE,
                border: iced::Border {
                    radius: 11.0.into(),
                    ..iced::Border::default()
                },
                ..button::Style::default()
            })
            .on_press(Message::Panel("remote"))
            .into(),
        );
        if let Some(pill) = tools.pop() {
            tools.push(reach(pill, Message::Panel("remote")));
        }
    }
    // People who don't use messaging can turn it off in Appearance
    // Studio (D67): then there is no icon and no badge.
    if look.messages {
        tools.push(messages);
    }
    tools.push(bar_button(look, bar.icon(Symbol::Search), Message::Search));
    // Network, sound and battery: their three icons side by side in one
    // button, which opens the one status panel (D84, your request).
    let mut icons: Vec<Element<'_, Message>> = Vec::new();
    icons.push(match bar.net {
        NetState::Wifi(level) => bar.icon_color(Symbol::Wifi(level), look.accent),
        NetState::Wired => bar.icon_color(Symbol::Wired, look.accent),
        NetState::Offline => bar.icon(Symbol::WifiOff),
    });
    if let Some(s) = bar.sound {
        icons.push(bar.icon(if s.muted {
            Symbol::SpeakerMuted
        } else {
            Symbol::Speaker(s.level)
        }));
    }
    // The battery, always present (D21). Without a battery it shows a plug.
    let mut battery: Vec<Element<'_, Message>> = match bar.battery {
        Some(b) => {
            let bat_col = if b.charging {
                look.green
            } else if b.percent <= 10 {
                look.red
            } else if b.percent <= 20 {
                look.amber
            } else {
                look.white
            };
            vec![
                bar.icon_color(
                    Symbol::Battery {
                        percent: b.percent,
                        charging: b.charging,
                    },
                    bat_col,
                ),
                label(format!("{}%", b.percent), look),
            ]
        }
        None => vec![bar.icon(Symbol::Plug)],
    };
    if bar.rtl {
        battery.reverse();
    }
    icons.push(
        Row::with_children(battery)
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
    );
    if bar.rtl {
        icons.reverse();
    }
    let status_button: Element<'_, Message> = button(
        Row::with_children(icons)
            .spacing(12)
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
    .on_press(Message::Panel("status"))
    .into();
    let status: Vec<Element<'_, Message>> = vec![reach(status_button, Message::Panel("status"))];
    // The clock opens the Clock panel (notifications and calendar).
    let clock_label = if look.clock_centered {
        compact_clock(&bar.clock)
    } else {
        bar.clock.clone()
    };
    let clock: Element<'_, Message> = button(label(clock_label, look))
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
        .on_press(Message::Panel("clock"))
        .into();
    let clock = reach(clock, Message::Panel("clock"));

    use meridian_config::appearance::{IslandShape, TopBarStyle};
    let mut tools = tools;
    if look.clock_centered {
        if let Some(pill) = media_pill(bar, now, true) {
            tools.insert(0, pill);
        }
    }
    let filler = Space::new().width(Length::Fill);
    let group = |items, spacing| group(bar.rtl, items, spacing);
    let islands = look.top_bar == TopBarStyle::Islands;
    let mut center_clock: Option<Element<'_, Message>> = None;
    let body: Element<'_, Message> = if islands {
        // Separate islands on a see-through bar: the desktops on one side,
        // the groups on the other.
        // The outer sides of the first and last islands on screen are
        // upright (parallelograms only; your picture).
        let (rtl, ltr) = (bar.rtl, !bar.rtl);
        let mut right = vec![
            (group(tools, 2).into(), 1),
            (group(status, 2).into(), 2),
        ];
        if look.clock_centered {
            center_clock = Some(bar.islands(vec![(clock, 0)], false, false));
        } else {
            right.push((group(vec![clock], 0).into(), 3));
        }
        if bar.rtl {
            right.reverse();
        }
        // The islands close together, like your picture (your request).
        let right = bar.islands(right, rtl, ltr);
        let pills = bar.islands(vec![(group(pills, 4).into(), 0)], ltr, rtl);
        let row_items: Vec<Element<'_, Message>> = if bar.rtl {
            vec![right, filler.into(), pills]
        } else {
            vec![pills, filler.into(), right]
        };
        Row::with_children(row_items)
            .align_y(Alignment::Center)
            .height(Length::Fill)
            .into()
    } else {
        let mut right = tools;
        right.push(divider);
        right.extend(status);
        if look.clock_centered {
            center_clock = Some(clock);
        } else {
            right.push(clock);
        }
        let (left, right) = (group(pills, 4), group(right, 2));
        let content = if bar.rtl {
            row![right, filler, left]
        } else {
            row![left, filler, right]
        };
        let radius = crate::bar_style::radius(look.top_bar, IslandShape::Rounded);
        let floating = look.top_bar == TopBarStyle::Floating;
        let bar: Element<'_, Message> =
            container(content.align_y(Alignment::Center).height(Length::Fill))
                .padding(iced::Padding::from([0, 10]))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |t: &Theme| container::Style {
                    border: iced::Border {
                        radius: radius.into(),
                        // A floating bar: the theme's line all round (D88).
                        color: if floating {
                            look.bar_line.unwrap_or(Color::TRANSPARENT)
                        } else {
                            Color::TRANSPARENT
                        },
                        width: if floating && look.bar_line.is_some() {
                            look.bar_line_w
                        } else {
                            0.0
                        },
                    },
                    ..look.bar()(t)
                })
                .into();
        match look.bar_line {
            // Full width: the theme's line along the bottom (D88), with
            // Mecha Cockpit's glowing gold line under it.
            Some(line) if !floating => {
                let strip = |c: Color, h: f32| -> Element<'_, Message> {
                    container(Space::new())
                        .width(Length::Fill)
                        .height(h)
                        .style(move |_: &Theme| container::Style {
                            background: Some(iced::Background::Color(c)),
                            ..container::Style::default()
                        })
                        .into()
                };
                let mut col = iced::widget::Column::new()
                    .push(bar)
                    .push(strip(line, look.bar_line_w));
                if let Some(glow) = look.bar_glow {
                    col = col.push(strip(Color { a: 0.55, ..glow }, look.bar_line_w));
                }
                col.into()
            }
            _ => bar,
        }
    };
    // Centered overlay: either the compact clock or the full media pill (D104).
    let center_overlay = if look.clock_centered {
        center_clock
    } else {
        media_pill(bar, now, false)
    };
    let body: Element<'_, Message> = match center_overlay {
        Some(pill) => stack![
            body,
            container(pill)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(Alignment::Center)
        ]
        .into(),
        None => body,
    };
    // The whole bar notes where the pointer is, so a panel can open right
    // under the icon that was clicked.
    iced::widget::mouse_area(body)
        .on_move(|p| Message::Pointer(p.x))
        .into()
}

/// The longest song name the pill shows before it is cut short.
const PILL_TITLE: usize = 32;

/// The media pill (D104): the cover as a small circle, three little bars
/// that move while the song plays, its name, and an arrow. None when
/// nothing plays (or Stop & Close put it away).
/// Format `"Sun 13 Dec 11:25"` as `"Dec 13 - 11:25AM"` for the centered clock.
fn compact_clock(raw: &str) -> String {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    if parts.len() == 4 {
        if let Some((h_str, m_str)) = parts[3].split_once(':') {
            if let Ok(h24) = h_str.parse::<u8>() {
                let (h12, suffix) = match h24 {
                    0 => (12, "AM"),
                    1..=11 => (h24, "AM"),
                    12 => (12, "PM"),
                    _ => (h24 - 12, "PM"),
                };
                return format!("{} {} - {}:{}{}", parts[2], parts[1], h12, m_str, suffix);
            }
        }
    }
    raw.to_string()
}

fn media_pill(bar: &Bar, now: Instant, compact: bool) -> Option<Element<'_, Message>> {
    use meridian_shell::mpris::Status;
    use meridian_config::appearance::TopBarStyle;
    // Nothing playing (or put away): the "Media Player" pill only after
    // the Media Player was opened from the drawer.
    let track = bar
        .media
        .as_ref()
        .filter(|t| bar.media_hidden.as_deref() != Some(t.player.as_str()));
    if track.is_none() && !bar.media_ready {
        return None;
    }
    let look = bar.look;
    let ink = look.white;
    let playing = track.is_some_and(|t| t.status == Status::Playing);

    let dot: Element<'_, Message> = match bar.media_cover.as_ref().filter(|_| track.is_some()) {
        Some((_, h)) => image(h.clone()).width(16).height(16).into(),
        None => container(Space::new().width(16).height(16))
            .style(move |_: &Theme| container::Style {
                background: Some(iced::Background::Color(look.accent)),
                border: iced::Border {
                    radius: 8.0.into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            })
            .into(),
    };
    // Three bars, each moving at its own pace; low and faint while paused.
    let seconds = now.saturating_duration_since(bar.started).as_secs_f32();
    let still = !playing || bar.reduce_motion;
    let bars: Vec<Element<'_, Message>> = [(7.0_f32, 0.0_f32), (9.5, 1.3), (6.0, 2.4)]
        .into_iter()
        .map(|(speed, phase)| {
            let level = if still {
                0.3
            } else {
                0.25 + 0.75 * (seconds * speed + phase).sin().abs()
            };
            let alpha = if playing { 1.0 } else { 0.45 };
            container(Space::new().width(2.5).height(10.0 * level))
                .style(move |_: &Theme| container::Style {
                    background: Some(iced::Background::Color(Color { a: alpha, ..ink })),
                    border: iced::Border {
                        radius: 1.0.into(),
                        ..iced::Border::default()
                    },
                    ..container::Style::default()
                })
                .into()
        })
        .collect();
    let eq = container(
        Row::with_children(bars)
            .spacing(1.5)
            .align_y(Alignment::End)
            .height(10),
    )
    .height(Length::Fill)
    .align_y(Alignment::Center);
    let mut items: Vec<Element<'_, Message>> = vec![dot, eq.into()];
    if !compact {
        let title = if let Some(track) = track.filter(|_| bar.media_open) {
            let film = track
                .url
                .as_deref()
                .is_some_and(meridian_shell::player::is_video_url);
            if film {
                meridian_config::words::t("Now Watching").to_string()
            } else {
                meridian_config::words::t("Now Playing").to_string()
            }
        } else if let Some(track) = track {
            if track.title.chars().count() > PILL_TITLE {
                let short: String = track.title.chars().take(PILL_TITLE - 1).collect();
                format!("{}…", short.trim_end())
            } else {
                track.title.clone()
            }
        } else {
            meridian_config::words::t("Media Player").to_string()
        };
        let arrow = symbols::handle(
            if bar.media_open {
                Symbol::ChevronUp
            } else {
                Symbol::ChevronDown
            },
            12,
            crate::style::rgb(ink),
        );
        items.push(text(title).size(11).color(ink).into());
        items.push(image(arrow).width(12).height(12).into());
    }
    if bar.rtl {
        items.reverse();
    }
    let content = Row::with_children(items)
        .spacing(if compact { 6 } else { 7 })
        .align_y(Alignment::Center);
    let islands = look.top_bar == TopBarStyle::Islands;
    let pill: Element<'_, Message> = button(content)
        .height(24)
        .padding(iced::Padding::from([
            0,
            if compact {
                7
            } else if islands {
                4
            } else {
                10
            },
        ]))
        .style(move |_, s| {
            let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
            // On islands the island is the pill; elsewhere a soft pill of
            // its own.
            let a = match (islands, hover) {
                (true, false) => 0.0,
                (true, true) | (false, false) => 0.12,
                (false, true) => 0.2,
            };
            button::Style {
                background: Some(iced::Background::Color(Color { a, ..ink })),
                text_color: ink,
                // A thin ring in the theme's colour, as in your picture
                // (on islands the island has its own edge).
                border: iced::Border {
                    radius: 12.0.into(),
                    color: Color {
                        a: 0.45,
                        ..look.accent
                    },
                    width: if islands { 0.0 } else { 1.0 },
                },
                ..button::Style::default()
            }
        })
        // Nothing playing yet: the click opens the Library.
        .on_press(if track.is_some() {
            Message::MediaClick
        } else {
            Message::MediaLibrary
        })
        .into();
    let pill = iced::widget::mouse_area(pill).on_right_press(Message::MediaMenu);
    Some(if islands && !compact {
        // Its own island (as the spec asks), upright on both sides.
        bar.islands(vec![(pill.into(), 4)], false, false)
    } else {
        pill.into()
    })
}

/// News from the media notes folder (the shelf opened or closed, Stop &
/// Close).
fn media_notes() -> impl futures_util::Stream<Item = ()> {
    let dir = crate::media_shelf::notes_dir();
    if let Some(d) = &dir {
        let _ = std::fs::create_dir_all(d);
    }
    meridian_shell::watch::files(dir.into_iter().collect(), Duration::from_secs(600))
}

impl Bar {
    /// The outline colour of island number `index` (None: no outline).
    /// Outlined islands alternate the theme's two accents.
    fn island_edge(&self, index: usize) -> Option<Color> {
        let look = self.look;
        look.island_outline.then_some(if index.is_multiple_of(2) {
            look.accent
        } else {
            look.accent_2
        })
    }

    /// A row of islands, side by side, in the chosen shape: `items` are each
    /// island's contents and number. `straight_left` / `straight_right`: the
    /// row's outer side is upright instead of slanted (the bar's ends,
    /// parallelograms only, like your picture).
    fn islands<'a>(
        &'a self,
        items: Vec<(Element<'a, Message>, usize)>,
        straight_left: bool,
        straight_right: bool,
    ) -> Element<'a, Message> {
        use crate::bar_style::{Side, JOINT_GAP, OUTLINE, SKEW, STRAIGHT};
        use meridian_config::appearance::{IslandShape, TopBarStyle};
        let look = self.look;
        let shape = look.island_shape;
        let fill = look.bar_background;
        if shape != IslandShape::Parallelogram {
            let radius = crate::bar_style::radius(TopBarStyle::Islands, shape);
            let boxes: Vec<Element<'a, Message>> = items
                .into_iter()
                .map(|(content, index)| {
                    let edge = self.island_edge(index);
                    container(content)
                        .padding(iced::Padding::from([0, 12]))
                        .height(Length::Fill)
                        .align_y(Alignment::Center)
                        .style(move |t: &Theme| container::Style {
                            border: iced::Border {
                                radius: radius.into(),
                                color: edge.unwrap_or(Color::TRANSPARENT),
                                width: if edge.is_some() { OUTLINE } else { 0.0 },
                            },
                            ..look.bar()(t)
                        })
                        .into()
                })
                .collect();
            return Row::with_children(boxes)
                .spacing(ISLAND_GAP)
                .align_y(Alignment::Center)
                .into();
        }

        // Parallelograms: an end piece, each island's middle, a shared
        // slanted joint between neighbours, and an end piece.
        let rgb = |c: Color| {
            (
                (c.r * 255.0).round() as u8,
                (c.g * 255.0).round() as u8,
                (c.b * 255.0).round() as u8,
            )
        };
        let colour_key = |index: usize| {
            if look.island_outline {
                1 + index % 2
            } else {
                0
            }
        };
        let h = look.bar_height;
        let picture = |key: (u8, usize, usize), width: u32, draw: &dyn Fn() -> Vec<u8>| {
            let handle = self
                .ends
                .borrow_mut()
                .entry(key)
                .or_insert_with(|| image::Handle::from_rgba(width, h, draw()))
                .clone();
            Element::from(image(handle).width(width as f32).height(h as f32))
        };
        let end = |left: bool, straight: bool, index: usize| {
            let edge = self.island_edge(index);
            let kind = match (left, straight) {
                (true, false) => 0,
                (false, false) => 1,
                (true, true) => 2,
                (false, true) => 3,
            };
            let width = if straight { STRAIGHT } else { SKEW };
            picture(
                (kind, colour_key(index), 0),
                width,
                &|| match (straight, edge) {
                    (true, _) => {
                        crate::bar_style::straight_end(left, h, rgb(fill), fill.a, edge.map(rgb))
                    }
                    (false, Some(c)) => {
                        crate::bar_style::slanted_end_outlined(left, h, rgb(fill), fill.a, rgb(c))
                    }
                    (false, None) => crate::bar_style::slanted_end(left, h, rgb(fill), fill.a),
                },
            )
        };
        let joint = |a: usize, b: usize| {
            let side = |index: usize| Side {
                fill: rgb(fill),
                alpha: fill.a,
                edge: self.island_edge(index).map(rgb),
            };
            picture((4, colour_key(a), colour_key(b)), SKEW + JOINT_GAP, &|| {
                crate::bar_style::slanted_joint(h, side(a), side(b))
            })
        };
        let line = |c: Color| {
            container(Space::new())
                .width(Length::Fill)
                .height(OUTLINE)
                .style(move |_: &Theme| container::Style {
                    background: Some(iced::Background::Color(c)),
                    ..container::Style::default()
                })
        };
        let middle = |content: Element<'a, Message>, index: usize| -> Element<'a, Message> {
            let inner = container(content)
                .padding(iced::Padding::from([0, 4]))
                .height(Length::Fill)
                .align_y(Alignment::Center);
            let body: Element<'a, Message> = match self.island_edge(index) {
                // The lines are laid over the island (a stack takes its size
                // from its first layer), so they never make it wider.
                Some(c) => container(iced::widget::stack![
                    crate::snap::snap(inner),
                    iced::widget::Column::with_children(vec![
                        line(c).into(),
                        Space::new().height(Length::Fill).into(),
                        line(c).into(),
                    ])
                    .height(Length::Fill),
                ])
                .height(Length::Fill)
                .style(move |_: &Theme| container::Style {
                    background: Some(iced::Background::Color(fill)),
                    ..container::Style::default()
                })
                .into(),
                None => inner.style(move |t: &Theme| look.bar()(t)).into(),
            };
            // A whole number of pixels wide, so the pieces meet without a
            // seam.
            crate::snap::snap(body).into()
        };
        let indices: Vec<usize> = items.iter().map(|(_, i)| *i).collect();
        let (Some(&first), Some(&last)) = (indices.first(), indices.last()) else {
            return Space::new().into();
        };
        let mut pieces = vec![end(true, straight_left, first)];
        for (n, (content, index)) in items.into_iter().enumerate() {
            if n > 0 {
                pieces.push(joint(indices[n - 1], index));
            }
            pieces.push(middle(content, index));
        }
        pieces.push(end(false, straight_right, last));
        Row::with_children(pieces).align_y(Alignment::Center).into()
    }
}

// ----------------------------------------------------------- status feeds
// Each is a never-ending stream; iced runs it in the background.

/// Read again when NetworkManager announces a change (D100), and once a
/// minute in case.
fn network_feed() -> impl futures_util::Stream<Item = NetState> {
    use futures_util::StreamExt;
    iced::stream::channel(4, async |mut out| {
        let conn = loop {
            match zbus::Connection::system().await {
                Ok(c) => break c,
                Err(_) => tokio::time::sleep(network::EVERY).await,
            }
        };
        let mut news = std::pin::pin!(meridian_shell::watch::system_bus(
            "org.freedesktop.NetworkManager",
            Duration::from_secs(60),
        ));
        let mut last = None;
        while news.next().await.is_some() {
            let now = network::read(&conn).await;
            if last != Some(now) {
                last = Some(now);
                let _ = out.try_send(now);
            }
        }
    })
}

/// Read again when the sound service reports a change (D100), and every
/// half minute in case.
fn sound_feed() -> impl futures_util::Stream<Item = Option<SoundState>> {
    use futures_util::StreamExt;
    iced::stream::channel(4, async |mut out| {
        let mut news = std::pin::pin!(meridian_shell::watch::sound(Duration::from_secs(30)));
        let mut last: Option<Option<SoundState>> = None;
        while news.next().await.is_some() {
            let now = sound::read().await;
            if last != Some(now) {
                last = Some(now);
                let _ = out.try_send(now);
            }
        }
    })
}

/// Read again when UPower announces a change (D100), and every two
/// minutes in case.
fn battery_feed() -> impl futures_util::Stream<Item = Option<BatteryState>> {
    use futures_util::StreamExt;
    iced::stream::channel(4, async |mut out| {
        let conn = zbus::Connection::system().await.ok();
        let mut news = std::pin::pin!(meridian_shell::watch::system_bus(
            "org.freedesktop.UPower",
            Duration::from_secs(120),
        ));
        let mut last = None;
        while news.next().await.is_some() {
            let now = match &conn {
                Some(c) => battery::read(c).await,
                None => None,
            };
            if last != Some(now) {
                last = Some(now);
                let _ = out.try_send(now);
            }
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

/// The small red count on the Messages icon.
fn badge<'a>(n: usize) -> Element<'a, Message> {
    let red = Color::from_rgb8(0xE5, 0x48, 0x4D);
    container(
        text(if n > 9 {
            "9+".to_string()
        } else {
            n.to_string()
        })
        .size(9)
        .color(Color::WHITE),
    )
    .padding([0, 4])
    .style(move |_: &iced::Theme| container::Style {
        background: Some(iced::Background::Color(red)),
        border: iced::Border {
            radius: 7.0.into(),
            ..iced::Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

/// Unread direct messages (home computers: the home network service,
/// Milestone 17; organization computers: work chat, Milestone 18, or the
/// made-up conversations when IT set no chat server). One source is kept
/// open; it fetches news in the background when the chat service says
/// something changed, and the count is worked out again only then (D100;
/// before, the whole book was fetched every two seconds).
fn unread_feed() -> impl futures_util::Stream<Item = (usize, meridian_messages::Presence)> {
    use futures_util::StreamExt;
    use meridian_messages::{MessageSource, Presence};
    // The count, and my status (for the sound, D77).
    fn count(s: &dyn MessageSource) -> (usize, Presence) {
        (meridian_messages::badge(s), s.presence(&s.me().id))
    }
    iced::stream::channel(4, async |mut out| loop {
        let source = tokio::task::spawn_blocking(meridian_shell::home_source::HomeSource::open_mine)
        .await
        .ok()
        .flatten();
        let Some(mut source) = source else {
            // No chat service (yet), or the made-up conversations: look
            // now and then.
            let n = tokio::task::spawn_blocking(|| {
                meridian_messages::mock::store_dir()
                    .and_then(|d| meridian_messages::mock::MockSource::open(&d).ok())
                    .map_or((0, Presence::Active), |s| count(&s))
            })
            .await
            .unwrap_or((0, Presence::Active));
            let _ = out.try_send(n);
            tokio::time::sleep(Duration::from_secs(10)).await;
            continue;
        };
        let _ = out.try_send(count(&source));
        let mut news = std::pin::pin!(meridian_shell::home_source::news());
        while news.next().await.is_some() {
            if source.refresh() {
                let _ = out.try_send(count(&source));
            }
        }
    })
}

fn subscription(bar: &Bar) -> Subscription<Message> {
    let mut subs = vec![
        Subscription::run(desktops::events).map(Message::Desktops),
        Subscription::run(network_feed).map(Message::Net),
        Subscription::run(sound_feed).map(Message::Sound),
        Subscription::run(battery_feed).map(Message::Battery),
        Subscription::run(clock_feed).map(Message::Clock),
        Subscription::run(meridian_shell::remote_help::feed).map(Message::Remote),
        Subscription::run(busy_feed),
        Subscription::run(crate::style::appearance_changes).map(|()| Message::Restyle),
    ];
    // Unread messages are only checked while messaging is on (D67).
    if bar.look.messages {
        subs.push(Subscription::run(unread_feed).map(|(n, mine)| Message::Unread(n, mine)));
    }
    subs.push(Subscription::run(meridian_shell::mpris::feed).map(Message::Media));
    subs.push(Subscription::run(media_notes).map(|()| Message::MediaNotes));
    // The media pill's bars move only while a song plays.
    let pill_moves = bar.media.as_ref().is_some_and(|t| {
        t.status == meridian_shell::mpris::Status::Playing
            && bar.media_hidden.as_deref() != Some(t.player.as_str())
    }) && !bar.reduce_motion;
    if pill_moves {
        subs.push(iced::time::every(Duration::from_millis(100)).map(|_| Message::Tick));
    }
    // Redraw smoothly only while a pill pulses.
    if bar.pills.clone().animating(Instant::now()) {
        subs.push(iced::time::every(Duration::from_millis(16)).map(|_| Message::Tick));
    }
    Subscription::batch(subs)
}

/// The top bar, on `screen` (D96) or, without one, where the compositor
/// puts it.
pub fn run(screen: Option<String>) -> anyhow::Result<()> {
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
            helper: None,
            pointer_x: 0.0,
            unread: 0,
            unread_known: false,
            remote: None,
            remote_dialog: None,
            icons: RefCell::new(HashMap::new()),
            slants: RefCell::new(HashMap::new()),
            ends: RefCell::new(HashMap::new()),
            media: None,
            media_hidden: crate::media_shelf::hidden(),
            media_open: false,
            media_ready: crate::media_shelf::is_ready(),
            media_cover: None,
            reduce_motion: crate::media_shelf::reduce_motion(),
            started: Instant::now(),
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
            start_mode: crate::screens::start_mode(screen.as_deref()),
            ..LayerShellSettings::default()
        },
        default_font: crate::style::font(),
        ..Settings::default()
    })
    .run()
    .map_err(|e| anyhow::anyhow!("top bar: {e}"))
}
