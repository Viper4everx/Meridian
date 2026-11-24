//! Remote help's questions and its summary (blueprint section 8, Milestone
//! 13): `meridian-shell remote-help`, started by the top bar when IT asks
//! something or a session has just finished. It shows, in the middle of the
//! screen over a dimmed background:
//!
//! - **IT asks to see the screen:** who (with a "Verified IT staff"
//!   badge), the ticket and problem, a plain explanation, Decline / Allow
//!   viewing, and a countdown (it declines itself after 60 seconds).
//! - **IT asks to control:** the same, for the mouse and keyboard.
//! - **The summary** after a session: how long IT viewed and controlled,
//!   the ticket, and where it is kept (Settings → Security).
//!
//! It closes itself when there is nothing left to show. Escape declines;
//! nothing is ever allowed from the keyboard by accident (Enter does
//! nothing).

use std::path::PathBuf;

use iced::widget::{button, column, container, row, text, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::to_layer_message;
use meridian_remote::{duration, By, Outcome, Phase, Status};

use crate::panel;
use meridian_shell::remote_help;
use meridian_shell::style::Look;

const CARD_W: f32 = 460.0;

struct Dialog {
    look: Look,
    rtl: bool,
    status: Option<Status>,
    problem: Option<String>,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Status(Status),
    Answer(&'static str),
    Answered(Option<String>),
    CloseSummary,
    Closed,
    Escape,
}

fn update(d: &mut Dialog, message: Message) -> Task<Message> {
    match message {
        Message::Status(s) => {
            let nothing = !matches!(s.phase, Phase::AskingToView | Phase::AskingToControl)
                && s.summary.is_none();
            d.status = Some(s);
            if nothing {
                return iced::exit();
            }
        }
        Message::Answer(what) => {
            return Task::perform(remote_help::answer(what), Message::Answered);
        }
        Message::Answered(problem) => d.problem = problem,
        Message::CloseSummary => {
            return Task::perform(remote_help::close_summary(), |()| Message::Closed)
        }
        Message::Closed => return iced::exit(),
        Message::Escape => {
            let asking = d
                .status
                .as_ref()
                .is_some_and(|s| matches!(s.phase, Phase::AskingToView | Phase::AskingToControl));
            return if asking {
                Task::done(Message::Answer("decline"))
            } else {
                Task::done(Message::CloseSummary)
            };
        }
        _ => {}
    }
    Task::none()
}

fn bold(look: Look) -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Bold,
        ..look.font
    }
}

/// The green "Verified IT staff" badge (green: healthy status, blueprint).
fn verified<'a>(look: Look) -> Element<'a, Message> {
    container(text("Verified IT staff").size(12).color(look.green))
        .padding([2, 9])
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color {
                a: 0.14,
                ..look.green
            })),
            border: Border {
                radius: 10.0.into(),
                color: Color {
                    a: 0.5,
                    ..look.green
                },
                width: 1.0,
            },
            ..container::Style::default()
        })
        .into()
}

fn action<'a>(look: Look, label: &'a str, msg: Message, primary: bool) -> Element<'a, Message> {
    button(text(label).size(14))
        .padding([9, 18])
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if primary {
                    if hover {
                        Color {
                            a: 0.85,
                            ..look.accent
                        }
                    } else {
                        look.accent
                    }
                } else {
                    Color {
                        a: if hover { 0.14 } else { 0.07 },
                        ..look.ink
                    }
                })),
                text_color: if primary { look.on_accent } else { look.text },
                border: Border {
                    radius: 8.0.into(),
                    color: if primary {
                        Color::TRANSPARENT
                    } else {
                        look.line
                    },
                    width: 1.0,
                },
                ..button::Style::default()
            }
        })
        .on_press(msg)
        .into()
}

fn buttons<'a>(d: &Dialog, mut parts: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    if d.rtl {
        parts.reverse();
    }
    let mut all = vec![Space::new().width(Length::Fill).into()];
    all.extend(parts);
    if d.rtl {
        all.reverse();
    }
    Row::with_children(all)
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
}

fn question<'a>(d: &'a Dialog, s: &'a Status) -> Element<'a, Message> {
    let look = d.look;
    let Some(r) = &s.request else {
        return Space::new().into();
    };
    let control = s.phase == Phase::AskingToControl;
    let title = if control {
        format!("{} asks to control your mouse and keyboard", r.staff)
    } else {
        format!(
            "{} from your IT department wants to see your screen",
            r.staff
        )
    };
    let explain = if control {
        "If you allow it, they can move the pointer, click and type on this \
         computer as if they were you, while you watch. You can take back \
         control, hide your screen or end the session at any time from the \
         orange button at the top of the screen."
    } else {
        "If you allow it, they will see everything on your screen while the \
         session lasts. They can't use your mouse or keyboard unless you allow \
         that separately. You can hide your screen or end the session at any \
         time."
    };
    let left = s.answer_left.unwrap_or(0);
    let mut col = Column::new()
        .spacing(12)
        .push(text(title).size(18).font(bold(look)).color(look.text))
        .push(
            row![
                verified(look),
                text(format!("{} · {}", r.team, r.ticket))
                    .size(13)
                    .color(look.text_2)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .push(
            container(
                column![
                    text("Problem").size(12).color(look.text_2),
                    text(r.problem.clone()).size(14).color(look.text)
                ]
                .spacing(3),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(look.surface_2)),
                border: Border {
                    radius: 8.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }),
        )
        .push(text(explain).size(14).color(look.text_2))
        .push(
            text(if left == 1 {
                "Declines automatically in 1 second".to_string()
            } else {
                format!("Declines automatically in {left} seconds")
            })
            .size(12)
            .color(look.text_2),
        );
    if let Some(p) = &d.problem {
        col = col.push(text(p.clone()).size(12).color(look.red));
    }
    col.push(buttons(
        d,
        vec![
            action(look, "Decline", Message::Answer("decline"), false),
            action(
                look,
                if control {
                    "Allow control"
                } else {
                    "Allow viewing"
                },
                Message::Answer("allow"),
                true,
            ),
        ],
    ))
    .into()
}

fn summary<'a>(d: &'a Dialog, s: &'a meridian_remote::Summary) -> Element<'a, Message> {
    let look = d.look;
    let r = &s.request;
    let (title, lines): (String, Vec<String>) = match s.outcome {
        Outcome::Completed => (
            "Remote help has ended".into(),
            vec![
                format!("{} ({}) · ticket {}", r.staff, r.team, r.ticket),
                format!("Viewed your screen for {}", duration(s.viewed)),
                if s.controlled > 0 {
                    format!(
                        "Controlled your mouse and keyboard for {}",
                        duration(s.controlled)
                    )
                } else {
                    "Never controlled your mouse or keyboard".into()
                },
                match s.ended_by {
                    Some(By::It) => "Ended by IT".into(),
                    _ => "Ended by you".into(),
                },
            ],
        ),
        Outcome::Declined => (
            "Remote help was declined".into(),
            vec![
                format!("{} ({}) · ticket {}", r.staff, r.team, r.ticket),
                if s.ended_by == Some(By::It) {
                    "IT withdrew the request.".into()
                } else {
                    "Your screen was not shared.".into()
                },
            ],
        ),
        Outcome::DeclinedAutomatically => (
            "Remote help was declined automatically".into(),
            vec![
                format!("{} ({}) · ticket {}", r.staff, r.team, r.ticket),
                "Nobody answered within 60 seconds, so your screen was not shared.".into(),
            ],
        ),
    };
    let mut col = Column::new()
        .spacing(8)
        .push(text(title).size(18).font(bold(look)).color(look.text));
    for l in lines {
        col = col.push(text(l).size(14).color(look.text_2));
    }
    col.push(
        text("This session is listed in Settings → Security.")
            .size(12)
            .color(look.text_2),
    )
    .push(Space::new().height(4))
    .push(buttons(
        d,
        vec![action(look, "Close", Message::CloseSummary, true)],
    ))
    .into()
}

fn view(d: &Dialog) -> Element<'_, Message> {
    let look = d.look;
    let card: Element<'_, Message> = match &d.status {
        Some(s) if matches!(s.phase, Phase::AskingToView | Phase::AskingToControl) => {
            question(d, s)
        }
        Some(Status {
            summary: Some(sum), ..
        }) => summary(d, sum),
        _ => Space::new().into(),
    };
    let card = container(card)
        .padding(22)
        .width(CARD_W)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            border: Border {
                radius: look.radius.into(),
                color: meridian_shell::style::strong_line(look),
                width: 1.5,
            },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                offset: iced::Vector::new(0.0, 8.0),
                blur_radius: 28.0,
            },
            text_color: Some(look.text),
            ..container::Style::default()
        });
    container(card)
        .center(Length::Fill)
        .style(|_: &Theme| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.35))),
            ..container::Style::default()
        })
        .into()
}

fn subscription(_: &Dialog) -> Subscription<Message> {
    let keys = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(Message::Escape),
        _ => None,
    });
    Subscription::batch([
        keys,
        Subscription::run(remote_help::feed).map(Message::Status),
    ])
}

fn pid_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("meridian-remote-help.pid"))
}

/// Whether a dialog is already showing (then this one doesn't start).
fn already_open() -> bool {
    let Some(pid) = pid_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| t.trim().parse::<u32>().ok())
    else {
        return false;
    };
    pid != std::process::id()
        && std::fs::read(format!("/proc/{pid}/cmdline"))
            .unwrap_or_default()
            .split(|b| *b == 0)
            .nth(1)
            == Some(&b"remote-help"[..])
}

pub fn run() -> anyhow::Result<()> {
    if already_open() {
        return Ok(());
    }
    if let Some(f) = pid_file() {
        let _ = std::fs::write(f, std::process::id().to_string());
    }
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    let result = iced_layershell::application(
        move || {
            (
                Dialog {
                    look,
                    rtl,
                    status: None,
                    problem: None,
                },
                Task::none(),
            )
        },
        || "meridian-remote-help".to_owned(),
        update,
        view,
    )
    .style(|_: &Dialog, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Dialog| Theme::Dark)
    .subscription(subscription)
    .settings(panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("remote help dialog: {e}"));
    if let Some(f) = pid_file() {
        let _ = std::fs::remove_file(f);
    }
    result
}
