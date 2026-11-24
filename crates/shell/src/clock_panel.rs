//! The Clock panel (blueprint 4.10, Milestone 9 part 1): notifications on
//! the left (calendar and system only), a mini calendar on the right, a
//! small Do not disturb pill at the top left. With no notifications it
//! shrinks to the calendar alone. The expand button (top right) opens the
//! full Calendar app; the mini calendar marks days with events and lists the
//! picked day's (Milestone 14, shared with Calendar).

use futures_util::StreamExt;
use iced::widget::{button, column, container, row, scrollable, text, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::to_layer_message;

use crate::dates::{self, Day};
use crate::panel;
use crate::style::Look;
use crate::symbols::{self, Symbol};

const NOTES_W: f32 = 330.0;
const CAL_W: f32 = 252.0;
const CELL: f32 = 32.0;
const NAME: &str = "org.meridian.Settings";
const NOTES_PATH: &str = "/org/meridian/Notifications";
const NOTES_IFACE: &str = "org.meridian.Notifications1";
const SETTINGS_PATH: &str = "/org/meridian/Settings";
const SETTINGS_IFACE: &str = "org.meridian.Settings1";

/// (id, app, summary, body, time, kind, has default action)
type NoteRow = (u32, String, String, String, u64, String, bool);

struct Clock {
    look: Look,
    rtl: bool,
    click_x: f32,
    screen_w: f32,
    notes: Vec<NoteRow>,
    dnd: bool,
    today: Day,
    /// The day picked on the mini calendar (its events are listed).
    selected: Day,
    /// Calendar events, shared with the Calendar app (Milestone 14).
    events: Vec<meridian_shell::calendar_store::Event>,
    shown: (i32, u8),
    offset: i64,
    now: u64,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Loaded(Vec<NoteRow>, bool),
    Changed,
    Resized(iced::Size),
    Month(i32),
    Dnd,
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

/// The kept notifications and whether Do not disturb is on.
async fn load() -> (Vec<NoteRow>, bool) {
    let result = async {
        let conn = zbus::Connection::session().await?;
        let notes: Vec<NoteRow> = conn
            .call_method(Some(NAME), NOTES_PATH, Some(NOTES_IFACE), "Kept", &())
            .await?
            .body()
            .deserialize()?;
        let (value, _, _, _): (String, String, bool, i64) = conn
            .call_method(
                Some(NAME),
                SETTINGS_PATH,
                Some(SETTINGS_IFACE),
                "Get",
                &("notifications", "do_not_disturb"),
            )
            .await?
            .body()
            .deserialize()?;
        zbus::Result::Ok((notes, value.trim() == "true"))
    }
    .await;
    result.unwrap_or_else(|err| {
        tracing::warn!("notifications: {err}");
        (Vec::new(), false)
    })
}

/// A Changed signal from the notifications or settings service.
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
            if iface == NOTES_IFACE || iface == SETTINGS_IFACE {
                let _ = out.try_send(Message::Changed);
            }
        }
    })
}

fn update(c: &mut Clock, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(notes, dnd) => {
            c.notes = notes;
            c.dnd = dnd;
            c.now = dates::now_secs();
        }
        Message::Changed => {
            return Task::perform(load(), |(n, d)| Message::Loaded(n, d));
        }
        // A layer surface can report 0 × 0 before its real size.
        Message::Resized(size) if size.width > 100.0 => c.screen_w = size.width,
        Message::Month(step) => c.shown = dates::add_months(c.shown.0, c.shown.1, step),
        Message::Dnd => {
            let value = if c.dnd { "false" } else { "true" };
            c.dnd = !c.dnd;
            return Task::perform(
                call(
                    SETTINGS_PATH,
                    SETTINGS_IFACE,
                    "Set",
                    ("notifications", "do_not_disturb", value),
                ),
                |()| Message::Nothing,
            );
        }
        Message::Activate(id) => {
            return Task::batch([
                Task::perform(call(NOTES_PATH, NOTES_IFACE, "Activate", (id,)), |()| {
                    Message::Nothing
                }),
                iced::exit(),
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
            return iced::exit();
        }
        Message::Close => return iced::exit(),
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
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

fn dnd_pill(c: &Clock) -> Element<'_, Message> {
    let look = c.look;
    let on = c.dnd;
    button(text("Do not disturb").size(12))
        .padding(iced::Padding::from([4, 10]))
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if on {
                Color {
                    a: 0.28,
                    ..look.accent
                }
            } else if status == button::Status::Hovered {
                look.surface_3
            } else {
                look.surface_2
            })),
            text_color: look.text,
            border: Border {
                color: if on { look.accent } else { look.line },
                width: 1.0,
                radius: 12.0.into(),
            },
            ..button::Style::default()
        })
        .on_press(Message::Dnd)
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
                radius: 6.0.into(),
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
        panel::heading(look, "Notifications"),
        Space::new().width(Length::Fill),
        small_button(look, text("Clear all").size(12).into(), Message::ClearAll),
    ]
    .align_y(Alignment::Center);
    let mut list = Column::new().spacing(6);
    for n in &c.notes {
        list = list.push(note_view(c, n));
    }
    // As tall as the notifications need, scrolling beyond 300 px.
    column![header, container(scrollable(list)).max_height(300.0)]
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
    let title = format!("{} {year}", dates::MONTHS[usize::from(month - 1)]);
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
        .map(|w| cell(text(*w).size(11).color(look.text_2).into()))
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
                                radius: 13.0.into(),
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
    let mut list = Column::new().spacing(4);
    if picked.is_empty() {
        list = list.push(text("Nothing planned.").size(12).color(look.text_2));
    }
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
            text(format!("{} more in Calendar", picked.len() - 4))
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

fn view(c: &Clock) -> Element<'_, Message> {
    let look = c.look;
    // Do not disturb at the top left, the expand button (the full Calendar
    // app) at the top right (blueprint 4.10).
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
            text("Calendar").size(12).color(look.text)
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        Message::OpenCalendar,
    );
    let mut top_parts: Vec<Element<'_, Message>> =
        vec![dnd_pill(c), Space::new().width(Length::Fill).into(), expand];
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
    let x = panel::left(c.click_x, w, c.screen_w);
    panel::layer(
        look,
        panel::frame(look, content, w),
        x,
        Message::Close,
        Message::Nothing,
    )
}

fn subscription(_: &Clock) -> Subscription<Message> {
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

pub fn run(click_x: f32) -> anyhow::Result<()> {
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    let offset = dates::local_offset();
    let now = dates::now_secs();
    let (today, _) = dates::local(now, offset);
    iced_layershell::application(
        move || {
            (
                Clock {
                    look,
                    rtl,
                    click_x,
                    screen_w: 1280.0,
                    notes: Vec::new(),
                    dnd: false,
                    today,
                    selected: today,
                    events: meridian_shell::calendar_store::location()
                        .map(|f| meridian_shell::calendar_store::load(&f))
                        .unwrap_or_default(),
                    shown: (today.year, today.month),
                    offset,
                    now,
                },
                Task::perform(load(), |(n, d)| Message::Loaded(n, d)),
            )
        },
        || "meridian-clock-panel".to_owned(),
        update,
        view,
    )
    .style(|_: &Clock, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Clock| Theme::Dark)
    .subscription(subscription)
    .settings(panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("clock panel: {e}"))
}
