//! The administrator password prompt.
//!
//! When something needs administrator rights (installing software, the
//! protected apps of Milestone 10), the system's permission service, polkit,
//! asks the session's "authentication agent" to get a password. Meridian's
//! agent has two parts:
//!
//! * `agent()`: a small background service registered with polkit over
//!   D-Bus. When asked, it opens the dialog and waits for its answer.
//! * `dialog()`: the window itself. It runs polkit's own helper program,
//!   which checks the password, so the password only passes from this window
//!   to polkit's helper.

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;

use iced::widget::{button, column, container, row, text, text_input, Space};
use iced::{Alignment, Color, Element, Length, Task, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Mutex;
use tracing::{info, warn};
use zbus::zvariant::{OwnedValue, Value};

use crate::style::Palette;
use crate::users;
use meridian_config::words::{t, tf};

/// polkit's helper on Debian.
const HELPER: &str = "/usr/lib/polkit-1/polkit-agent-helper-1";
const AGENT_PATH: &str = "/org/meridian/PolkitAgent";

// ------------------------------------------------------------ the helper

/// What polkit's helper said in the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Failure,
}

/// One line from the helper, and what to answer.
pub fn answer(line: &str, password: &str) -> Option<String> {
    if line.starts_with("PAM_PROMPT_ECHO_OFF") || line.starts_with("PAM_PROMPT_ECHO_ON") {
        Some(format!("{password}\n"))
    } else {
        // PAM_TEXT_INFO and PAM_ERROR_MSG need no answer.
        None
    }
}

/// Runs polkit's helper for `login`, giving it the request's cookie and
/// answering its password questions.
async fn run_helper(login: &str, cookie: &str, password: &str) -> std::io::Result<Outcome> {
    let mut child = tokio::process::Command::new(HELPER)
        .arg(login)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| std::io::Error::other(t("helper has no input")))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| std::io::Error::other(t("helper has no output")))?;
    // The cookie goes first, on its own line (never on the command line,
    // where other programs could read it).
    stdin.write_all(format!("{cookie}\n").as_bytes()).await?;
    let mut lines = BufReader::new(stdout).lines();
    let mut outcome = Outcome::Failure;
    while let Some(line) = lines.next_line().await? {
        if line == "SUCCESS" {
            outcome = Outcome::Success;
            break;
        }
        if line == "FAILURE" {
            break;
        }
        if let Some(reply) = answer(&line, password) {
            stdin.write_all(reply.as_bytes()).await?;
        }
    }
    let _ = child.wait().await;
    Ok(outcome)
}

// ------------------------------------------------------------ the dialog

struct Dialog {
    palette: Palette,
    login: String,
    name: String,
    title: String,
    message: String,
    cookie: Arc<String>,
    password: String,
    error: Option<String>,
    busy: bool,
    /// The "Use fingerprint" button shows (Milestone 16): a reader is
    /// present and this is not an organization computer, where
    /// administrator prompts need the password (D50).
    reader: bool,
    by_finger: bool,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Password(String),
    Submit,
    UseFingerprint,
    ReaderFound(bool),
    Checked(Result<Outcome, String>),
    Cancel,
}

/// `meridian-greeter polkit-dialog --user LOGIN --message TEXT`, with the
/// cookie on standard input. Exits 0 when authorized, 1 otherwise.
pub fn dialog(args: &[String]) -> anyhow::Result<()> {
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
            .unwrap_or_default()
    };
    let login = value("--user");
    let message = value("--message");
    let title = match value("--title") {
        given if given.is_empty() => t("Administrator password needed").to_string(),
        given => given,
    };
    let mut cookie = String::new();
    std::io::stdin().read_line(&mut cookie)?;
    let cookie = Arc::new(cookie.trim().to_owned());
    let name = users::all()
        .into_iter()
        .find(|u| u.login == login)
        .map(|u| u.name)
        .unwrap_or_else(|| login.clone());

    let authorized = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = authorized.clone();
    iced_layershell::application(
        move || {
            (
                Dialog {
                    palette: Palette::for_login(crate::style::current_login().as_deref()),
                    login: login.clone(),
                    name: name.clone(),
                    title: title.clone(),
                    message: message.clone(),
                    cookie: cookie.clone(),
                    password: String::new(),
                    error: None,
                    busy: false,
                    reader: false,
                    by_finger: false,
                },
                Task::batch([
                    crate::style::focus_password(),
                    Task::perform(
                        async {
                            let (purpose, _) = meridian_config::read_purpose(std::path::Path::new(
                                meridian_config::PURPOSE_FILE,
                            ));
                            !purpose.is_organization() && crate::reader::present().await
                        },
                        Message::ReaderFound,
                    ),
                ]),
            )
        },
        || "meridian-password".to_owned(),
        move |state: &mut Dialog, message: Message| update(state, message, &flag),
        view,
    )
    .style(|_: &Dialog, theme: &Theme| iced::theme::Style {
        background_color: Color::BLACK,
        text_color: theme.palette().text,
    })
    .theme(|_: &Dialog| Theme::Dark)
    .subscription(|_: &Dialog| {
        // Escape cancels, as in every Meridian dialog and menu. `listen_with`
        // also sees keys the password field has already handled (a text field
        // otherwise keeps Escape to itself).
        iced::event::listen_with(|event, _status, _window| match event {
            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                ..
            }) => Some(Message::Cancel),
            _ => None,
        })
    })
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
    .map_err(|e| anyhow::anyhow!("password prompt: {e}"))?;

    if authorized.load(std::sync::atomic::Ordering::SeqCst) {
        Ok(())
    } else {
        std::process::exit(1);
    }
}

fn update(
    state: &mut Dialog,
    message: Message,
    authorized: &std::sync::atomic::AtomicBool,
) -> Task<Message> {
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
            let login = state.login.clone();
            let cookie = state.cookie.clone();
            let password = std::mem::take(&mut state.password);
            Task::perform(
                async move {
                    run_helper(&login, &cookie, &password)
                        .await
                        .map_err(|e| e.to_string())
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
            let login = state.login.clone();
            let cookie = state.cookie.clone();
            Task::perform(
                async move {
                    run_helper(&login, &cookie, meridian_config::fingerprint::MARKER)
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::Checked,
            )
        }
        Message::Checked(Ok(Outcome::Success)) => {
            authorized.store(true, std::sync::atomic::Ordering::SeqCst);
            iced::exit()
        }
        Message::Checked(Ok(Outcome::Failure)) => {
            state.busy = false;
            state.error = Some(if std::mem::take(&mut state.by_finger) {
                t("Fingerprint not recognised. Try again, or type the password.").into()
            } else {
                t("Incorrect Password, Try Again").into()
            });
            crate::style::focus_password()
        }
        Message::Checked(Err(why)) => {
            state.busy = false;
            state.by_finger = false;
            state.error = Some(tf("The password could not be checked: {why}", &[("why", &why)]));
            Task::none()
        }
        Message::Cancel => iced::exit(),
        _ => Task::none(),
    }
}

fn view(state: &Dialog) -> Element<'_, Message> {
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
    let buttons = row![
        button(
            text(t("Cancel"))
                .size(15)
                .width(Length::Fill)
                .align_x(Alignment::Center)
        )
        .padding(11)
        .width(Length::Fill)
        .style(p.secondary())
        .on_press(Message::Cancel),
        button(
            text(if state.busy && state.by_finger {
                t("Touch the reader")
            } else if state.busy {
                t("Checking…")
            } else {
                t("Allow")
            })
            .size(15)
            .width(Length::Fill)
            .align_x(Alignment::Center)
        )
        .padding(11)
        .width(Length::Fill)
        .style(p.primary())
        .on_press_maybe((!state.busy && !state.password.is_empty()).then_some(Message::Submit)),
    ]
    .spacing(10);

    let mut card = column![
        text(&state.title).size(20).color(p.text),
        text(&state.message).size(14).color(p.text_2),
        Space::new().height(6),
        text(tf("Password for {v1}", &[("v1", &state.name)]))
            .size(14)
            .color(p.text_3),
        password,
        buttons,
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
    let content = container(container(card).padding(28).width(420).style(p.card()))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    // A dimmed wallpaper hides the open windows while the password is typed.
    let me = crate::style::current_login();
    crate::style::backdrop(
        p,
        crate::style::wallpaper(me.as_deref(), 0.45),
        content.into(),
    )
}

// ------------------------------------------------------------ the agent

/// Dialogs currently open, by cookie, so polkit can cancel them.
type Open = Arc<Mutex<HashMap<String, u32>>>;

struct Agent {
    open: Open,
}

/// Picks whose password to ask for: the person signed in if they are
/// allowed, otherwise the first administrator polkit lists.
pub fn choose_identity(candidates: &[u32], me: u32) -> Option<u32> {
    if candidates.contains(&me) {
        Some(me)
    } else {
        candidates.first().copied()
    }
}

/// The people in group `gid`: those listed in /etc/group, and those whose
/// main group it is (in /etc/passwd). The texts are those two files.
pub fn group_members(group_file: &str, passwd_file: &str, gid: u32) -> Vec<u32> {
    let uid_of = |name: &str| {
        passwd_file.lines().find_map(|line| {
            let f: Vec<&str> = line.split(':').collect();
            (f.first() == Some(&name)).then(|| f.get(2)?.parse::<u32>().ok())?
        })
    };
    let mut uids: Vec<u32> = group_file
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split(':').collect();
            (f.get(2)?.parse::<u32>().ok()? == gid).then(|| f.get(3).copied().unwrap_or(""))
        })
        .flat_map(|members| members.split(',').filter(|m| !m.is_empty()))
        .filter_map(uid_of)
        .collect();
    for line in passwd_file.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.get(3).and_then(|g| g.parse::<u32>().ok()) == Some(gid) {
            if let Some(uid) = f.get(2).and_then(|u| u.parse::<u32>().ok()) {
                if !uids.contains(&uid) {
                    uids.push(uid);
                }
            }
        }
    }
    uids
}

fn login_for_uid(uid: u32) -> Option<String> {
    let text = std::fs::read_to_string("/etc/passwd").ok()?;
    text.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        (fields.get(2)?.parse::<u32>().ok()? == uid).then(|| fields[0].to_owned())
    })
}

/// The prompt's title: opening the audit log asks for an auditor's
/// password (decision D32), everything else for an administrator's.
pub fn title_for(action_id: &str) -> &'static str {
    if action_id == "org.meridian.audit.read" {
        t("Auditor password needed")
    } else {
        t("Administrator password needed")
    }
}

/// Notes in the audit log that an administrator password was accepted.
async fn record_admin_access(action: &str) {
    let event = meridian_audit::Event::AdminAccess {
        action: action.to_string(),
    };
    let result = match meridian_audit::AuditClient::connect().await {
        Ok(client) => client.record(&event).await,
        Err(err) => Err(err),
    };
    if let Err(err) = result {
        tracing::warn!("could not record administrator access: {err}");
    }
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl Agent {
    /// polkit asks for a password. Returns when the person has answered.
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        _icon_name: String,
        _details: HashMap<String, String>,
        cookie: String,
        identities: Vec<(String, HashMap<String, OwnedValue>)>,
    ) -> zbus::fdo::Result<()> {
        info!(%action_id, "administrator password requested");
        // polkit names people ("unix-user") or groups ("unix-group", for
        // example the sudo group); a group stands for its members.
        let groups = std::fs::read_to_string("/etc/group").unwrap_or_default();
        let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
        let mut uids: Vec<u32> = Vec::new();
        for (kind, details) in &identities {
            match kind.as_str() {
                "unix-user" => {
                    if let Some(uid) = details.get("uid").and_then(|v| u32::try_from(v).ok()) {
                        uids.push(uid);
                    }
                }
                "unix-group" => {
                    if let Some(gid) = details.get("gid").and_then(|v| u32::try_from(v).ok()) {
                        uids.extend(group_members(&groups, &passwd, gid));
                    }
                }
                _ => {}
            }
        }
        let me = rustix_uid();
        let Some(login) = choose_identity(&uids, me).and_then(login_for_uid) else {
            warn!(?identities, "nobody here can give this password");
            return Err(zbus::fdo::Error::Failed(t("no administrator account").into()));
        };

        let exe = std::env::current_exe().map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        let mut child = tokio::process::Command::new(exe)
            .args(["polkit-dialog", "--user", &login, "--message", &message])
            .args(["--title", title_for(&action_id)])
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        if let Some(pid) = child.id() {
            self.open.lock().await.insert(cookie.clone(), pid);
        }
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(format!("{cookie}\n").as_bytes()).await;
        }
        let status = child.wait().await;
        self.open.lock().await.remove(&cookie);
        match status {
            Ok(s) if s.success() => {
                // Recorded on organization computers (the audit service
                // decides). The password itself never leaves the dialog.
                // Someone else's password (an auditor's, say): say whose.
                let own = login_for_uid(me).unwrap_or_default();
                if own == login {
                    record_admin_access(&action_id).await;
                } else {
                    record_admin_access(&format!("{action_id}, password of {login}")).await;
                }
                Ok(())
            }
            _ => Err(zbus::fdo::Error::Failed("cancelled".into())),
        }
    }

    /// polkit no longer needs the answer (for example the program that asked
    /// was closed): close the dialog.
    async fn cancel_authentication(&self, cookie: String) {
        if let Some(pid) = self.open.lock().await.remove(&cookie) {
            let _ = std::process::Command::new("kill")
                .arg(pid.to_string())
                .status();
        }
    }
}

fn rustix_uid() -> u32 {
    // Reading our own user id without `unsafe`: /proc/self/status lists it.
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("Uid:"))
                .and_then(|v| v.split_whitespace().next()?.parse().ok())
        })
        .unwrap_or(u32::MAX)
}

/// Asks logind (the sign-in manager) which session this program is in. If it
/// is in none, uses the person's main graphical session, like polkit does.
async fn own_session(connection: &zbus::Connection) -> anyhow::Result<String> {
    const LOGIND: &str = "org.freedesktop.login1";
    let manager = zbus::Proxy::new(
        connection,
        LOGIND,
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await?;
    let path: zbus::zvariant::OwnedObjectPath =
        match manager.call("GetSessionByPID", &(std::process::id())).await {
            Ok(path) => path,
            Err(_) => {
                let user: zbus::zvariant::OwnedObjectPath =
                    manager.call("GetUserByPID", &(std::process::id())).await?;
                let user =
                    zbus::Proxy::new(connection, LOGIND, user, "org.freedesktop.login1.User")
                        .await?;
                let (_, display): (String, zbus::zvariant::OwnedObjectPath) =
                    user.get_property("Display").await?;
                display
            }
        };
    let session =
        zbus::Proxy::new(connection, LOGIND, path, "org.freedesktop.login1.Session").await?;
    let id: String = session.get_property("Id").await?;
    Ok(id)
}

/// Tells polkit this program answers password requests for `session`.
async fn register(connection: &zbus::Connection, session: &str) -> zbus::Result<()> {
    let mut subject_details: HashMap<&str, Value<'_>> = HashMap::new();
    subject_details.insert("session-id", Value::from(session));
    let subject = ("unix-session", subject_details);
    let locale = std::env::var("LANG").unwrap_or_else(|_| "en_US.UTF-8".into());
    connection
        .call_method(
            Some("org.freedesktop.PolicyKit1"),
            "/org/freedesktop/PolicyKit1/Authority",
            Some("org.freedesktop.PolicyKit1.Authority"),
            "RegisterAuthenticationAgent",
            &(subject, locale, AGENT_PATH),
        )
        .await?;
    Ok(())
}

/// `meridian-greeter polkit`: registers with polkit and waits.
pub fn agent() -> anyhow::Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let connection = zbus::connection::Builder::system()?
            .serve_at(
                AGENT_PATH,
                Agent {
                    open: Arc::new(Mutex::new(HashMap::new())),
                },
            )?
            .build()
            .await?;
        // Register for the login session this program runs in. polkit only
        // accepts an agent for the caller's own session, and it hands every
        // password request from that session to it. (systemd runs user
        // services, this one and the apps, in a background session of their
        // own, so the sign-in's XDG_SESSION_ID would be refused.)
        let session = own_session(&connection).await?;
        register(&connection, &session).await?;
        info!(%session, "password prompt ready");
        // polkit can be restarted (a security update, say). The new one
        // knows no prompts, so register again each time it comes back;
        // otherwise every password request would simply be refused.
        use futures_util::StreamExt;
        let dbus = zbus::fdo::DBusProxy::new(&connection).await?;
        let mut changes = dbus.receive_name_owner_changed().await?;
        while let Some(change) = changes.next().await {
            let Ok(args) = change.args() else { continue };
            if args.name().as_str() == "org.freedesktop.PolicyKit1" && args.new_owner().is_some() {
                match register(&connection, &session).await {
                    Ok(()) => info!("polkit restarted: password prompt registered again"),
                    Err(err) => warn!("polkit restarted, could not register again: {err}"),
                }
            }
        }
        // Serve requests until the session ends.
        std::future::pending::<()>().await;
        #[allow(unreachable_code)]
        Ok::<(), anyhow::Error>(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_questions_get_the_password() {
        assert_eq!(
            answer("PAM_PROMPT_ECHO_OFF Password: ", "s3cret"),
            Some("s3cret\n".into())
        );
        assert_eq!(answer("PAM_TEXT_INFO hello", "x"), None);
        assert_eq!(answer("PAM_ERROR_MSG nope", "x"), None);
    }

    #[test]
    fn the_signed_in_person_is_asked_first() {
        assert_eq!(choose_identity(&[0, 1000, 1001], 1000), Some(1000));
        assert_eq!(choose_identity(&[1001, 1002], 1000), Some(1001));
        assert_eq!(choose_identity(&[], 1000), None);
        assert_eq!(
            title_for("org.meridian.audit.read"),
            "Auditor password needed"
        );
        assert_eq!(
            title_for("org.freedesktop.policykit.exec"),
            "Administrator password needed"
        );
    }
}
