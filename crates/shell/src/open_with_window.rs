//! The "Open with" window (your answer, D74):
//! `meridian-shell open-with [--file NAME] [--selected ID] --app ID NAME…`.
//!
//! Lists the apps that can open the file; the person clicks one and
//! **Open**. "Always use this app for this kind of file" makes it the usual
//! app. Prints the app's id (and `always`) and exits with 0; **Cancel** or
//! Escape exits with 1. Started by Nexus and by `meridian-portal`, which
//! open the app (see `meridian_shell::open_with`).

use std::io::Write;

use iced::widget::{button, checkbox, column, container, text, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::to_layer_message;

use crate::panel;
use meridian_shell::style::{over, solid, Look};
use meridian_config::words::t;

/// What the window was asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    pub file: Option<String>,
    /// (id, name)
    pub apps: Vec<(String, String)>,
    pub selected: Option<String>,
}

pub fn request(args: &[String]) -> Request {
    let mut r = Request::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--file" => {
                r.file = args.get(i + 1).cloned();
                i += 2;
            }
            "--selected" => {
                r.selected = args.get(i + 1).cloned();
                i += 2;
            }
            "--app" => {
                if let (Some(id), Some(name)) = (args.get(i + 1), args.get(i + 2)) {
                    // The same app twice (two launchers): listed once.
                    if !r.apps.iter().any(|(_, n)| n == name) {
                        r.apps.push((id.clone(), name.clone()));
                    }
                }
                i += 3;
            }
            _ => i += 1,
        }
    }
    // The usual app is picked to start with; else the first.
    if !r.apps.iter().any(|(id, _)| Some(id) == r.selected.as_ref()) {
        r.selected = r.apps.first().map(|(id, _)| id.clone());
    }
    r
}

/// The window's output for a choice.
pub fn answer(id: &str, always: bool) -> String {
    if always {
        format!("{id}\nalways\n")
    } else {
        format!("{id}\n")
    }
}

struct Pick {
    look: Look,
    rtl: bool,
    request: Request,
    selected: Option<String>,
    always: bool,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Select(String),
    Always(bool),
    Open,
    Cancel,
}

fn update(p: &mut Pick, message: Message) -> Task<Message> {
    match message {
        Message::Select(id) => p.selected = Some(id),
        Message::Always(on) => p.always = on,
        Message::Open => {
            if let Some(id) = &p.selected {
                let mut out = std::io::stdout().lock();
                let _ = out.write_all(answer(id, p.always).as_bytes());
                let _ = out.flush();
                std::process::exit(0);
            }
        }
        Message::Cancel => std::process::exit(1),
        _ => {}
    }
    Task::none()
}

fn action(look: Look, label: &str, msg: Option<Message>, primary: bool) -> Element<'_, Message> {
    button(text(label).size(14))
        .padding([9, 18])
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if primary {
                    over(
                        look.accent,
                        if hover { 0.85 } else { 1.0 },
                        solid(look.surface),
                    )
                } else {
                    over(
                        look.ink,
                        if hover { 0.14 } else { 0.07 },
                        solid(look.surface),
                    )
                })),
                text_color: if primary { look.on_accent } else { look.text },
                border: Border {
                    radius: 8.0.into(),
                    color: if primary {
                        look.accent
                    } else {
                        over(look.line, look.line.a, solid(look.surface))
                    },
                    width: 1.0,
                },
                ..button::Style::default()
            }
        })
        .on_press_maybe(msg)
        .into()
}

fn app_row<'a>(look: Look, id: &'a str, name: &'a str, on: bool) -> Element<'a, Message> {
    button(text(name).size(14))
        .padding([9, 12])
        .width(Length::Fill)
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if on {
                    over(look.accent, 0.22, solid(look.surface))
                } else if hover {
                    over(look.ink, 0.08, solid(look.surface))
                } else {
                    Color::TRANSPARENT
                })),
                text_color: look.text,
                border: Border {
                    radius: 8.0.into(),
                    color: if on { look.accent } else { Color::TRANSPARENT },
                    width: 1.0,
                },
                ..button::Style::default()
            }
        })
        .on_press(Message::Select(id.to_string()))
        .into()
}

fn view(p: &Pick) -> Element<'_, Message> {
    let look = p.look;
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..look.font
    };
    let r = &p.request;
    let mut card = column![text(t("Open with")).size(18).font(bold).color(look.text)].spacing(12);
    if let Some(file) = &r.file {
        card = card.push(text(file).size(14).color(look.text_2));
    }
    let mut list = Column::new().spacing(2);
    for (id, name) in &r.apps {
        list = list.push(app_row(look, id, name, p.selected.as_ref() == Some(id)));
    }
    card = card.push(meridian_shell::style::scroll(look, list).height(Length::Shrink));
    card = card.push(
        checkbox(p.always)
            .label(t("Always use this app for this kind of file"))
            .size(16)
            .text_size(13)
            .on_toggle(Message::Always),
    );
    let mut buttons = vec![
        action(look, t("Cancel"), Some(Message::Cancel), false),
        action(
            look,
            t("Open"),
            p.selected.as_ref().map(|_| Message::Open),
            true,
        ),
    ];
    if p.rtl {
        buttons.reverse();
    }
    let mut bar: Vec<Element<'_, Message>> = vec![Space::new().width(Length::Fill).into()];
    bar.extend(buttons);
    if p.rtl {
        bar.reverse();
    }
    card = card.push(
        Row::with_children(bar)
            .spacing(10)
            .align_y(Alignment::Center),
    );
    container(
        container(card)
            .padding(22)
            .width(420)
            .max_height(560)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(solid(look.surface))),
                border: Border {
                    radius: look.radius.into(),
                    color: meridian_shell::style::strong_line(look),
                    width: 1.5,
                },
                text_color: Some(look.text),
                ..container::Style::default()
            }),
    )
    .center(Length::Fill)
    .into()
}

fn subscription(_: &Pick) -> Subscription<Message> {
    iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(named),
            ..
        }) => match named {
            iced::keyboard::key::Named::Escape => Some(Message::Cancel),
            iced::keyboard::key::Named::Enter => Some(Message::Open),
            _ => None,
        },
        _ => None,
    })
}

pub fn run(args: &[String]) -> anyhow::Result<()> {
    let request = request(args);
    if request.apps.is_empty() {
        anyhow::bail!("no apps to choose from");
    }
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    iced_layershell::application(
        move || {
            (
                Pick {
                    look,
                    rtl,
                    selected: request.selected.clone(),
                    request: request.clone(),
                    always: false,
                },
                Task::none(),
            )
        },
        || "meridian-open-with".to_owned(),
        update,
        view,
    )
    .style(|_: &Pick, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Pick| Theme::Dark)
    .subscription(subscription)
    .settings(panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("open with window: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reads_the_apps_and_the_usual_one() {
        let r = request(&args(&[
            "--file",
            "Report.pdf",
            "--selected",
            "okular",
            "--app",
            "brave",
            "Brave",
            "--app",
            "okular",
            "Okular",
        ]));
        assert_eq!(r.file.as_deref(), Some("Report.pdf"));
        assert_eq!(r.apps.len(), 2);
        assert_eq!(r.selected.as_deref(), Some("okular"));
        // An unknown usual app: the first is picked.
        let r = request(&args(&[
            "--selected",
            "gone",
            "--app",
            "brave",
            "Brave",
            "--app",
            "com.brave",
            "Brave",
        ]));
        assert_eq!(r.apps.len(), 1);
        assert_eq!(r.selected.as_deref(), Some("brave"));
    }

    #[test]
    fn answers_with_the_choice() {
        assert_eq!(answer("vlc", false), "vlc\n");
        assert_eq!(answer("vlc", true), "vlc\nalways\n");
    }
}
