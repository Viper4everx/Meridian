//! The remote help panel (blueprint section 8, Milestone 13), opened from
//! the orange or red pill on the top bar: who is connected, what they can
//! do right now, a timer, **Take back control** (while IT controls),
//! **Pause: hide my screen** / **Resume**, and **End session**.

use iced::widget::{button, column, container, row, text, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::to_layer_message;
use meridian_remote::{Phase, Status};

use crate::panel;
use meridian_shell::remote_help::{self, clock};
use meridian_shell::style::{over, solid, Look};

const WIDTH: f32 = 340.0;

struct RemotePanel {
    look: Look,
    rtl: bool,
    click_x: f32,
    screen_w: f32,
    status: Option<Status>,
    problem: Option<String>,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Status(Status),
    Answer(&'static str),
    Answered(Option<String>),
    Resized(iced::Size),
    Close,
    Nothing,
}

fn update(p: &mut RemotePanel, message: Message) -> Task<Message> {
    match message {
        Message::Status(s) => {
            // The session ended: nothing left to show here (the summary
            // appears in the middle of the screen).
            let over = s.phase.indicator().is_none();
            p.status = Some(s);
            if over {
                return iced::exit();
            }
        }
        Message::Answer(what) => {
            return Task::perform(remote_help::answer(what), Message::Answered);
        }
        Message::Answered(problem) => p.problem = problem,
        Message::Resized(size) if size.width > 100.0 => p.screen_w = size.width,
        Message::Close => return iced::exit(),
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

/// A line "✓ See your screen" or "✗ Use your mouse and keyboard".
fn can<'a>(look: Look, yes: bool, label: &'a str) -> Element<'a, Message> {
    let (mark, colour) = if yes {
        ("\u{2713}", look.text)
    } else {
        ("\u{2715}", look.text_2)
    };
    row![
        text(mark).size(13).color(colour).width(16),
        text(label).size(13).color(colour)
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

fn wide_button<'a>(
    look: Look,
    label: &'a str,
    msg: Message,
    tint: Option<Color>,
) -> Element<'a, Message> {
    button(
        container(text(label).size(14))
            .center_x(Length::Fill)
            .padding([2, 0]),
    )
    .width(Length::Fill)
    .padding([8, 12])
    .style(move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let base = tint.unwrap_or(look.ink);
        button::Style {
            background: Some(Background::Color(over(
                base,
                match (tint.is_some(), hover) {
                    (true, true) => 0.32,
                    (true, false) => 0.22,
                    (false, true) => 0.14,
                    (false, false) => 0.07,
                },
                solid(look.surface),
            ))),
            text_color: look.text,
            border: Border {
                radius: 8.0.into(),
                color: over(
                    tint.unwrap_or(look.line),
                    tint.map_or(look.line.a, |_| 0.6),
                    solid(look.surface),
                ),
                width: 1.0,
            },
            ..button::Style::default()
        }
    })
    .on_press(msg)
    .into()
}

fn content(p: &RemotePanel) -> Element<'_, Message> {
    let look = p.look;
    let Some(s) = &p.status else {
        return text("…").size(14).color(look.text_2).into();
    };
    let Some(ind) = s.phase.indicator() else {
        return Space::new().into();
    };
    let state_colour = Color::from_rgb8(ind.rgb.0, ind.rgb.1, ind.rgb.2);
    let mut top = vec![
        text("Remote help")
            .size(15)
            .font(bold(look))
            .color(look.text)
            .into(),
        Space::new().width(Length::Fill).into(),
        container(text(ind.label).size(12).color(Color::WHITE))
            .padding([2, 9])
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(state_colour)),
                border: Border {
                    radius: 10.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into(),
    ];
    if p.rtl {
        top.reverse();
    }
    let mut col = Column::new()
        .spacing(10)
        .push(Row::with_children(top).align_y(Alignment::Center));
    if let Some(r) = &s.request {
        col = col.push(
            column![
                row![
                    text(r.staff.clone())
                        .size(14)
                        .font(bold(look))
                        .color(look.text),
                    text(format!("· {}", r.team)).size(13).color(look.text_2)
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                text(format!("Verified IT staff · ticket {}", r.ticket))
                    .size(12)
                    .color(look.green),
                text(r.problem.clone()).size(13).color(look.text_2),
            ]
            .spacing(3),
        );
    }
    col = col
        .push(text("What they can do now").size(12).color(look.text_2))
        .push(can(look, s.phase.sees(), "See your screen"))
        .push(can(look, s.phase.controls(), "Use your mouse and keyboard"))
        .push(
            text(format!("Connected for {}", clock(s.elapsed)))
                .size(13)
                .color(look.text_2),
        );
    if s.phase == Phase::Controlling {
        col = col.push(wide_button(
            look,
            "Take back control",
            Message::Answer("take-back"),
            None,
        ));
    }
    col = col.push(if s.phase == Phase::Paused {
        wide_button(
            look,
            "Resume: show my screen",
            Message::Answer("resume"),
            None,
        )
    } else {
        wide_button(
            look,
            "Pause: hide my screen",
            Message::Answer("pause"),
            None,
        )
    });
    col = col.push(wide_button(
        look,
        "End session",
        Message::Answer("end"),
        Some(look.red),
    ));
    if let Some(problem) = &p.problem {
        col = col.push(text(problem.clone()).size(12).color(look.red));
    }
    col.into()
}

fn view(p: &RemotePanel) -> Element<'_, Message> {
    let x = panel::left(p.click_x, WIDTH, p.screen_w);
    panel::layer(
        p.look,
        // The shared panel frame, but solid: the timer redraws every second
        // (see style::over).
        container(content(p))
            .width(WIDTH)
            .padding(12)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(solid(p.look.surface))),
                border: Border {
                    color: over(p.look.accent, 0.45, solid(p.look.surface)),
                    width: 1.0,
                    radius: p.look.radius.into(),
                },
                text_color: Some(p.look.text),
                ..container::Style::default()
            })
            .into(),
        x,
        Message::Close,
        Message::Nothing,
    )
}

fn subscription(_: &RemotePanel) -> Subscription<Message> {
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
    Subscription::batch([
        keys,
        Subscription::run(remote_help::feed).map(Message::Status),
    ])
}

pub fn run(click_x: f32) -> anyhow::Result<()> {
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    iced_layershell::application(
        move || {
            (
                RemotePanel {
                    look,
                    rtl,
                    click_x,
                    screen_w: 1280.0,
                    status: None,
                    problem: None,
                },
                Task::none(),
            )
        },
        || "meridian-remote-panel".to_owned(),
        update,
        view,
    )
    .style(|_: &RemotePanel, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &RemotePanel| Theme::Dark)
    .subscription(subscription)
    .settings(panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("remote help panel: {e}"))
}
