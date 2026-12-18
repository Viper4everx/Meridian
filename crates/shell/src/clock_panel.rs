//! The Clock panel (blueprint 4.10, Milestone 9 part 1): notifications on
//! the left (calendar and system only), a mini calendar on the right. (Its
//! Do not disturb pill is gone: Do not disturb is now a Messages status,
//! your request, D77.) With no notifications it
//! shrinks to the calendar alone. The expand button (top right) opens the
//! full Calendar app; the mini calendar marks days with events and lists the
//! picked day's (Milestone 14, shared with Calendar).

use futures_util::StreamExt;
use iced::widget::{button, column, container, row, text, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};

use crate::dates::{self, Day};
use crate::panel;
use crate::style::Look;
use crate::symbols::{self, Symbol};
use meridian_config::words::{t, tf};

const NOTES_W: f32 = 330.0;
const CELL: f32 = 32.0;
/// The calendar is exactly as wide as its seven day columns, so the month
/// arrows line up with the last column (your request).
const CAL_W: f32 = 7.0 * CELL;
const NAME: &str = "org.meridian.Settings";
const NOTES_PATH: &str = "/org/meridian/Notifications";
const NOTES_IFACE: &str = "org.meridian.Notifications1";

/// (id, app, summary, body, time, kind, has default action)
type NoteRow = (u32, String, String, String, u64, String, bool);

pub(crate) struct Clock {
    look: Look,
    rtl: bool,
    screen_w: f32,
    notes: Vec<NoteRow>,
    today: Day,
    /// The day picked on the mini calendar (its events are listed).
    selected: Day,
    /// Calendar events, shared with the Calendar app (Milestone 14).
    events: Vec<meridian_shell::calendar_store::Event>,
    shown: (i32, u8),
    offset: i64,
    now: u64,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Loaded(Vec<NoteRow>),
    Changed,
    Resized(iced::Size),
    Month(i32),
    Activate(u32),
    Dismiss(u32),
    ClearAll,
    /// A day on the mini calendar was clicked.
    Pick(Day),
    /// The expand button: the full Calendar app.
    OpenCalendar,
    Close,
    Nothing,
}

async fn call<B>(path: &'static str, iface: &'static str, method: &'static str, body: B)
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    let result = async {
        let conn = zbus::Connection::session().await?;
        conn.call_method(Some(NAME), path, Some(iface), method, &body)
            .await?;
        zbus::Result::Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!("{method}: {err}");
    }
}

/// The kept notifications.
async fn load() -> Vec<NoteRow> {
    let result = async {
        let conn = zbus::Connection::session().await?;
        let notes: Vec<NoteRow> = conn
            .call_method(Some(NAME), NOTES_PATH, Some(NOTES_IFACE), "Kept", &())
            .await?
            .body()
            .deserialize()?;
        zbus::Result::Ok(notes)
    }
    .await;
    result.unwrap_or_else(|err| {
        tracing::warn!("notifications: {err}");
        Vec::new()
    })
}

/// A Changed signal from the notifications service.
fn changes() -> impl futures_util::Stream<Item = Message> {
    iced::stream::channel(8, async |mut out| {
        let Ok(conn) = zbus::Connection::session().await else {
            return;
        };
        let Ok(rule) = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .member("Changed")
            .map(|b| b.build())
        else {
            return;
        };
        let Ok(mut stream) = zbus::MessageStream::for_match_rule(rule, &conn, Some(16)).await
        else {
            return;
        };
        while let Some(Ok(message)) = stream.next().await {
            let header = message.header();
            let iface = header
                .interface()
                .map(|i| i.as_str().to_string())
                .unwrap_or_default();
            if iface == NOTES_IFACE {
                let _ = out.try_send(Message::Changed);
            }
        }
    })
}

pub(crate) fn update(c: &mut Clock, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(notes) => {
            c.notes = notes;
            c.now = dates::now_secs();
        }
        Message::Changed => {
            return Task::perform(load(), Message::Loaded);
        }
        // A layer surface can report 0 × 0 before its real size.
        Message::Resized(size) if size.width > 100.0 => c.screen_w = size.width,
        Message::Month(step) => c.shown = dates::add_months(c.shown.0, c.shown.1, step),
        Message::Activate(id) => {
            return Task::batch([
                Task::perform(call(NOTES_PATH, NOTES_IFACE, "Activate", (id,)), |()| {
                    Message::Nothing
                }),
                Task::done(Message::Close),
            ]);
        }
        Message::Dismiss(id) => {
            c.notes.retain(|n| n.0 != id);
            return Task::perform(call(NOTES_PATH, NOTES_IFACE, "Dismiss", (id,)), |()| {
                Message::Nothing
            });
        }
        Message::ClearAll => {
            c.notes.clear();
            return Task::perform(call(NOTES_PATH, NOTES_IFACE, "ClearAll", ()), |()| {
                Message::Nothing
            });
        }
        Message::Pick(d) => c.selected = d,
        Message::OpenCalendar => {
            let (y, m) = c.shown;
            let _ = std::process::Command::new("meridian-calendar")
                .args(["--month", &format!("{y:04}-{m:02}")])
                .spawn();
            return Task::done(Message::Close);
        }
        _ => {}
    }
    Task::none()
}

fn small_button<'a>(
    look: Look,
    content: Element<'a, Message>,
    press: Message,
) -> Element<'a, Message> {
    button(content)
        .padding(iced::Padding::from([4, 8]))
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(Background::Color(Color {
                    a: 0.08,
                    ..look.ink
                })),
            text_color: look.text_2,
            border: Border {
                radius: (look.radius - 4.0).clamp(0.0, 6.0).into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

fn note_view<'a>(c: &'a Clock, n: &'a NoteRow) -> Element<'a, Message> {
    let look = c.look;
    let (id, app, summary, body, time, _, _) = n;
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::DEFAULT
    };
    let top = row![
        text(app.clone()).size(11).color(look.text_2),
        Space::new().width(Length::Fill),
        text(dates::ago(*time, c.now, c.offset))
            .size(11)
            .color(look.text_2),
        small_button(
            look,
            iced::widget::image(symbols::handle(
                Symbol::Close,
                12,
                crate::style::rgb(look.text_2)
            ))
            .width(12)
            .height(12)
            .into(),
            Message::Dismiss(*id),
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let mut lines = column![top, text(summary.clone()).size(13).font(bold)].spacing(2);
    if !body.is_empty() {
        lines = lines.push(
            text(crate::desktop_menu::one_line(body, 90))
                .size(12)
                .color(look.text_2),
        );
    }
    button(lines)
        .width(Length::Fill)
        .padding(10)
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if status == button::Status::Hovered {
                look.surface_3
            } else {
                look.surface_2
            })),
            text_color: look.text,
            border: Border {
                radius: (look.radius - 4.0).clamp(0.0, 6.0).into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press(Message::Activate(*id))
        .into()
}

fn notes_column(c: &Clock) -> Element<'_, Message> {
    let look = c.look;
    let header = row![
        panel::heading(look, t("Notifications")),
        Space::new().width(Length::Fill),
        small_button(look, text(t("Clear all")).size(12).into(), Message::ClearAll),
    ]
    .align_y(Alignment::Center);
    let mut list = Column::new().spacing(6);
    for n in &c.notes {
        list = list.push(note_view(c, n));
    }
    // As tall as the notifications need, scrolling beyond 300 px.
    column![header, container(meridian_shell::style::scroll(look, list)).max_height(300.0)]
        .spacing(8)
        .width(NOTES_W)
        .into()
}

fn calendar(c: &Clock) -> Element<'_, Message> {
    let look = c.look;
    let (year, month) = c.shown;
    let arrow = |symbol: Symbol, step: i32| {
        small_button(
            look,
            iced::widget::image(symbols::handle(symbol, 16, crate::style::rgb(look.text)))
                .width(16)
                .height(16)
                .into(),
            Message::Month(step),
        )
    };
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::DEFAULT
    };
    let title = format!("{} {year}", t(dates::MONTHS[usize::from(month - 1)]));
    let (back, forward) = if c.rtl {
        (Symbol::Chevron, Symbol::ChevronLeft)
    } else {
        (Symbol::ChevronLeft, Symbol::Chevron)
    };
    let header = row![
        text(title).size(14).font(bold),
        Space::new().width(Length::Fill),
        arrow(back, -1),
        arrow(forward, 1),
    ]
    .align_y(Alignment::Center);
    let cell = |content: Element<'static, Message>| -> Element<'static, Message> {
        container(content)
            .width(CELL)
            .height(CELL)
            .center(CELL)
            .into()
    };
    let mut names: Vec<Element<'_, Message>> = dates::WEEKDAYS
        .iter()
        .map(|w| cell(text(t(w)).size(11).color(look.text_2).into()))
        .collect();
    if c.rtl {
        names.reverse();
    }
    let busy = meridian_shell::calendar_store::busy_days(&c.events, year, month);
    let mut grid = Column::new().push(Row::with_children(names));
    for week in dates::month_grid(year, month) {
        let mut days: Vec<Element<'_, Message>> = week
            .iter()
            .map(|(day, in_month)| {
                let today = *day == c.today;
                let color = if today {
                    look.on_accent
                } else if *in_month {
                    look.text
                } else {
                    Color {
                        a: 0.35,
                        ..look.text_2
                    }
                };
                let label: Element<'static, Message> =
                    text(day.day.to_string()).size(12).color(color).into();
                let picked = *day == c.selected && !today;
                let has_events = *in_month && busy.contains(&day.day);
                let inner =
                    container(label)
                        .width(26)
                        .height(26)
                        .center(26)
                        .style(move |_: &Theme| container::Style {
                            background: today.then_some(Background::Color(look.accent)),
                            border: Border {
                                radius: if look.radius <= 1.0 { 0.0 } else { 13.0 }.into(),
                                color: if picked {
                                    look.accent
                                } else {
                                    Color::TRANSPARENT
                                },
                                width: if picked { 1.5 } else { 0.0 },
                            },
                            ..container::Style::default()
                        });
                // A small dot under days with events.
                let dot = container(Space::new().width(4).height(4)).style(move |_: &Theme| {
                    container::Style {
                        background: has_events.then_some(Background::Color(look.accent)),
                        border: Border {
                            radius: 2.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }
                });
                let content: Element<'static, Message> =
                    button(column![inner, dot].spacing(0).align_x(Alignment::Center))
                        .padding(0)
                        .style(|_, _| button::Style::default())
                        .on_press(Message::Pick(*day))
                        .into();
                cell(content)
            })
            .collect();
        if c.rtl {
            days.reverse();
        }
        grid = grid.push(Row::with_children(days));
    }
    // The picked day's events, as in the Calendar app.
    let picked = meridian_shell::calendar_store::on(&c.events, c.selected);
    // Nothing under the month on a day without events (your request).
    let mut list = Column::new().spacing(4);
    for e in picked.iter().take(4) {
        list = list.push(
            row![
                container(Space::new().width(3).height(26)).style(move |_: &Theme| {
                    container::Style {
                        background: Some(Background::Color(look.accent)),
                        ..container::Style::default()
                    }
                }),
                column![
                    text(e.title.clone())
                        .size(12)
                        .color(look.text)
                        .wrapping(iced::widget::text::Wrapping::None),
                    text(e.when()).size(11).color(look.text_2),
                ]
                .spacing(1)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    if picked.len() > 4 {
        list = list.push(
            text(tf("{v1} more in Calendar", &[("v1", &(picked.len() - 4))]))
                .size(11)
                .color(look.text_2),
        );
    }
    column![header, grid, list].spacing(8).width(CAL_W).into()
}

fn width(c: &Clock) -> f32 {
    let inner = if c.notes.is_empty() {
        CAL_W
    } else {
        NOTES_W + 20.0 + CAL_W
    };
    inner + 24.0
}

pub(crate) fn view(c: &Clock) -> Element<'_, Message> {
    let look = c.look;
    // The expand button (the full Calendar app) at the top right
    // (blueprint 4.10).
    let expand = small_button(
        look,
        row![
            iced::widget::image(symbols::handle(
                Symbol::Screen,
                16,
                crate::style::rgb(look.text)
            ))
            .width(14)
            .height(14),
            text(t("Calendar")).size(12).color(look.text)
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        Message::OpenCalendar,
    );
    let mut top_parts: Vec<Element<'_, Message>> =
        vec![Space::new().width(Length::Fill).into(), expand];
    if c.rtl {
        top_parts.reverse();
    }
    let top = Row::with_children(top_parts).align_y(Alignment::Center);
    let body: Element<'_, Message> = if c.notes.is_empty() {
        calendar(c)
    } else {
        let mut parts = vec![notes_column(c), calendar(c)];
        if c.rtl {
            parts.reverse();
        }
        Row::with_children(parts).spacing(20).into()
    };
    let content = column![top, body].spacing(12).into();
    let w = width(c);
    // Centered under the clock when Clock centered is on; otherwise flush
    // with the screen's edge on the clock's side.
    let x = if c.look.clock_centered {
        ((c.screen_w - w) / 2.0).max(0.0)
    } else if c.rtl {
        0.0
    } else {
        (c.screen_w - w).max(0.0)
    };
    panel::layer(
        look,
        panel::frame(look, content, w),
        x,
        Message::Close,
        Message::Nothing,
    )
}

pub(crate) fn subscription(_: &Clock) -> Subscription<Message> {
    let keys = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(Message::Close),
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(Message::Resized(size)),
        _ => None,
    });
    Subscription::batch([keys, Subscription::run(changes)])
}

/// The panel's layer name (the compositor animates it by this name).
pub(crate) const NAMESPACE: &str = "meridian-clock-panel";

/// Opens the panel (at the screen's edge; where the clock was clicked
/// doesn't matter).
pub(crate) fn open(_click_x: f32) -> (Clock, Task<Message>) {
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    let offset = dates::local_offset();
    let now = dates::now_secs();
    let (today, _) = dates::local(now, offset);
    (
        Clock {
            look,
            rtl,
            screen_w: 1280.0,
            notes: Vec::new(),
            today,
            selected: today,
            events: meridian_shell::calendar_store::location()
                .map(|f| meridian_shell::calendar_store::load(&f))
                .unwrap_or_default(),
            shown: (today.year, today.month),
            offset,
            now,
        },
        Task::perform(load(), Message::Loaded),
    )
}
