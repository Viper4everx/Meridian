//! `meridian-calendar`: Meridian's Calendar (blueprint section 1,
//! Milestone 14): a full month view and a day panel where events are added
//! and deleted. Events are kept on this computer and shared with the top
//! bar's Clock panel (`meridian_shell::calendar_store`, decision D42).
//!
//! Opened from the drawer and the Clock panel's expand button
//! (`meridian-calendar --month YYYY-MM` opens on that month).

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use iced::keyboard::{key::Named, Key};
use iced::widget::{
    button, checkbox, column, container, row, text, text_input, Column, Row, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use meridian_config::words::{t, tf, word};
use meridian_shell::calendar_store::{self as store, Event};
use meridian_shell::dates::{self, Day, MONTHS};
use meridian_shell::style::{over, solid, Look};
use meridian_shell::symbols::{self, Symbol};

/// Below this width the day panel goes under the month (window-sizes.md).
const NARROW: f32 = 760.0;
const PANEL_W: f32 = 300.0;
const TITLE_FIELD: &str = "calendar-title";

/// Full weekday names, Monday first (the grid's header).
const WEEKDAYS: [&str; 7] = [
    word("Mon"),
    word("Tue"),
    word("Wed"),
    word("Thu"),
    word("Fri"),
    word("Sat"),
    word("Sun"),
];

#[derive(Default)]
struct Form {
    title: String,
    all_day: bool,
    start: String,
    end: String,
    note: String,
    problem: Option<String>,
}

struct Calendar {
    look: Look,
    rtl: bool,
    file: Option<PathBuf>,
    events: Vec<Event>,
    /// When the file was last read (to notice changes from elsewhere).
    stamp: Option<SystemTime>,
    today: Day,
    shown: (i32, u8),
    selected: Day,
    /// The add-event form, while open.
    form: Option<Form>,
    width: f32,
}

#[derive(Debug, Clone)]
enum Message {
    Month(i32),
    Today,
    Select(Day),
    OpenForm,
    Title(String),
    AllDay(bool),
    Start(String),
    End(String),
    Note(String),
    Save,
    CancelForm,
    Delete(u64),
    Resized(iced::Size),
    Key(Key),
    Tick,
}

impl Calendar {
    fn reload(&mut self) {
        if let Some(f) = &self.file {
            self.events = store::load(f);
            self.stamp = std::fs::metadata(f).and_then(|m| m.modified()).ok();
        }
    }
}

fn update(c: &mut Calendar, message: Message) -> Task<Message> {
    match message {
        Message::Month(step) => c.shown = dates::add_months(c.shown.0, c.shown.1, step),
        Message::Today => {
            c.shown = (c.today.year, c.today.month);
            c.selected = c.today;
        }
        Message::Select(d) => {
            c.selected = d;
            c.shown = (d.year, d.month);
        }
        Message::OpenForm => {
            c.form = Some(Form {
                start: "09:00".into(),
                end: "10:00".into(),
                ..Form::default()
            });
            return iced::widget::operation::focus(TITLE_FIELD);
        }
        Message::Title(t) => {
            if let Some(f) = &mut c.form {
                f.title = t;
            }
        }
        Message::AllDay(on) => {
            if let Some(f) = &mut c.form {
                f.all_day = on;
            }
        }
        Message::Start(t) => {
            if let Some(f) = &mut c.form {
                f.start = t;
            }
        }
        Message::End(t) => {
            if let Some(f) = &mut c.form {
                f.end = t;
            }
        }
        Message::Note(t) => {
            if let Some(f) = &mut c.form {
                f.note = t;
            }
        }
        Message::Save => {
            let (Some(f), Some(file)) = (&mut c.form, &c.file) else {
                return Task::none();
            };
            match store::check(&f.title, c.selected, f.all_day, &f.start, &f.end, &f.note) {
                Ok(event) => match store::add(file, event) {
                    Ok(_) => {
                        c.form = None;
                        c.reload();
                    }
                    Err(e) => f.problem = Some(tf("Could not save: {e}", &[("e", &e)])),
                },
                Err(why) => f.problem = Some(why.to_string()),
            }
        }
        Message::CancelForm => c.form = None,
        Message::Delete(id) => {
            if let Some(file) = &c.file {
                if let Err(e) = store::delete(file, id) {
                    tracing::warn!("delete event: {e}");
                }
                c.reload();
            }
        }
        Message::Resized(size) => c.width = size.width,
        Message::Key(key) => match key.as_ref() {
            Key::Named(Named::Escape) => c.form = None,
            Key::Named(Named::PageUp) => return update(c, Message::Month(-1)),
            Key::Named(Named::PageDown) => return update(c, Message::Month(1)),
            Key::Named(Named::Enter) if c.form.is_some() => return update(c, Message::Save),
            _ => {}
        },
        Message::Tick => {
            // Events added elsewhere (another Calendar window).
            let stamp = c
                .file
                .as_ref()
                .and_then(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok());
            if stamp != c.stamp {
                c.reload();
            }
            let (today, _) = dates::local(dates::now_secs(), dates::local_offset());
            c.today = today;
        }
    }
    Task::none()
}

fn plain<'a>(look: Look, content: Element<'a, Message>, msg: Message) -> Element<'a, Message> {
    button(content)
        .padding([6, 10])
        .style(move |_, status| button::Style {
            background: Some(Background::Color(over(
                look.ink,
                if status == button::Status::Hovered {
                    0.12
                } else {
                    0.05
                },
                solid(look.surface),
            ))),
            text_color: look.text,
            border: Border {
                radius: 8.0.into(),
                color: look.line,
                width: 1.0,
            },
            ..button::Style::default()
        })
        .on_press(msg)
        .into()
}

fn primary<'a>(look: Look, label: &'a str, msg: Message) -> Element<'a, Message> {
    button(text(label).size(14))
        .padding([7, 16])
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if status == button::Status::Hovered {
                over(look.accent, 0.85, solid(look.surface))
            } else {
                look.accent
            })),
            text_color: look.on_accent,
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press(msg)
        .into()
}

fn symbol(look: Look, s: Symbol, px: u32) -> Element<'static, Message> {
    iced::widget::image(symbols::handle(
        s,
        px * 2,
        meridian_shell::style::rgb(look.text),
    ))
    .width(px as f32)
    .height(px as f32)
    .into()
}

fn month_view(c: &Calendar) -> Element<'_, Message> {
    let look = c.look;
    let (year, month) = c.shown;
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..look.font
    };
    let (back, forward) = if c.rtl {
        (Symbol::Chevron, Symbol::ChevronLeft)
    } else {
        (Symbol::ChevronLeft, Symbol::Chevron)
    };
    let mut head = vec![
        text(format!("{} {year}", t(MONTHS[usize::from(month - 1)])))
            .size(22)
            .font(bold)
            .color(look.text)
            .into(),
        Space::new().width(Length::Fill).into(),
        plain(look, text(t("Today")).size(13).into(), Message::Today),
        plain(look, symbol(look, back, 16), Message::Month(-1)),
        plain(look, symbol(look, forward, 16), Message::Month(1)),
    ];
    if c.rtl {
        head.reverse();
    }
    let busy = store::busy_days(&c.events, year, month);
    let mut names: Vec<Element<'_, Message>> = WEEKDAYS
        .iter()
        .map(|w| {
            container(text(t(w)).size(12).color(look.text_2))
                .center_x(Length::Fill)
                .into()
        })
        .collect();
    if c.rtl {
        names.reverse();
    }
    let mut grid = Column::new()
        .spacing(4)
        .push(Row::with_children(names).spacing(4));
    for week in dates::month_grid(year, month) {
        let mut cells: Vec<Element<'_, Message>> = week
            .iter()
            .map(|&(d, inside)| day_cell(c, d, inside, inside && busy.contains(&d.day)))
            .collect();
        if c.rtl {
            cells.reverse();
        }
        grid = grid.push(Row::with_children(cells).spacing(4).height(Length::Fill));
    }
    column![
        Row::with_children(head)
            .spacing(6)
            .align_y(Alignment::Center),
        grid.height(Length::Fill)
    ]
    .spacing(12)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn day_cell(c: &Calendar, d: Day, inside: bool, busy: bool) -> Element<'_, Message> {
    let look = c.look;
    let selected = d == c.selected;
    let today = d == c.today;
    let number_colour = if selected {
        look.on_accent
    } else if inside {
        look.text
    } else {
        over(look.text_2, 0.6, solid(look.surface))
    };
    let number: Element<'_, Message> =
        container(text(d.day.to_string()).size(14).color(number_colour))
            .width(28)
            .height(28)
            .center_x(28)
            .center_y(28)
            .style(move |_: &Theme| container::Style {
                background: selected.then_some(Background::Color(look.accent)),
                border: Border {
                    radius: 14.0.into(),
                    color: if today && !selected {
                        look.accent
                    } else {
                        Color::TRANSPARENT
                    },
                    width: if today { 1.5 } else { 0.0 },
                },
                ..container::Style::default()
            })
            .into();
    let titles: Vec<Element<'_, Message>> = store::on(&c.events, d)
        .into_iter()
        .take(2)
        .map(|e| {
            text(e.title.clone())
                .size(11)
                .color(look.text_2)
                .wrapping(iced::widget::text::Wrapping::None)
                .into()
        })
        .collect();
    let mut inside_col = Column::new().spacing(2).push(number);
    if busy && c.width >= NARROW {
        inside_col = inside_col.extend(titles);
    } else if busy {
        inside_col = inside_col.push(container(Space::new().width(5).height(5)).style(
            move |_: &Theme| container::Style {
                background: Some(Background::Color(look.accent)),
                border: Border {
                    radius: 3.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            },
        ));
    }
    button(inside_col.align_x(Alignment::Center))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(4)
        .clip(true)
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if status == button::Status::Hovered {
                over(look.ink, 0.08, solid(look.surface_2))
            } else {
                solid(look.surface_2)
            })),
            text_color: look.text,
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press(Message::Select(d))
        .into()
}

fn field<'a>(
    look: Look,
    hint: &'a str,
    value: &'a str,
    on: fn(String) -> Message,
) -> iced::widget::TextInput<'a, Message> {
    text_input(hint, value)
        .on_input(on)
        .on_submit(Message::Save)
        .size(14)
        .padding([7, 10])
        .style(move |_: &Theme, _| text_input::Style {
            background: Background::Color(solid(look.surface_2)),
            border: Border {
                radius: 8.0.into(),
                color: look.line,
                width: 1.0,
            },
            icon: look.text_2,
            placeholder: look.text_2,
            value: look.text,
            selection: over(look.accent, 0.35, solid(look.surface_2)),
        })
}

fn day_panel(c: &Calendar) -> Element<'_, Message> {
    let look = c.look;
    let d = c.selected;
    let weekday = t(WEEKDAYS[usize::from(dates::weekday(d))]);
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..look.font
    };
    let mut col = Column::new().spacing(10).push(
        text(format!(
            "{weekday} {} {}",
            d.day,
            t(MONTHS[usize::from(d.month - 1)])
        ))
        .size(17)
        .font(bold)
        .color(look.text),
    );
    let events = store::on(&c.events, d);
    if events.is_empty() && c.form.is_none() {
        col = col.push(text(t("Nothing planned.")).size(14).color(look.text_2));
    }
    let mut list = Column::new().spacing(6);
    for e in events {
        let mut info = column![
            text(e.title.clone()).size(14).color(look.text),
            text(e.when()).size(12).color(look.text_2),
        ]
        .spacing(2);
        if !e.note.is_empty() {
            info = info.push(text(e.note.clone()).size(12).color(look.text_2));
        }
        let mut parts: Vec<Element<'_, Message>> = vec![
            container(Space::new().width(3).height(Length::Fill))
                .height(36)
                .style(move |_: &Theme| container::Style {
                    background: Some(Background::Color(look.accent)),
                    ..container::Style::default()
                })
                .into(),
            container(info).width(Length::Fill).into(),
            plain(look, symbol(look, Symbol::Trash, 14), Message::Delete(e.id)),
        ];
        if c.rtl {
            parts.reverse();
        }
        list = list.push(
            container(
                Row::with_children(parts)
                    .spacing(10)
                    .align_y(Alignment::Center),
            )
            .padding([6, 8])
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(solid(look.surface_2))),
                border: Border {
                    radius: 8.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }),
        );
    }
    col = col.push(meridian_shell::style::scroll(look, list).height(Length::Shrink));
    match &c.form {
        None => col = col.push(primary(look, t("Add event"), Message::OpenForm)),
        Some(f) => {
            let mut form = Column::new()
                .spacing(8)
                .push(field(look, t("Title"), &f.title, Message::Title).id(TITLE_FIELD))
                .push(
                    checkbox(f.all_day)
                        .label(t("All day"))
                        .on_toggle(Message::AllDay)
                        .size(16)
                        .text_size(14),
                );
            if !f.all_day {
                // Examples the way the clock shows times (D98).
                let (from, to) = if meridian_config::clock::clock_24h() {
                    ("09:00", "10:00")
                } else {
                    ("9:00 AM", "10:00 AM")
                };
                form = form.push(
                    row![
                        column![
                            text(t("Starts")).size(12).color(look.text_2),
                            field(look, from, &f.start, Message::Start)
                        ]
                        .spacing(3),
                        column![
                            text(t("Ends")).size(12).color(look.text_2),
                            field(look, to, &f.end, Message::End)
                        ]
                        .spacing(3),
                    ]
                    .spacing(8),
                );
            }
            form = form.push(field(look, t("Note (optional)"), &f.note, Message::Note));
            if let Some(p) = &f.problem {
                form = form.push(text(p.clone()).size(12).color(look.red));
            }
            let mut buttons = vec![
                Space::new().width(Length::Fill).into(),
                plain(look, text(t("Cancel")).size(14).into(), Message::CancelForm),
                primary(look, t("Save"), Message::Save),
            ];
            if c.rtl {
                buttons.reverse();
            }
            form = form.push(Row::with_children(buttons).spacing(8));
            col = col.push(form);
        }
    }
    col.into()
}

fn view(c: &Calendar) -> Element<'_, Message> {
    let look = c.look;
    let narrow = c.width < NARROW;
    let panel = container(meridian_shell::style::scroll(look, day_panel(c)))
        .padding(14)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(solid(look.surface_2))),
            border: Border {
                radius: 10.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let body: Element<'_, Message> = if narrow {
        // The day panel under the month.
        column![
            container(month_view(c)).height(Length::FillPortion(3)),
            panel.width(Length::Fill).height(Length::FillPortion(2))
        ]
        .spacing(12)
        .into()
    } else {
        let mut parts: Vec<Element<'_, Message>> = vec![
            month_view(c),
            panel.width(PANEL_W).height(Length::Fill).into(),
        ];
        if c.rtl {
            parts.reverse();
        }
        Row::with_children(parts).spacing(14).into()
    };
    container(body)
        .padding(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// The calendar file changing (another Calendar window saved), and once a
/// minute for "today" (D100).
fn calendar_news(file: &Option<PathBuf>) -> impl iced::futures::Stream<Item = ()> {
    meridian_shell::watch::files(file.iter().cloned().collect(), Duration::from_secs(60))
}

fn subscription(c: &Calendar) -> Subscription<Message> {
    let events = iced::event::listen_with(|event, status, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. })
            if status == iced::event::Status::Ignored
                || matches!(key, Key::Named(Named::Escape)) =>
        {
            Some(Message::Key(key))
        }
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(Message::Resized(size)),
        _ => None,
    });
    Subscription::batch([
        events,
        Subscription::run_with(c.file.clone(), calendar_news).map(|_| Message::Tick),
    ])
}

/// `--month 2026-12` → (2026, 12).
fn month_arg() -> Option<(i32, u8)> {
    let args: Vec<String> = std::env::args().collect();
    let i = args.iter().position(|a| a == "--month")?;
    let (y, m) = args.get(i + 1)?.split_once('-')?;
    let m: u8 = m.parse().ok()?;
    (1..=12).contains(&m).then_some((y.parse().ok()?, m))
}

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();
    let look = Look::load();
    let (today, _) = dates::local(dates::now_secs(), dates::local_offset());
    let shown = month_arg().unwrap_or((today.year, today.month));
    iced::application(
        move || {
            let mut c = Calendar {
                look,
                rtl: meridian_shell::style::is_rtl(),
                file: store::location(),
                events: Vec::new(),
                stamp: None,
                today,
                shown,
                selected: if shown == (today.year, today.month) {
                    today
                } else {
                    Day {
                        year: shown.0,
                        month: shown.1,
                        day: 1,
                    }
                },
                form: None,
                width: 1000.0,
            };
            c.reload();
            (c, Task::none())
        },
        update,
        view,
    )
    .title(|_: &Calendar| t("Calendar").to_string())
    .theme(|c: &Calendar| c.look.theme())
    .style(|c: &Calendar, _t: &Theme| iced::theme::Style {
        background_color: c.look.surface,
        text_color: c.look.text,
    })
    .default_font(look.font)
    .subscription(subscription)
    .window(iced::window::Settings {
        // See-through themes, with blur behind (D88).
        transparent: true,
        size: iced::Size::new(1000.0, 680.0),
        // See docs/window-sizes.md: below 760 wide the day panel goes
        // under the month.
        min_size: Some(iced::Size::new(420.0, 560.0)),
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: "meridian-calendar".into(),
            ..Default::default()
        },
        ..iced::window::Settings::default()
    })
    .run()
}
