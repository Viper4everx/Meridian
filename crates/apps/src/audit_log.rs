//! Audit Log (blueprint 7.4, Milestone 10): what happened on this
//! organization computer, for auditors only. See
//! docs/architecture/milestone-10.md.
//!
//! The log lives in the system service (`meridian-daemon system`), out of
//! reach of the person being recorded. This window asks it to unlock (polkit
//! then asks for an auditor's password, decision D32), shows the records
//! newest first, adds new ones as they arrive, checks the hash chain and
//! exports a CSV copy to Downloads. Opening, checking and exporting are
//! all recorded by the service itself.

use std::time::Duration;

use iced::widget::{button, column, container, text, text_input, Column, Space};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Subscription, Task, Theme,
};
use meridian_audit::table::{Mark, Row};
use meridian_audit::{Category, Integrity, Record};
use meridian_shell::style::Look;

use meridian_audit::client::{AUDIT_PATH as PATH, BUS_NAME};
use meridian_config::words::{t, tf, word};
const INTERFACE: &str = "org.meridian.Audit1";

/// How many records are loaded when the window opens.
const FIRST_LOAD: u32 = 5_000;
/// How often new records are looked for if no `RecordAdded` signal came.
const REFRESH: Duration = Duration::from_secs(60);
/// Rows drawn at most (the search narrows them further).
const MAX_SHOWN: usize = 1_000;
/// Narrower than this, Details folds under the Action.
const NARROW: f32 = 900.0;

#[derive(Debug, Clone, PartialEq)]
enum Stage {
    Checking,
    /// Personal computers record nothing (decision D15).
    Personal,
    /// Waiting for the password prompt.
    Unlocking,
    /// The password was refused or the prompt closed.
    Locked(String),
    Open,
}

struct App {
    look: Look,
    rtl: bool,
    stage: Stage,
    rows: Vec<Row>,
    last_seq: u64,
    category: Option<Category>,
    /// The "Important" view: everyday things are hidden (D79).
    important: bool,
    query: String,
    width: f32,
    /// The result of Verify or Export: text, good news?
    note: Option<(String, bool)>,
    offset: i64,
}

#[derive(Debug, Clone)]
enum Message {
    Status(Result<(String, u64), String>),
    Unlock,
    Unlocked(Result<(), String>),
    Loaded(Result<Vec<Record>, String>),
    Tick,
    Count(Result<(String, u64), String>),
    Category(Option<Category>),
    Important,
    Query(String),
    Verify,
    Verified(Result<Integrity, String>),
    Export,
    Exported(Result<String, String>),
    Resized(iced::Size),
}

// ---------------------------------------------------------------------------
// Times: stored in UTC, shown in local time.

/// Days since 1970-01-01 for a calendar date (Howard Hinnant's method).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

const MONTHS: [&str; 12] = [
    word("Jan"),
    word("Feb"),
    word("Mar"),
    word("Apr"),
    word("May"),
    word("Jun"),
    word("Jul"),
    word("Aug"),
    word("Sep"),
    word("Oct"),
    word("Nov"),
    word("Dec"),
];

/// "2026-11-19T13:05:33Z" in a time zone `offset` seconds from UTC, as
/// "19 Nov 2026 14:05:33". Unreadable times are shown as stored.
pub fn local_time(utc: &str, offset: i64) -> String {
    local_time_with(utc, offset, meridian_config::clock::clock_24h())
}

/// [`local_time`] with the clock style given (`h24`: 24-hour, D98).
pub fn local_time_with(utc: &str, offset: i64, h24: bool) -> String {
    let parse = || -> Option<i64> {
        let (date, time) = utc.strip_suffix('Z')?.split_once('T')?;
        let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
        let (y, m, day) = (d.next()??, d.next()??, d.next()??);
        let mut t = time.split(':').map(|p| p.parse::<i64>().ok());
        let (h, min, s) = (t.next()??, t.next()??, t.next()??);
        Some(days_from_civil(y, m, day) * 86_400 + h * 3600 + min * 60 + s)
    };
    let Some(secs) = parse() else {
        return utc.to_string();
    };
    let local = secs + offset;
    let (y, m, d) = meridian_audit::time::civil_from_days(local.div_euclid(86_400));
    let day_secs = local.rem_euclid(86_400);
    format!(
        "{d} {} {y} {}",
        t(MONTHS[(m as usize).clamp(1, 12) - 1]),
        meridian_config::clock::time_text_seconds(
            (day_secs / 3600) as u32,
            (day_secs % 3600 / 60) as u32,
            (day_secs % 60) as u32,
            h24,
        )
    )
}

/// The export's file name: "Audit log 2026-11-19.csv" (local date).
pub fn export_name(now: i64, offset: i64) -> String {
    let (y, m, d) = meridian_audit::time::civil_from_days((now + offset).div_euclid(86_400));
    format!("Audit log {y:04}-{m:02}-{d:02}.csv")
}

fn local_offset() -> i64 {
    let out = std::process::Command::new("date").arg("+%z").output();
    let text = out
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let (sign, rest) = match text.as_bytes().first() {
        Some(b'+') => (1, &text[1..]),
        Some(b'-') => (-1, &text[1..]),
        _ => return 0,
    };
    let h: i64 = rest.get(..2).and_then(|v| v.parse().ok()).unwrap_or(0);
    let m: i64 = rest.get(2..4).and_then(|v| v.parse().ok()).unwrap_or(0);
    sign * (h * 3600 + m * 60)
}

// ---------------------------------------------------------------------------
// The system service.

async fn call<B>(method: &str, body: &B) -> Result<zbus::Message, String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let conn = connection().await?;
    conn.call_method(Some(BUS_NAME), PATH, Some(INTERFACE), method, body)
        .await
        .map_err(plain_error)
}

/// One connection for the whole window: the service remembers the unlock
/// by connection, so every call must use the same one.
async fn connection() -> Result<zbus::Connection, String> {
    static CONN: tokio::sync::OnceCell<zbus::Connection> = tokio::sync::OnceCell::const_new();
    CONN.get_or_try_init(|| async { zbus::Connection::system().await })
        .await
        .cloned()
        .map_err(|e| e.to_string())
}

/// The service's refusals, in plain words.
fn plain_error(e: zbus::Error) -> String {
    match e {
        zbus::Error::MethodError(name, _, _) if name.as_str().ends_with("AccessDenied") => {
            t("Only an auditor's password opens the audit log.").to_string()
        }
        other => tf(
            "The audit service did not answer ({other}).",
            &[("other", &other)],
        ),
    }
}

/// Purpose and number of records (no password needed).
async fn status() -> Result<(String, u64), String> {
    let reply = call("Status", &()).await?;
    let json: String = reply.body().deserialize().map_err(|e| e.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    Ok((
        value["purpose"].as_str().unwrap_or("personal").to_string(),
        value["records"].as_u64().unwrap_or(0),
    ))
}

async fn records(after: u64, max: u32) -> Result<Vec<Record>, String> {
    let reply = call("Records", &(after, max)).await?;
    let json: String = reply.body().deserialize().map_err(|e| e.to_string())?;
    serde_json::from_str(&json).map_err(|e| e.to_string())
}

async fn verify() -> Result<Integrity, String> {
    let reply = call("Verify", &()).await?;
    let json: String = reply.body().deserialize().map_err(|e| e.to_string())?;
    serde_json::from_str(&json).map_err(|e| e.to_string())
}

/// Asks the service for the CSV and saves it in Downloads. Answers the
/// saved file's name.
async fn export(name: String) -> Result<String, String> {
    let dir = meridian_shell::folders::downloads().ok_or(t("no home folder"))?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut path = dir.join(&name);
    let stem = name.trim_end_matches(".csv").to_string();
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}).csv"));
        n += 1;
    }
    let file = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or(name);
    let reply = call("ExportCsv", &(file.as_str(),)).await?;
    let csv: String = reply.body().deserialize().map_err(|e| e.to_string())?;
    std::fs::write(&path, csv).map_err(|e| e.to_string())?;
    Ok(file)
}

// ---------------------------------------------------------------------------

impl App {
    fn add(&mut self, mut records: Vec<Record>) {
        records.sort_by_key(|r| std::cmp::Reverse(r.seq));
        if let Some(newest) = records.first() {
            self.last_seq = self.last_seq.max(newest.seq);
        }
        let mut new: Vec<Row> = records
            .iter()
            .filter(|r| self.rows.first().is_none_or(|top| r.seq > top.seq))
            .map(Row::from_record)
            .collect();
        new.extend(std::mem::take(&mut self.rows));
        self.rows = new;
    }
}

fn update(a: &mut App, message: Message) -> Task<Message> {
    match message {
        Message::Status(Ok((purpose, _))) => {
            if purpose == "organization" {
                a.stage = Stage::Unlocking;
                return Task::perform(
                    async { call("Open", &()).await.map(|_| ()) },
                    Message::Unlocked,
                );
            }
            a.stage = Stage::Personal;
        }
        Message::Status(Err(e)) => a.stage = Stage::Locked(e),
        Message::Unlock => {
            a.stage = Stage::Unlocking;
            return Task::perform(
                async { call("Open", &()).await.map(|_| ()) },
                Message::Unlocked,
            );
        }
        Message::Unlocked(Ok(())) => {
            a.stage = Stage::Open;
            return Task::perform(records(0, FIRST_LOAD), Message::Loaded);
        }
        Message::Unlocked(Err(e)) => a.stage = Stage::Locked(e),
        Message::Loaded(Ok(list)) => a.add(list),
        Message::Loaded(Err(e)) => a.note = Some((e, false)),
        Message::Tick => {
            if a.stage == Stage::Open {
                return Task::perform(status(), Message::Count);
            }
        }
        Message::Count(Ok((_, count))) => {
            if count > a.last_seq {
                return Task::perform(records(a.last_seq, FIRST_LOAD), Message::Loaded);
            }
        }
        Message::Count(Err(_)) => {}
        Message::Category(c) => {
            a.category = c;
            a.important = false;
        }
        Message::Important => {
            a.category = None;
            a.important = true;
        }
        Message::Query(q) => a.query = q,
        Message::Verify => {
            a.note = Some((t("Checking every record…").into(), true));
            return Task::perform(verify(), Message::Verified);
        }
        Message::Verified(Ok(integrity)) => {
            let ok = integrity.is_intact();
            let text = match &integrity {
                Integrity::Intact { records } => tf(
                    "The log is intact: all {records} records check out.",
                    &[("records", &records)],
                ),
                _ => tf(
                    "The log was changed outside Meridian: {v1}",
                    &[("v1", &(integrity.describe()))],
                ),
            };
            a.note = Some((text, ok));
            // The check itself was recorded; show it.
            return Task::perform(records(a.last_seq, FIRST_LOAD), Message::Loaded);
        }
        Message::Verified(Err(e)) => a.note = Some((e, false)),
        Message::Export => {
            let name = export_name(meridian_audit::time::now_secs(), a.offset);
            return Task::perform(export(name), Message::Exported);
        }
        Message::Exported(Ok(file)) => {
            a.note = Some((
                tf(
                    "Saved to Downloads as \u{201c}{file}\u{201d}",
                    &[("file", &file)],
                ),
                true,
            ));
            return Task::perform(records(a.last_seq, FIRST_LOAD), Message::Loaded);
        }
        Message::Exported(Err(e)) => a.note = Some((e, false)),
        Message::Resized(size) => a.width = size.width,
    }
    Task::none()
}

fn bold() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    }
}

fn chip<'a>(look: Look, label: &'a str, on: bool, press: Message) -> Element<'a, Message> {
    button(text(label).size(12))
        .padding(iced::Padding::from([5, 10]))
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if on {
                    look.accent
                } else if hover {
                    look.surface_3
                } else {
                    look.surface_2
                })),
                text_color: if on { look.on_accent } else { look.text },
                border: Border {
                    radius: 12.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .on_press(press)
        .into()
}

/// One table line; `parts` in reading order, mirrored for right-to-left.
fn line<'a>(rtl: bool, mut parts: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    if rtl {
        parts.reverse();
    }
    iced::widget::Row::with_children(parts)
        .spacing(12)
        .align_y(Alignment::Start)
        .into()
}

fn table(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let narrow = a.width < NARROW;
    let cell = |s: String, w: f32, c: Color| -> Element<'_, Message> {
        container(text(s).size(13).color(c)).width(w).into()
    };
    let head = |s: &'static str, w: Length| -> Element<'_, Message> {
        container(text(s).size(12).font(bold()).color(look.text_2))
            .width(w)
            .into()
    };
    let mut header = vec![
        head(t("Time"), Length::Fixed(160.0)),
        head(t("User"), Length::Fixed(90.0)),
        head(t("Category"), Length::Fixed(100.0)),
        head(t("Action"), Length::Fill),
    ];
    if !narrow {
        header.push(head(t("Details"), Length::FillPortion(2)));
    }
    let mut list = Column::new().spacing(0);
    let mut shown = 0;
    let rows = a.rows.iter().filter(|r| !(a.important && r.everyday));
    for r in rows.filter(|r| r.shown(a.category, &a.query)) {
        if shown == MAX_SHOWN {
            break;
        }
        shown += 1;
        let tint = match r.mark {
            Mark::Plain => None,
            Mark::Admin => Some(look.amber),
            Mark::Deletion => Some(look.red),
        };
        let action_color = tint.unwrap_or(look.text);
        let mut action: Column<'_, Message> =
            column![text(r.action.clone()).size(13).color(action_color)];
        if narrow && !r.details.is_empty() {
            action = action.push(text(r.details.clone()).size(12).color(look.text_2));
        }
        let mut parts = vec![
            cell(local_time(&r.time, a.offset), 160.0, look.text_2),
            cell(r.user.clone(), 90.0, look.text),
            cell(r.category.label().to_string(), 100.0, look.text_2),
            container(action).width(Length::Fill).into(),
        ];
        if !narrow {
            parts.push(
                container(text(r.details.clone()).size(13).color(look.text_2))
                    .width(Length::FillPortion(2))
                    .into(),
            );
        }
        // Amber or red rows get a bar on their leading edge too.
        let bar = container(Space::new())
            .width(3)
            .height(18)
            .style(move |_: &Theme| container::Style {
                background: tint.map(Background::Color),
                ..container::Style::default()
            });
        let mut with_bar: Vec<Element<'_, Message>> = vec![bar.into(), line(a.rtl, parts)];
        if a.rtl {
            with_bar.reverse();
        }
        list = list.push(
            container(
                iced::widget::Row::with_children(with_bar)
                    .spacing(8)
                    .align_y(Alignment::Center),
            )
            .padding(iced::Padding::from([7, 8]))
            .style(move |_: &Theme| container::Style {
                border: Border {
                    color: look.line,
                    width: 0.0,
                    radius: 0.0.into(),
                },
                ..container::Style::default()
            }),
        );
        list = list.push(container(Space::new()).height(1).width(Length::Fill).style(
            move |_: &Theme| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.06,
                    ..look.ink
                })),
                ..container::Style::default()
            },
        ));
    }
    if shown == 0 {
        list = list.push(
            container(text(t("No records match")).size(14).color(look.text_2))
                .padding(24)
                .width(Length::Fill)
                .align_x(Alignment::Center),
        );
    }
    let header_line = container(line(a.rtl, {
        let mut h = vec![Space::new().width(3).into()];
        h.extend(header);
        h
    }))
    .padding(iced::Padding::from([8, 8]));
    container(column![header_line, meridian_shell::style::scroll(look, list).height(Length::Fill)])
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            border: Border {
                color: look.line,
                width: 1.0,
                radius: look.radius.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A full-window message (locked, personal computer).
fn notice<'a>(look: Look, title: &'a str, body: String, retry: bool) -> Element<'a, Message> {
    let mut col = column![
        text(title).size(20).font(bold()).color(look.text),
        text(body).size(14).color(look.text_2),
    ]
    .spacing(10)
    .align_x(Alignment::Center)
    .max_width(460);
    if retry {
        col = col.push(
            button(text(t("Unlock")).size(14))
                .padding(iced::Padding::from([8, 18]))
                .style(look.primary())
                .on_press(Message::Unlock),
        );
    }
    container(col).center(Length::Fill).into()
}

fn view(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let body: Element<'_, Message> = match &a.stage {
        Stage::Checking | Stage::Unlocking => notice(
            look,
            t("Audit Log"),
            t("An auditor's password is needed to open the audit log. Opening it is recorded.")
                .into(),
            false,
        ),
        Stage::Personal => notice(
            look,
            t("Nothing is recorded here"),
            t("This is a personal computer: Meridian keeps no audit log on it.").into(),
            false,
        ),
        Stage::Locked(why) => notice(look, t("Audit log locked"), why.clone(), true),
        Stage::Open => {
            let mut top = vec![
                text(t("Audit Log"))
                    .size(20)
                    .font(bold())
                    .color(look.text)
                    .into(),
                Space::new().width(Length::Fill).into(),
                button(text(t("Verify integrity")).size(13))
                    .padding(iced::Padding::from([7, 14]))
                    .style(look.secondary())
                    .on_press(Message::Verify)
                    .into(),
                button(text(t("Export")).size(13))
                    .padding(iced::Padding::from([7, 14]))
                    .style(look.primary())
                    .on_press(Message::Export)
                    .into(),
            ];
            if a.rtl {
                top.reverse();
            }
            let mut page = Column::new().spacing(12).push(
                iced::widget::Row::with_children(top)
                    .spacing(8)
                    .align_y(Alignment::Center),
            );
            if let Some((note, good)) = &a.note {
                page = page.push(text(note.clone()).size(13).color(if *good {
                    look.green
                } else {
                    look.red
                }));
            }
            let search = text_input(t("Search the log…"), &a.query)
                .on_input(Message::Query)
                .size(14)
                .padding(9);
            let mut chips: Vec<Element<'_, Message>> = vec![
                chip(look, t("Important"), a.important, Message::Important),
                chip(
                    look,
                    t("All"),
                    a.category.is_none() && !a.important,
                    Message::Category(None),
                ),
            ];
            for c in Category::ALL {
                chips.push(chip(
                    look,
                    c.label(),
                    a.category == Some(c),
                    Message::Category(Some(c)),
                ));
            }
            if a.rtl {
                chips.reverse();
            }
            page = page
                .push(search)
                .push(iced::widget::Row::with_children(chips).spacing(6).wrap())
                .push(table(a));
            container(page).padding(20).height(Length::Fill).into()
        }
    };
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.dark)),
            text_color: Some(look.text),
            ..container::Style::default()
        })
        .into()
}

/// News of added records (the service's `RecordAdded` signal, D100),
/// with a slow check in case one is missed.
fn audit_news() -> impl iced::futures::Stream<Item = ()> {
    meridian_shell::watch::interface(meridian_shell::watch::Bus::System, INTERFACE, REFRESH)
}

fn subscription(a: &App) -> Subscription<Message> {
    let resized = iced::event::listen_with(|event, _status, _window| match event {
        iced::Event::Window(iced::window::Event::Opened { size, .. })
        | iced::Event::Window(iced::window::Event::Resized(size)) => Some(Message::Resized(size)),
        _ => None,
    });
    if a.stage == Stage::Open {
        Subscription::batch([
            resized,
            Subscription::run(audit_news).map(|_| Message::Tick),
        ])
    } else {
        resized
    }
}

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let look = Look::load();
    let rtl = meridian_shell::style::is_rtl();
    let offset = local_offset();
    iced::application(
        move || {
            (
                App {
                    look,
                    rtl,
                    stage: Stage::Checking,
                    rows: Vec::new(),
                    last_seq: 0,
                    category: None,
                    important: true,
                    query: String::new(),
                    width: 1000.0,
                    note: None,
                    offset,
                },
                Task::perform(status(), Message::Status),
            )
        },
        update,
        view,
    )
    .title(|_: &App| t("Audit Log").to_string())
    .theme(move |_: &App| look.theme())
    .style(|_: &App, t: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: t.palette().text,
    })
    .default_font(look.font)
    .subscription(subscription)
    .window(iced::window::Settings {
        // See-through themes, with blur behind (D88).
        transparent: true,
        size: iced::Size::new(1040.0, 700.0),
        // Never smaller than the narrow layout needs.
        min_size: Some(iced::Size::new(640.0, 420.0)),
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: "meridian-audit-log".into(),
            ..Default::default()
        },
        ..iced::window::Settings::default()
    })
    .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_shown_in_local_time_with() {
        assert_eq!(
            local_time_with("2026-11-19T13:05:33Z", 3600, true),
            "19 Nov 2026 14:05:33"
        );
        // Across midnight and a year.
        assert_eq!(
            local_time_with("2026-12-31T23:30:00Z", 3600, true),
            "1 Jan 2027 00:30:00"
        );
        assert_eq!(
            local_time_with("2026-03-01T00:10:00Z", -3600, true),
            "28 Feb 2026 23:10:00"
        );
        assert_eq!(local_time_with("garbage", 0, true), "garbage");
        // 12-hour, the default (D98).
        assert_eq!(
            local_time_with("2026-11-19T13:05:33Z", 3600, false),
            "19 Nov 2026 2:05:33 PM"
        );
    }

    #[test]
    fn exports_are_named_by_the_local_date() {
        // 2026-11-19 23:30 UTC is already the 20th an hour east.
        let secs = days_from_civil(2026, 11, 19) * 86_400 + 23 * 3600 + 1800;
        assert_eq!(export_name(secs, 0), "Audit log 2026-11-19.csv");
        assert_eq!(export_name(secs, 3600), "Audit log 2026-11-20.csv");
    }
}
