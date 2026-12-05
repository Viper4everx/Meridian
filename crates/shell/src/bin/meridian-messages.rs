//! `meridian-messages`: the expanded Messages window (blueprint section 5,
//! Milestone 12 part 3, decision D40).
//!
//! ```text
//! meridian-messages [CONVERSATION]   the window, open on a conversation
//! meridian-messages reply CONVERSATION
//!                                    test data only: a made-up person
//!                                    answers a few seconds later (D40)
//! ```
//!
//! A normal window you can move and resize, but (your answer) its title bar
//! has only a minimize button, it is never in the window switcher, and
//! minimizing it closes it and opens the top-bar drop-down instead (the
//! compositor does that for the app id `meridian-messages`). Its sidebar has
//! Announcements, Channels and Direct messages; while it is open a soft
//! chime plays when a channel member posts.

use std::path::PathBuf;

use iced::{Element, Subscription, Task, Theme};
use meridian_messages::mock::MockSource;
use meridian_shell::chat::{self, Chat, Mode, Outcome};
use meridian_shell::style::Look;

struct Window {
    chat: Chat,
}

#[derive(Debug, Clone)]
enum Message {
    Chat(chat::Msg),
    Resized(iced::Size),
}

fn update(w: &mut Window, message: Message) -> Task<Message> {
    match message {
        Message::Chat(m) => {
            let (task, outcome) = w.chat.update(m);
            if outcome == Some(Outcome::ChannelMessage) {
                meridian_shell::sounds::play(&chosen_sound());
            }
            task.map(Message::Chat)
        }
        Message::Resized(size) => {
            w.chat.width = size.width;
            Task::none()
        }
    }
}

/// `messages.sound`: Settings → Sound (Milestone 14): chime, bell, pop,
/// rising or off.
fn chosen_sound() -> String {
    use meridian_config::settings::{Layers, SettingsDirs};
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    Layers::load(&SettingsDirs::installed(true), purpose)
        .get("messages", "sound")
        .and_then(|e| e.value.as_str().map(str::to_string))
        .unwrap_or_else(|| "chime".into())
}

fn view(w: &Window) -> Element<'_, Message> {
    w.chat.view().map(Message::Chat)
}

fn subscription(_: &Window) -> Subscription<Message> {
    let events = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(Message::Resized(size)),
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab),
            modifiers,
            ..
        }) => Some(Message::Chat(chat::Msg::NextField(modifiers.shift()))),
        _ => None,
    });
    Subscription::batch([
        events,
        iced::time::every(std::time::Duration::from_secs(1))
            .map(|_| Message::Chat(chat::Msg::Tick)),
    ])
}

fn pid_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("meridian-messages.pid"))
}

/// One Messages window at a time: an older one closes, so the new one
/// (on the conversation asked for) is in front.
fn close_older_window() {
    let Some(file) = pid_file() else { return };
    let Some(pid) = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| t.trim().parse::<u32>().ok())
    else {
        return;
    };
    if pid == std::process::id() {
        return;
    }
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let first = cmdline.split(|b| *b == 0).next().unwrap_or_default();
    if first.ends_with(b"meridian-messages") {
        let _ = std::process::Command::new("kill")
            .arg(pid.to_string())
            .status();
    }
}

/// Test data only (D40): after a short pause, a made-up person answers.
fn pretend_reply(conversation: &str) {
    std::thread::sleep(std::time::Duration::from_secs(4));
    if let Some(dir) = meridian_messages::mock::store_dir() {
        if let Ok(mut source) = MockSource::open(&dir) {
            let _ = source.pretend_reply(conversation);
        }
    }
}

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("reply") {
        if let Some(conversation) = args.get(1) {
            pretend_reply(conversation);
        }
        return Ok(());
    }
    // Messaging turned off in Appearance Studio (D67): no window.
    if !meridian_config::appearance::Appearance::load(true).messages {
        return Ok(());
    }
    close_older_window();
    if let Some(file) = pid_file() {
        let _ = std::fs::write(file, std::process::id().to_string());
    }
    let conversation = args.first().cloned().filter(|c| !c.is_empty());
    let look = Look::load();
    let result = iced::application(
        move || {
            let chat = Chat::new(
                look,
                meridian_shell::style::is_rtl(),
                Mode::Expanded,
                conversation.clone(),
            );
            (
                Window { chat },
                iced::widget::operation::focus(chat::COMPOSER),
            )
        },
        update,
        view,
    )
    .title(|_: &Window| "Messages".to_string())
    .theme(|w: &Window| w.chat.look.theme())
    .style(|w: &Window, _t: &Theme| iced::theme::Style {
        background_color: w.chat.look.surface,
        text_color: w.chat.look.text,
    })
    .default_font(look.font)
    .subscription(subscription)
    .window(iced::window::Settings {
        size: iced::Size::new(980.0, 660.0),
        // See docs/window-sizes.md: below 560 wide the sidebar and the
        // conversation take turns.
        min_size: Some(iced::Size::new(420.0, 360.0)),
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: "meridian-messages".into(),
            ..Default::default()
        },
        ..iced::window::Settings::default()
    })
    .run();
    if let Some(file) = pid_file() {
        if std::fs::read_to_string(&file).is_ok_and(|t| t.trim() == std::process::id().to_string())
        {
            let _ = std::fs::remove_file(file);
        }
    }
    result
}
