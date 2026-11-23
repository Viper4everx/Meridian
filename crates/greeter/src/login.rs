//! The sign-in screen, shown by greetd (Debian's sign-in service) before
//! anyone has signed in.
//!
//! greetd does the actual checking. This screen asks for the password, sends
//! it to greetd over greetd's socket, and asks greetd to start the Meridian
//! session if it is right. The password goes nowhere else and is never
//! written down.

use std::os::unix::net::UnixStream;

use greetd_ipc::codec::SyncCodec;
use greetd_ipc::{AuthMessageType, ErrorType, Request, Response};
use iced::widget::{button, column, container, pick_list, row, text, text_input, Space};
use iced::{Alignment, Color, Element, Length, Task, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;

use crate::style::Palette;
use crate::users::{self, User};

/// The program greetd starts after a successful sign-in.
const SESSION: &str = "meridian-session";

/// Why signing in did not work, in words for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInError {
    WrongPassword,
    /// greetd said something else went wrong (for example an expired
    /// account); its own explanation is kept.
    Other(String),
}

impl std::fmt::Display for SignInError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SignInError::WrongPassword => {
                f.write_str("That password is not right. Please try again.")
            }
            SignInError::Other(why) => write!(f, "Could not sign in: {why}"),
        }
    }
}

/// Talks to greetd: check the password and, if right, start the session.
///
/// Generic over the connection (`S`) so tests can use a fake greetd.
pub fn sign_in<S: std::io::Read + std::io::Write>(
    stream: &mut S,
    login: &str,
    password: &str,
) -> Result<(), SignInError> {
    let io = |e: greetd_ipc::codec::Error| SignInError::Other(e.to_string());
    let mut request = Request::CreateSession {
        username: login.to_owned(),
    };
    loop {
        request.write_to(stream).map_err(io)?;
        match Response::read_from(stream).map_err(io)? {
            Response::AuthMessage {
                auth_message_type,
                auth_message: _,
            } => {
                request = Request::PostAuthMessageResponse {
                    response: match auth_message_type {
                        AuthMessageType::Secret => Some(password.to_owned()),
                        AuthMessageType::Visible => Some(login.to_owned()),
                        AuthMessageType::Info | AuthMessageType::Error => None,
                    },
                };
            }
            Response::Success => {
                if matches!(request, Request::StartSession { .. }) {
                    return Ok(());
                }
                request = Request::StartSession {
                    cmd: vec![SESSION.to_owned()],
                    env: Vec::new(),
                };
            }
            Response::Error {
                error_type,
                description,
            } => {
                // End the attempt so the next one starts cleanly.
                let _ = Request::CancelSession.write_to(stream);
                let _ = Response::read_from(stream);
                return Err(match error_type {
                    ErrorType::AuthError => SignInError::WrongPassword,
                    ErrorType::Error => SignInError::Other(description),
                });
            }
        }
    }
}

fn sign_in_with_greetd(login: String, password: String) -> Result<(), SignInError> {
    let path = std::env::var("GREETD_SOCK")
        .map_err(|_| SignInError::Other("not started by greetd".into()))?;
    let mut stream = UnixStream::connect(path).map_err(|e| SignInError::Other(e.to_string()))?;
    sign_in(&mut stream, &login, &password)
}

// ------------------------------------------------------------ the screen

struct Login {
    palette: Palette,
    os_name: String,
    users: Vec<User>,
    selected: Option<User>,
    password: String,
    error: Option<String>,
    busy: bool,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Choose(User),
    Password(String),
    Submit,
    Finished(Result<(), SignInError>),
    Restart,
    ShutDown,
}

pub fn run() -> anyhow::Result<()> {
    iced_layershell::application(boot, namespace, update, view)
        .style(|_: &Login, theme: &Theme| iced::theme::Style {
            background_color: Color::BLACK,
            text_color: theme.palette().text,
        })
        .theme(|_: &Login| Theme::Dark)
        .settings(Settings {
            layer_settings: LayerShellSettings {
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                layer: Layer::Overlay,
                exclusive_zone: -1,
                size: None,
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                start_mode: StartMode::Active,
                ..LayerShellSettings::default()
            },
            ..Settings::default()
        })
        .run()
        .map_err(|e| anyhow::anyhow!("sign-in screen: {e}"))
}

fn namespace() -> String {
    "meridian-login".into()
}

fn boot() -> (Login, Task<Message>) {
    let users = users::all();
    let selected = users.first().cloned();
    (
        Login {
            palette: Palette::load(),
            os_name: os_name(),
            users,
            selected,
            password: String::new(),
            error: None,
            busy: false,
        },
        crate::style::focus_password(),
    )
}

/// The operating system's name, from /etc/os-release (set from
/// image/branding.toml when the image is built).
pub fn os_name() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.strip_prefix("PRETTY_NAME=")
                    .map(|v| v.trim_matches('"').to_owned())
            })
        })
        .unwrap_or_default()
}

fn update(state: &mut Login, message: Message) -> Task<Message> {
    match message {
        Message::Choose(user) => {
            state.selected = Some(user);
            state.error = None;
            Task::none()
        }
        Message::Password(p) => {
            state.password = p;
            Task::none()
        }
        Message::Submit => {
            let (Some(user), false) = (state.selected.clone(), state.busy) else {
                return Task::none();
            };
            if state.password.is_empty() {
                return Task::none();
            }
            state.busy = true;
            state.error = None;
            // Rust concept: `std::mem::take` moves the password out and
            // leaves an empty string behind, so no copy lingers in the
            // screen's state.
            let password = std::mem::take(&mut state.password);
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || sign_in_with_greetd(user.login, password))
                        .await
                        .unwrap_or_else(|e| Err(SignInError::Other(e.to_string())))
                },
                Message::Finished,
            )
        }
        Message::Finished(result) => {
            state.busy = false;
            match result {
                // greetd starts the session; this screen's job is done.
                Ok(()) => iced::exit(),
                Err(err) => {
                    state.error = Some(err.to_string());
                    crate::style::focus_password()
                }
            }
        }
        Message::Restart => {
            let _ = std::process::Command::new("systemctl")
                .arg("reboot")
                .status();
            Task::none()
        }
        Message::ShutDown => {
            let _ = std::process::Command::new("systemctl")
                .arg("poweroff")
                .status();
            Task::none()
        }
        _ => Task::none(),
    }
}

fn view(state: &Login) -> Element<'_, Message> {
    let p = state.palette;
    let mut card = column![
        text(&state.os_name).size(15).color(p.text_3),
        text("Sign in").size(26).color(p.text),
    ]
    .spacing(6);

    if state.users.len() > 1 {
        card = card.push(
            pick_list(state.users.clone(), state.selected.clone(), Message::Choose)
                .width(Length::Fill)
                .padding(10),
        );
    } else if let Some(user) = &state.selected {
        card = card
            .push(Space::new().height(8))
            .push(text(&user.name).size(18).color(p.text_2));
    }

    let mut password = text_input("Password", &state.password)
        .id(crate::style::PASSWORD_FIELD)
        .secure(true)
        .padding(12)
        .size(16)
        .style(p.input());
    if !state.busy {
        password = password
            .on_input(Message::Password)
            .on_submit(Message::Submit);
    }
    let sign_in = button(
        text(if state.busy {
            "Signing in…"
        } else {
            "Sign in"
        })
        .size(16)
        .width(Length::Fill)
        .align_x(Alignment::Center),
    )
    .padding(12)
    .width(Length::Fill)
    .style(p.primary())
    .on_press_maybe((!state.busy && !state.password.is_empty()).then_some(Message::Submit));

    card = card
        .push(Space::new().height(14))
        .push(password)
        .push(sign_in)
        .spacing(10);
    if let Some(error) = &state.error {
        card = card.push(text(error).size(14).color(p.red));
    }

    let power = row![
        button(text("Restart").size(14))
            .padding([8, 14])
            .style(p.secondary())
            .on_press(Message::Restart),
        button(text("Shut down").size(14))
            .padding([8, 14])
            .style(p.secondary())
            .on_press(Message::ShutDown),
    ]
    .spacing(8);

    let centre = container(container(card).padding(28).width(380).style(p.card()))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    let content = column![
        centre,
        container(power).padding(24).align_right(Length::Fill)
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    // The selected person's own wallpaper.
    let who = state.selected.as_ref().map(|u| u.login.as_str());
    crate::style::backdrop(p, crate::style::wallpaper(who, 0.0), content.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read, Write};

    /// A pretend greetd: answers with prepared responses and records what
    /// it was sent.
    struct FakeGreetd {
        replies: Cursor<Vec<u8>>,
        sent: Vec<u8>,
    }

    impl FakeGreetd {
        fn new(responses: &[Response]) -> Self {
            let mut buf = Vec::new();
            for r in responses {
                r.write_to(&mut buf).unwrap_or_else(|e| panic!("{e}"));
            }
            Self {
                replies: Cursor::new(buf),
                sent: Vec::new(),
            }
        }

        fn requests(&self) -> Vec<Request> {
            let mut reader = Cursor::new(self.sent.clone());
            let mut out = Vec::new();
            while let Ok(r) = Request::read_from(&mut reader) {
                out.push(r);
            }
            out
        }
    }

    impl Read for FakeGreetd {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.replies.read(buf)
        }
    }

    impl Write for FakeGreetd {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.sent.write(buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn right_password_starts_the_session() {
        let mut greetd = FakeGreetd::new(&[
            Response::AuthMessage {
                auth_message_type: AuthMessageType::Secret,
                auth_message: "Password: ".into(),
            },
            Response::Success,
            Response::Success,
        ]);
        assert_eq!(sign_in(&mut greetd, "amina", "secret"), Ok(()));
        let sent = greetd.requests();
        assert_eq!(sent.len(), 3);
        assert!(matches!(&sent[0], Request::CreateSession { username } if username == "amina"));
        assert!(
            matches!(&sent[1], Request::PostAuthMessageResponse { response: Some(p) } if p == "secret")
        );
        assert!(
            matches!(&sent[2], Request::StartSession { cmd, .. } if cmd == &vec![SESSION.to_owned()])
        );
    }

    #[test]
    fn wrong_password_is_reported_and_the_attempt_cancelled() {
        let mut greetd = FakeGreetd::new(&[
            Response::AuthMessage {
                auth_message_type: AuthMessageType::Secret,
                auth_message: "Password: ".into(),
            },
            Response::Error {
                error_type: ErrorType::AuthError,
                description: "pam failed".into(),
            },
            Response::Success,
        ]);
        assert_eq!(
            sign_in(&mut greetd, "amina", "nope"),
            Err(SignInError::WrongPassword)
        );
        assert!(matches!(
            greetd.requests().last(),
            Some(Request::CancelSession)
        ));
    }

    #[test]
    fn information_messages_get_an_empty_answer() {
        let mut greetd = FakeGreetd::new(&[
            Response::AuthMessage {
                auth_message_type: AuthMessageType::Info,
                auth_message: "Your password expires soon".into(),
            },
            Response::AuthMessage {
                auth_message_type: AuthMessageType::Secret,
                auth_message: "Password: ".into(),
            },
            Response::Success,
            Response::Success,
        ]);
        assert_eq!(sign_in(&mut greetd, "amina", "secret"), Ok(()));
        let sent = greetd.requests();
        assert!(matches!(
            &sent[1],
            Request::PostAuthMessageResponse { response: None }
        ));
    }

    #[test]
    fn other_errors_keep_greetds_explanation() {
        let mut greetd = FakeGreetd::new(&[
            Response::Error {
                error_type: ErrorType::Error,
                description: "account expired".into(),
            },
            Response::Success,
        ]);
        assert_eq!(
            sign_in(&mut greetd, "amina", "x"),
            Err(SignInError::Other("account expired".into()))
        );
    }
}
