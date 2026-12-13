//! The lock screen (Super+L, or after inactivity).
//!
//! Uses the standard screen-lock protocol: once this program asks to lock,
//! the compositor shows nothing but this screen on every monitor until the
//! right password is typed, even if this program crashes.

use iced::widget::{button, column, container, text, text_input, Space};
use iced::{Alignment, Color, Element, Length, Task, Theme};
use iced_sessionlock::to_session_message;

use crate::style::Palette;
use crate::users::{self, User};
use meridian_config::words::t;

/// The PAM service used to check the password (/etc/pam.d/meridian-lock).
const PAM_SERVICE: &str = "meridian-lock";

/// Checks a password with PAM, the system's password checking service.
pub fn check_password(login: &str, password: &str) -> Result<(), String> {
    use pam_client::conv_mock::Conversation;
    use pam_client::{Context, Flag};
    let conversation = Conversation::with_credentials(login, password);
    let mut context =
        Context::new(PAM_SERVICE, Some(login), conversation).map_err(|e| e.to_string())?;
    context
        .authenticate(Flag::NONE)
        .map_err(|_| t("Incorrect Password, Try Again").to_owned())?;
    context.acct_mgmt(Flag::NONE).map_err(|e| e.to_string())?;
    Ok(())
}

struct Lock {
    palette: Palette,
    user: User,
    password: String,
    error: Option<String>,
    busy: bool,
    /// A fingerprint reader is present; the current check is by finger
    /// (Milestone 16).
    reader: bool,
    by_finger: bool,
    now: String,
    today: String,
}

#[to_session_message]
#[derive(Debug, Clone)]
enum Message {
    Password(String),
    Submit,
    UseFingerprint,
    ReaderFound(bool),
    Checked(Result<(), String>),
    Tick,
}

pub fn run() -> anyhow::Result<()> {
    iced_sessionlock::application(boot, update, view)
        .style(|_: &Lock, theme: &Theme| iced::theme::Style {
            background_color: Color::BLACK,
            text_color: theme.palette().text,
        })
        .theme(|_: &Lock| Theme::Dark)
        .subscription(|_: &Lock| {
            iced::time::every(std::time::Duration::from_secs(1)).map(|_| Message::Tick)
        })
        .run()
        .map_err(|e| anyhow::anyhow!("lock screen: {e}"))
}

fn boot() -> (Lock, Task<Message>) {
    let (now, today) = clock();
    (
        Lock {
            palette: Palette::for_login(crate::style::current_login().as_deref()),
            user: users::current(),
            password: String::new(),
            error: None,
            busy: false,
            reader: false,
            by_finger: false,
            now,
            today,
        },
        Task::batch([
            crate::style::focus_password(),
            Task::perform(crate::reader::present(), Message::ReaderFound),
        ]),
    )
}

/// The time and date as people read them, from the `date` program so they
/// follow the system's language and time zone.
fn clock() -> (String, String) {
    let run = |format: &str| {
        std::process::Command::new("date")
            .arg(format)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .unwrap_or_default()
    };
    // 12-hour unless Settings → Date & time says 24 (D98).
    let time = if meridian_config::clock::clock_24h() {
        "+%H:%M"
    } else {
        "+%-I:%M %p"
    };
    (run(time), run("+%A %e %B"))
}

fn update(state: &mut Lock, message: Message) -> Task<Message> {
    match message {
        Message::Password(p) => {
            state.password = p;
            Task::none()
        }
        Message::Submit => {
            if state.busy || state.password.is_empty() {
                return Task::none();
            }
            state.busy = true;
            state.error = None;
            let login = state.user.login.clone();
            let password = std::mem::take(&mut state.password);
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || check_password(&login, &password))
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                },
                Message::Checked,
            )
        }
        Message::ReaderFound(yes) => {
            state.reader = yes;
            Task::none()
        }
        Message::UseFingerprint => {
            if state.busy {
                return Task::none();
            }
            state.busy = true;
            state.by_finger = true;
            state.error = None;
            state.password.clear();
            let login = state.user.login.clone();
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        check_password(&login, meridian_config::fingerprint::MARKER)
                    })
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
                },
                Message::Checked,
            )
        }
        Message::Checked(Ok(())) => Task::done(Message::UnLock),
        Message::Checked(Err(why)) => {
            state.busy = false;
            let by_finger = std::mem::take(&mut state.by_finger);
            state.error = Some(if by_finger {
                t("Fingerprint not recognised. Try again, or type your password.").into()
            } else {
                why
            });
            crate::style::focus_password()
        }
        Message::Tick => {
            let (now, today) = clock();
            state.now = now;
            state.today = today;
            Task::none()
        }
        _ => Task::none(),
    }
}

fn view(state: &Lock, _window: iced::window::Id) -> Element<'_, Message> {
    let p = state.palette;
    let mut password = text_input(t("Password"), &state.password)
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
    let unlock = button(
        text(if state.busy && state.by_finger {
            t("Touch the fingerprint reader")
        } else if state.busy {
            t("Checking…")
        } else {
            t("Unlock")
        })
        .size(16)
        .width(Length::Fill)
        .align_x(Alignment::Center),
    )
    .padding(12)
    .width(Length::Fill)
    .style(p.primary())
    .on_press_maybe((!state.busy && !state.password.is_empty()).then_some(Message::Submit));

    let mut card = column![
        text(&state.user.name).size(20).color(p.text),
        text(t("This computer is locked.")).size(14).color(p.text_2),
        Space::new().height(8),
        password,
        unlock,
    ]
    .spacing(10);
    if state.reader && !state.busy {
        card = card.push(
            button(
                text(t("Use fingerprint"))
                    .size(14)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .padding(10)
            .width(Length::Fill)
            .style(p.quiet())
            .on_press(Message::UseFingerprint),
        );
    }
    if let Some(error) = &state.error {
        card = card.push(text(error).size(14).color(p.red));
    }

    let clock = column![
        // On the wallpaper itself, so always white (a light theme's dark
        // text would be lost on most pictures).
        text(&state.now).size(64).color(Color::WHITE),
        text(&state.today).size(18).color(Color {
            a: 0.85,
            ..Color::WHITE
        }),
    ]
    .align_x(Alignment::Center)
    .spacing(4);

    let content = container(
        column![
            clock,
            Space::new().height(40),
            container(card).padding(28).width(380).style(p.card())
        ]
        .align_x(Alignment::Center),
    )
    .center_x(Length::Fill)
    .center_y(Length::Fill);
    let me = crate::style::current_login();
    crate::style::backdrop(
        p,
        crate::style::wallpaper(me.as_deref(), 0.0),
        content.into(),
    )
}
