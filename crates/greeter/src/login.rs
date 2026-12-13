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
use meridian_config::words::t;

/// The program greetd starts after a successful sign-in.
const SESSION: &str = "meridian-session";

/// Why signing in did not work, in words for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInError {
    WrongPassword,
    /// The "Use fingerprint" attempt failed (Milestone 16).
    FingerNotRecognised,
    /// greetd said something else went wrong (for example an expired
    /// account); its own explanation is kept.
    Other(String),
}

impl std::fmt::Display for SignInError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SignInError::WrongPassword => f.write_str(t("Incorrect Password, Try Again")),
            SignInError::FingerNotRecognised => {
                f.write_str(t("Fingerprint not recognised. Try again, or type your password."))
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
        .map_err(|_| SignInError::Other(t("not started by greetd").into()))?;
    let mut stream = UnixStream::connect(path).map_err(|e| SignInError::Other(e.to_string()))?;
    sign_in(&mut stream, &login, &password)
}

// ------------------------------------------------------------ the screen

struct Login {
    palette: Palette,
    users: Vec<User>,
    selected: Option<User>,
    password: String,
    error: Option<String>,
    busy: bool,
    /// A fingerprint reader is present (Milestone 16).
    reader: bool,
    /// The current attempt is by fingerprint.
    by_finger: bool,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Choose(User),
    Password(String),
    Submit,
    /// The "Use fingerprint" button (Milestone 16).
    UseFingerprint,
    ReaderFound(bool),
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
            palette: Palette::for_login(selected.as_ref().map(|u| u.login.as_str())),
            users,
            selected,
            password: String::new(),
            error: None,
            busy: false,
            reader: false,
            by_finger: false,
        },
        Task::batch([
            crate::style::focus_password(),
            Task::perform(crate::reader::present(), Message::ReaderFound),
        ]),
    )
}

fn update(state: &mut Login, message: Message) -> Task<Message> {
    match message {
        Message::Choose(user) => {
            // Each person's own theme colours (and wallpaper).
            state.palette = Palette::for_login(Some(&user.login));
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
        Message::ReaderFound(yes) => {
            state.reader = yes;
            Task::none()
        }
        Message::UseFingerprint => {
            let (Some(user), false) = (state.selected.clone(), state.busy) else {
                return Task::none();
            };
            state.busy = true;
            state.by_finger = true;
            state.error = None;
            state.password.clear();
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        sign_in_with_greetd(
                            user.login,
                            meridian_config::fingerprint::MARKER.to_owned(),
                        )
                    })
                    .await
                    .unwrap_or_else(|e| Err(SignInError::Other(e.to_string())))
                },
                Message::Finished,
            )
        }
        Message::Finished(result) => {
            state.busy = false;
            let by_finger = std::mem::take(&mut state.by_finger);
            match result {
                // greetd starts the session; this screen's job is done.
                Ok(()) => iced::exit(),
                Err(SignInError::WrongPassword) if by_finger => {
                    state.error = Some(SignInError::FingerNotRecognised.to_string());
                    crate::style::focus_password()
                }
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

/// Size of the round Restart and Shut down buttons.
const CIRCLE: f32 = 44.0;

/// Restart or Shut down as a round button with its symbol.
fn power_circle<'a>(
    p: Palette,
    symbol: meridian_icons::Symbol,
    name: &'a str,
    press: Message,
) -> Element<'a, Message> {
    let to_byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let rgb = (to_byte(p.text.r), to_byte(p.text.g), to_byte(p.text.b));
    let px = 20;
    let pixels = meridian_icons::render_rgba(symbol, px, rgb)
        .unwrap_or_else(|| vec![0; (px * px * 4) as usize]);
    let icon = iced::widget::image(iced::widget::image::Handle::from_rgba(px, px, pixels))
        .width(px as f32)
        .height(px as f32);
    let quiet = p.quiet();
    let circle = button(container(icon).center(Length::Fill))
        .width(CIRCLE)
        .height(CIRCLE)
        .padding(0)
        .style(move |theme, status| {
            let mut style = quiet(theme, status);
            style.border.radius = (CIRCLE / 2.0).into();
            style
        })
        .on_press(press);
    iced::widget::tooltip(
        circle,
        container(text(name).size(12).color(p.text))
            .padding(iced::Padding::from([4, 8]))
            .style(move |_: &Theme| container::Style {
                background: Some(iced::Background::Color(p.surface_3)),
                border: iced::Border {
                    color: p.line,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..container::Style::default()
            }),
        iced::widget::tooltip::Position::Top,
    )
    .gap(6)
    .into()
}

fn view(state: &Login) -> Element<'_, Message> {
    let p = state.palette;
    // Your request: no box, just the account and the password, floating
    // on the person's wallpaper.
    const WIDTH: f32 = 340.0;
    const NOTE_H: f32 = 32.0;
    const LOGO_H: f32 = 170.0;

    let account = pick_list(state.users.clone(), state.selected.clone(), Message::Choose)
        .placeholder(t("Choose an account"))
        .width(Length::Fill)
        .padding([13, 16])
        .text_size(16)
        .style(p.account())
        .menu_style(p.account_menu());

    let mut password = text_input(t("Password"), &state.password)
        .id(crate::style::PASSWORD_FIELD)
        .secure(true)
        .padding([13, 16])
        .size(16)
        .style(p.bare_input());
    if !state.busy {
        password = password
            .on_input(Message::Password)
            .on_submit(Message::Submit);
    }
    let ready = !state.busy && !state.password.is_empty() && state.selected.is_some();
    let go = button(
        text(if state.busy { "…" } else { "→" })
            .size(18)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(36)
    .height(36)
    .padding(0)
    .style(p.go())
    .on_press_maybe(ready.then_some(Message::Submit));
    let password = container(row![password, go].align_y(Alignment::Center).padding(
        iced::Padding {
            right: 7.0,
            ..iced::Padding::ZERO
        },
    ))
    .style(p.password_field(!state.password.is_empty()));

    // The space for a message is always kept, so the fields never move
    // when one appears.
    let note: Element<'_, Message> = match &state.error {
        Some(error) => container(text(error).size(14))
            .padding([6, 12])
            .style(p.note())
            .into(),
        None if state.busy && state.by_finger => {
            container(text(t("Touch the fingerprint reader")).size(14))
                .padding([6, 12])
                .style(p.note())
                .into()
        }
        None if state.reader && !state.busy && state.selected.is_some() => {
            button(text(t("Use fingerprint")).size(14))
                .padding([6, 12])
                .style(p.quiet())
                .on_press(Message::UseFingerprint)
                .into()
        }
        None => Space::new().into(),
    };
    // An equal empty space above keeps the two fields in the middle.
    let fields = column![
        container(Space::new()).height(NOTE_H),
        account,
        password,
        container(note).height(NOTE_H),
    ]
    .spacing(12)
    .width(WIDTH);

    // Round buttons with symbols (your request); the name shows when the
    // pointer rests on one.
    let power = row![
        power_circle(
            p,
            meridian_icons::Symbol::Restart,
            t("Restart"),
            Message::Restart
        ),
        power_circle(
            p,
            meridian_icons::Symbol::Power,
            t("Shut down"),
            Message::ShutDown
        ),
    ]
    .spacing(10);

    // The operating system's logo above the fields (your request, D44).
    let mut middle = iced::widget::Column::new()
        .align_x(Alignment::Center)
        .spacing(8);
    if let Some(logo) = crate::style::logo() {
        middle = middle.push(
            iced::widget::image(logo)
                .height(LOGO_H)
                .content_fit(iced::ContentFit::Contain),
        );
    }
    let centre = container(middle.push(fields))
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
