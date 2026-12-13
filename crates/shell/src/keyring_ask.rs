//! The keyring password window (your request, after D72):
//! `meridian-shell keyring-ask [--title T] [--description D] [--warning W]
//! [--continue LABEL] [--new] [--confirm]`, started by
//! `meridian-keyring-prompter` when an app needs the keyring while it is
//! locked (for example after a fingerprint sign-in).
//!
//! The typed password is written to this program's output (a private pipe
//! to the prompter, never a file) and it exits with 0; **Cancel** or Escape
//! exits with 1. `--new` asks twice (a new password); `--confirm` asks only
//! yes or no.

use std::io::Write;

use iced::widget::{button, column, container, text, text_input, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::to_layer_message;
use zeroize::Zeroize;

use crate::panel;
use meridian_shell::style::{over, solid, Look};
use meridian_config::words::t;

const FIELD: &str = "keyring-password";
const AGAIN: &str = "keyring-password-again";

/// What the window shows (from the keyring's request).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    pub title: String,
    pub description: String,
    pub warning: Option<String>,
    pub continue_label: String,
    pub new_password: bool,
    pub confirm_only: bool,
}

/// Reads the window's arguments; the keyring's own wording is replaced by
/// Meridian's plain wording for the usual case (unlocking).
pub fn request(args: &[String]) -> Request {
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .filter(|v| !v.trim().is_empty())
            .cloned()
    };
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let title = value("--title").unwrap_or_default();
    let mut r = Request {
        title: title.clone(),
        description: value("--description").unwrap_or_default(),
        warning: value("--warning"),
        continue_label: value("--continue").unwrap_or_else(|| "OK".into()),
        new_password: has("--new"),
        confirm_only: has("--confirm"),
    };
    if title == "Unlock Keyring" || title.is_empty() && !r.new_password && !r.confirm_only {
        r.title = t("Unlock your saved passwords").into();
        r.description = t("An app wants to use a password saved in your keyring. \
                         Type your sign-in password to unlock it.")
            .into();
        r.continue_label = t("Unlock").into();
    }
    if r.warning.as_deref() == Some("The unlock password was incorrect") {
        r.warning = Some(t("Incorrect Password, Try Again").into());
    }
    r
}

struct Ask {
    look: Look,
    rtl: bool,
    request: Request,
    password: String,
    again: String,
    problem: Option<String>,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Password(String),
    Again(String),
    Submit,
    Cancel,
}

/// Why the typed passwords can't be used yet (`None`: they can).
pub fn check(request: &Request, password: &str, again: &str) -> Option<&'static str> {
    if request.confirm_only {
        return None;
    }
    if password.is_empty() {
        return Some(t("Type a password first."));
    }
    if request.new_password && password != again {
        return Some(t("The two passwords are different."));
    }
    None
}

fn update(a: &mut Ask, message: Message) -> Task<Message> {
    match message {
        Message::Password(p) => {
            a.password = p;
            a.problem = None;
        }
        Message::Again(p) => {
            a.again = p;
            a.problem = None;
        }
        Message::Submit => {
            if let Some(problem) = check(&a.request, &a.password, &a.again) {
                a.problem = Some(problem.into());
                return Task::none();
            }
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(a.password.as_bytes());
            let _ = out.flush();
            a.password.zeroize();
            a.again.zeroize();
            std::process::exit(0);
        }
        Message::Cancel => std::process::exit(1),
        _ => {}
    }
    Task::none()
}

fn action(look: Look, label: &str, msg: Message, primary: bool) -> Element<'_, Message> {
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
        .on_press(msg)
        .into()
}

fn field<'a>(
    look: Look,
    id: &'static str,
    hint: &'a str,
    value: &'a str,
    on: fn(String) -> Message,
) -> Element<'a, Message> {
    text_input(hint, value)
        .id(id)
        .secure(true)
        .on_input(on)
        .on_submit(Message::Submit)
        .size(15)
        .padding([10, 12])
        .style(move |_: &Theme, _| text_input::Style {
            background: Background::Color(look.surface_2),
            border: Border {
                radius: 8.0.into(),
                color: look.line,
                width: 1.0,
            },
            icon: look.text_2,
            placeholder: look.text_2,
            value: look.text,
            selection: Color {
                a: 0.35,
                ..look.accent
            },
        })
        .into()
}

fn view(a: &Ask) -> Element<'_, Message> {
    let look = a.look;
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..look.font
    };
    let r = &a.request;
    let mut card = column![text(&r.title).size(18).font(bold).color(look.text)].spacing(12);
    if !r.description.is_empty() {
        card = card.push(text(&r.description).size(14).color(look.text_2));
    }
    if !r.confirm_only {
        let hint = if r.new_password {
            t("New password")
        } else {
            t("Password")
        };
        card = card.push(field(look, FIELD, hint, &a.password, Message::Password));
        if r.new_password {
            card = card.push(field(
                look,
                AGAIN,
                t("The same password again"),
                &a.again,
                Message::Again,
            ));
        }
    }
    if let Some(warning) = a.problem.as_deref().or(r.warning.as_deref()) {
        card = card.push(text(warning).size(13).color(look.red));
    }
    let mut buttons = vec![
        action(look, t("Cancel"), Message::Cancel, false),
        action(look, &r.continue_label, Message::Submit, true),
    ];
    if a.rtl {
        buttons.reverse();
    }
    let mut bar: Vec<Element<'_, Message>> = vec![Space::new().width(Length::Fill).into()];
    bar.extend(buttons);
    if a.rtl {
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
            .width(440)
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

fn subscription(_: &Ask) -> Subscription<Message> {
    iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(Message::Cancel),
        _ => None,
    })
}

pub fn run(args: &[String]) -> anyhow::Result<()> {
    let request = request(args);
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    let focus_field = !request.confirm_only;
    iced_layershell::application(
        move || {
            (
                Ask {
                    look,
                    rtl,
                    request: request.clone(),
                    password: String::new(),
                    again: String::new(),
                    problem: None,
                },
                if focus_field {
                    iced::widget::operation::focus(FIELD)
                } else {
                    Task::none()
                },
            )
        },
        || "meridian-keyring-ask".to_owned(),
        update,
        view,
    )
    .style(|_: &Ask, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Ask| Theme::Dark)
    .subscription(subscription)
    .settings(panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("keyring password window: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn unlocking_uses_meridians_words() {
        let r = request(&args(&[
            "--title",
            "Unlock Keyring",
            "--description",
            "An application wants access to the keyring “Login”, but it is locked",
            "--warning",
            "The unlock password was incorrect",
            "--continue",
            "Unlock",
        ]));
        assert_eq!(r.title, "Unlock your saved passwords");
        assert!(r.description.contains("sign-in password"));
        assert_eq!(r.warning.as_deref(), Some("Incorrect Password, Try Again"));
        assert_eq!(r.continue_label, "Unlock");
    }

    #[test]
    fn other_requests_keep_their_words() {
        let r = request(&args(&[
            "--title",
            "New Keyring Password",
            "--description",
            "Choose it.",
            "--continue",
            "Create",
            "--new",
        ]));
        assert_eq!(r.title, "New Keyring Password");
        assert_eq!(r.continue_label, "Create");
        assert!(r.new_password);
    }

    #[test]
    fn passwords_are_checked_before_sending() {
        let unlock = request(&args(&[]));
        assert_eq!(check(&unlock, "", ""), Some("Type a password first."));
        assert_eq!(check(&unlock, "secret", ""), None);
        let new = request(&args(&["--title", "New", "--new"]));
        assert_eq!(
            check(&new, "a1", "a2"),
            Some("The two passwords are different.")
        );
        assert_eq!(check(&new, "a1", "a1"), None);
        let confirm = request(&args(&["--title", "Sure?", "--confirm"]));
        assert_eq!(check(&confirm, "", ""), None);
    }
}
