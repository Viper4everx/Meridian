//! One helper that keeps Search and the top bar's panels (clock, status,
//! Messages, remote help) ready (D92, from the review's advice). It keeps
//! running, with nothing on screen, from the start of the session; asked
//! to open a panel, it only has to make the panel's layer, instead of a new
//! program starting from scratch each time (as the drawer, D89).
//!
//! It is asked through a small socket in the session's runtime folder, one
//! line per request:
//!
//! - `clock X`, `status X`, `remote X`: open that panel under X (where the
//!   icon was clicked).
//! - `messages X [CONVERSATION]`: the Messages panel; X 0 or less from the
//!   keyboard (at the right).
//! - `search`: the search box.
//! - `close`: close whatever is open.
//! - `hover KIND X`: the pointer glided onto that panel's icon; it opens
//!   only if another panel is open (D103).
//!
//! Asking for the panel that is already open closes it (Ctrl+Space or
//! Ctrl+Alt+M again). Opening another panel closes the first one: one at a
//! time, as before.
//!
//! If the helper isn't running, `meridian-shell panel ...` (and `search`)
//! becomes the helper and opens what was asked.

use std::io::Write;
use std::path::PathBuf;

use iced::{Color, Element, Subscription, Task, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer, NewLayerShellSettings};
use iced_layershell::reexport::OutputOption;
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;

use crate::{
    clock_panel, media_full, media_shelf, messages_panel, remote_panel, search_panel, status_panel,
};

/// The socket the helper listens on.
pub fn socket() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("meridian-panels.sock"))
}

/// Asks the running helper (one request line, see the top of this file).
/// False if no helper answered.
pub fn ask(request: &str) -> bool {
    let Some(path) = socket() else { return false };
    let Ok(mut stream) = std::os::unix::net::UnixStream::connect(path) else {
        return false;
    };
    stream.write_all(format!("{request}\n").as_bytes()).is_ok()
}

/// What can be asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    Clock(f32),
    Status(f32),
    Remote(f32),
    Messages(f32, Option<String>),
    Search,
    /// The media shelf (D104), and the media pill's right-click menu.
    Media,
    /// The big media panel (D105): on the Library (from the drawer) or on
    /// Now Playing.
    MediaFull(bool),
    MediaMenu(f32),
    Close,
    /// The pointer glided onto a panel's icon in the top bar (D103): that
    /// panel opens, but only while another panel is open (as in GNOME).
    Hover(Box<Request>),
}

impl Request {
    /// Reads one request line; None if it isn't one.
    pub fn parse(line: &str) -> Option<Self> {
        let mut words = line.split_whitespace();
        let kind = words.next()?;
        // Where the icon was clicked; 0 if not said.
        let x = words
            .next()
            .and_then(|w| w.parse::<f32>().ok())
            .unwrap_or(0.0);
        Some(match kind {
            "clock" => Request::Clock(x),
            "status" => Request::Status(x),
            "remote" => Request::Remote(x),
            "messages" => Request::Messages(x, words.next().map(str::to_string)),
            "search" => Request::Search,
            "media" => Request::Media,
            "media-full" => Request::MediaFull(false),
            "media-library" => Request::MediaFull(true),
            "media-menu" => Request::MediaMenu(x),
            "close" => Request::Close,
            "hover" => Request::Hover(Box::new(Self::parse(
                &line.split_whitespace().skip(1).collect::<Vec<_>>().join(" "),
            )?)),
            _ => return None,
        })
    }

    /// From the command line: `panel KIND X [CONVERSATION]` or `search`.
    pub fn from_args(args: &[String]) -> Option<Self> {
        Self::parse(&args.join(" ").replacen("panel ", "", 1))
    }
}

/// The panel that is open.
// Only one exists at a time: its size doesn't matter.
#[allow(clippy::large_enum_variant)]
enum Open {
    Clock(clock_panel::Clock),
    Status(status_panel::StatusPanel),
    Remote(remote_panel::RemotePanel),
    Messages(messages_panel::PanelState),
    Search(search_panel::Search),
    Media(media_shelf::Shelf),
    MediaFull(media_full::Full),
    MediaMenu(media_shelf::Menu),
}

impl Open {
    /// Same kind as asked for (asking again closes it).
    fn is(&self, request: &Request) -> bool {
        matches!(
            (self, request),
            (Open::Clock(_), Request::Clock(_))
                | (Open::Status(_), Request::Status(_))
                | (Open::Remote(_), Request::Remote(_))
                | (Open::Messages(_), Request::Messages(..))
                | (Open::Search(_), Request::Search)
                | (Open::Media(_), Request::Media)
                // The pill closes the big panel too.
                | (Open::MediaFull(_), Request::Media | Request::MediaFull(_))
                | (Open::MediaMenu(_), Request::MediaMenu(_))
        )
    }

    fn namespace(&self) -> &'static str {
        match self {
            Open::Clock(_) => clock_panel::NAMESPACE,
            Open::Status(_) => status_panel::NAMESPACE,
            Open::Remote(_) => remote_panel::NAMESPACE,
            Open::Messages(_) => messages_panel::NAMESPACE,
            Open::Search(_) => search_panel::NAMESPACE,
            Open::Media(_) => media_shelf::NAMESPACE,
            Open::MediaFull(_) => media_full::NAMESPACE,
            Open::MediaMenu(_) => media_shelf::MENU_NAMESPACE,
        }
    }
}

struct Helper {
    open: Option<(iced::window::Id, Open)>,
    /// The search box's app pictures, kept between openings.
    kept: Option<search_panel::Kept>,
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Request(Request),
    /// A panel is on screen: the typing goes to it.
    Opened(iced::window::Id),
    Clock(clock_panel::Message),
    Status(status_panel::Message),
    Remote(remote_panel::Message),
    Messages(messages_panel::Message),
    Search(search_panel::Message),
    Media(media_shelf::Message),
    MediaFull(media_full::Message),
    MediaMenu(media_shelf::MenuMessage),
}

impl Helper {
    fn close(&mut self) -> Task<Message> {
        match self.open.take() {
            Some((id, open)) => {
                if matches!(open, Open::Media(_) | Open::MediaFull(_)) {
                    media_shelf::closed();
                }
                Task::done(Message::RemoveWindow(id))
            }
            None => Task::none(),
        }
    }

    fn request(&mut self, request: Request) -> Task<Message> {
        // Gliding over the bar: switch only from another open panel.
        if let Request::Hover(inner) = request {
            // The media panels stay put: passing the clock or the
            // battery on the way to something else must not close them.
            let switch = match &self.open {
                Some((_, Open::Media(_) | Open::MediaFull(_) | Open::MediaMenu(_))) => false,
                Some((_, open)) => !open.is(&inner),
                None => false,
            };
            let passing = matches!(
                *inner,
                Request::Search | Request::Close | Request::MediaMenu(_)
            );
            return if switch && !passing {
                self.request(*inner)
            } else {
                Task::none()
            };
        }
        // Asked again for the one that is open: it closes.
        if self.open.as_ref().is_some_and(|(_, o)| o.is(&request)) {
            return self.close();
        }
        let closing = self.close();
        let (open, task) = match request {
            Request::Close | Request::Hover(_) => return closing,
            Request::Clock(x) => {
                let (s, t) = clock_panel::open(x);
                (Open::Clock(s), t.map(Message::Clock))
            }
            Request::Status(x) => {
                let (s, t) = status_panel::open(x);
                (Open::Status(s), t.map(Message::Status))
            }
            Request::Remote(x) => {
                let (s, t) = remote_panel::open(x);
                (Open::Remote(s), t.map(Message::Remote))
            }
            Request::Messages(x, conversation) => {
                // Messaging turned off in Appearance Studio (D67): nothing
                // opens.
                if !meridian_config::appearance::Appearance::load(true).messages {
                    return closing;
                }
                let s = messages_panel::open(x, conversation);
                (Open::Messages(s), Task::none())
            }
            Request::Search => {
                let (s, t) = search_panel::open(&mut self.kept);
                (Open::Search(s), t.map(Message::Search))
            }
            Request::Media => {
                // Open the full media player directly (no small shelf step).
                let (s, t) = media_full::open(false);
                (Open::MediaFull(s), t.map(Message::MediaFull))
            }
            Request::MediaFull(library) => {
                let (s, t) = media_full::open(library);
                (Open::MediaFull(s), t.map(Message::MediaFull))
            }
            Request::MediaMenu(x) => (Open::MediaMenu(media_shelf::open_menu(x)), Task::none()),
        };
        let id = iced::window::Id::unique();
        let namespace = open.namespace();
        self.open = Some((id, open));
        Task::batch([
            closing,
            Task::done(Message::NewLayerShell {
                // As every panel was before: the whole screen, above
                // everything, with the keyboard (Escape, typing).
                settings: NewLayerShellSettings {
                    size: None,
                    layer: Layer::Overlay,
                    anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                    // Below the top bar (D103): gliding over the bar's
                    // icons opens their panels.
                    exclusive_zone: Some(0),
                    margin: None,
                    keyboard_interactivity: KeyboardInteractivity::Exclusive,
                    output_option: OutputOption::Active,
                    events_transparent: false,
                    namespace: Some(namespace.to_string()),
                },
                id,
            }),
            task,
        ])
    }
}

fn update(h: &mut Helper, message: Message) -> Task<Message> {
    // A panel's own Close (Escape, a click beside it, an app opened...)
    // closes it.
    let closes = matches!(
        message,
        Message::Clock(clock_panel::Message::Close)
            | Message::Status(status_panel::Message::Close)
            | Message::Remote(remote_panel::Message::Close)
            | Message::Messages(messages_panel::Message::Close)
            | Message::Search(search_panel::Message::Close)
            | Message::Media(media_shelf::Message::Close)
            | Message::MediaFull(media_full::Message::Close)
            | Message::MediaMenu(media_shelf::MenuMessage::Close)
    );
    // Stop & Close with nothing playing: the pill goes and the menu closes
    // at once (no player to pause first).
    let idle_stop = matches!(message, Message::MediaMenu(media_shelf::MenuMessage::StopAndClose))
        && matches!(&h.open, Some((_, Open::MediaMenu(m))) if !m.has_player());
    if idle_stop {
        media_shelf::set_ready(false);
    }
    if closes || idle_stop {
        return h.close();
    }
    if let Message::Request(r) = message {
        return h.request(r);
    }
    // The shelf's [ ] and the big panel's [-]: one swaps for the other.
    let swap = match &message {
        Message::Media(media_shelf::Message::Expand) => Some(Request::MediaFull(false)),
        Message::MediaFull(media_full::Message::Collapse) => None,
        _ => None,
    };
    if let Some(next) = swap {
        let closing = h.close();
        return Task::batch([closing, h.request(next)]);
    }
    // News for a panel that has closed since is dropped.
    let Some((open_id, open)) = h.open.as_mut() else {
        return Task::none();
    };
    match (message, open) {
        (Message::Opened(id), open) if id == *open_id => match open {
            Open::Search(_) => iced::widget::operation::focus(search_panel::SEARCH_ID),
            Open::Messages(_) => iced::widget::operation::focus(meridian_shell::chat::COMPOSER),
            _ => Task::none(),
        },
        (Message::Clock(m), Open::Clock(s)) => clock_panel::update(s, m).map(Message::Clock),
        (Message::Status(m), Open::Status(s)) => status_panel::update(s, m).map(Message::Status),
        (Message::Remote(m), Open::Remote(s)) => remote_panel::update(s, m).map(Message::Remote),
        (Message::Messages(m), Open::Messages(s)) => {
            messages_panel::update(s, m).map(Message::Messages)
        }
        (Message::Search(m), Open::Search(s)) => search_panel::update(s, m).map(Message::Search),
        (Message::Media(m), Open::Media(s)) => media_shelf::update(s, m).map(Message::Media),
        (Message::MediaFull(m), Open::MediaFull(s)) => {
            // Full screen (D105, step 7): the panel also goes over the
            // top bar (and back).
            let over_bar = match m {
                media_full::Message::FullScreen(on) => Some(on),
                media_full::Message::Escape | media_full::Message::Pip => Some(false),
                _ => None,
            };
            let task = media_full::update(s, m).map(Message::MediaFull);
            match over_bar {
                Some(on) => Task::batch([
                    task,
                    Task::done(Message::ExclusiveZoneChange {
                        id: *open_id,
                        zone_size: if on { -1 } else { 0 },
                    }),
                ]),
                None => task,
            }
        }
        (Message::MediaMenu(m), Open::MediaMenu(s)) => {
            media_shelf::update_menu(s, m).map(Message::MediaMenu)
        }
        _ => Task::none(),
    }
}

fn view(h: &Helper, id: iced::window::Id) -> Element<'_, Message> {
    match &h.open {
        Some((open_id, open)) if *open_id == id => match open {
            Open::Clock(s) => clock_panel::view(s).map(Message::Clock),
            Open::Status(s) => status_panel::view(s).map(Message::Status),
            Open::Remote(s) => remote_panel::view(s).map(Message::Remote),
            Open::Messages(s) => messages_panel::view(s).map(Message::Messages),
            Open::Search(s) => search_panel::view(s).map(Message::Search),
            Open::Media(s) => media_shelf::view(s).map(Message::Media),
            Open::MediaFull(s) => media_full::view(s).map(Message::MediaFull),
            Open::MediaMenu(s) => media_shelf::view_menu(s).map(Message::MediaMenu),
        },
        _ => iced::widget::Space::new().into(),
    }
}

fn subscription(h: &Helper) -> Subscription<Message> {
    let opened = iced::event::listen_with(|event, _, id| match event {
        iced::Event::Window(iced::window::Event::Opened { .. }) => Some(Message::Opened(id)),
        _ => None,
    });
    let panel = match h.open.as_ref().map(|(_, o)| o) {
        Some(Open::Clock(s)) => clock_panel::subscription(s).map(Message::Clock),
        Some(Open::Status(s)) => status_panel::subscription(s).map(Message::Status),
        Some(Open::Remote(s)) => remote_panel::subscription(s).map(Message::Remote),
        Some(Open::Messages(s)) => messages_panel::subscription(s).map(Message::Messages),
        Some(Open::Search(s)) => search_panel::subscription(s).map(Message::Search),
        Some(Open::Media(s)) => media_shelf::subscription(s).map(Message::Media),
        Some(Open::MediaFull(s)) => media_full::subscription(s).map(Message::MediaFull),
        Some(Open::MediaMenu(_)) => media_shelf::subscription_menu().map(Message::MediaMenu),
        None => Subscription::none(),
    };
    Subscription::batch([Subscription::run(requests), opened, panel])
}

/// Requests from the socket.
fn requests() -> impl futures_util::Stream<Item = Message> {
    iced::stream::channel(8, async |mut out| {
        use futures_util::SinkExt;
        use tokio::io::AsyncBufReadExt;
        let Some(path) = socket() else { return };
        // This helper takes over: a socket left behind (or a helper being
        // replaced, after a language change) gives way.
        let _ = std::fs::remove_file(&path);
        let listener = match tokio::net::UnixListener::bind(&path) {
            Ok(l) => l,
            Err(err) => {
                tracing::warn!("panels: {err}");
                return;
            }
        };
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let mut lines = tokio::io::BufReader::new(stream).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(request) = Request::parse(&line) {
                    if out.send(Message::Request(request)).await.is_err() {
                        return;
                    }
                }
            }
        }
    })
}

/// Runs the helper; `first` is opened at once (the helper wasn't running
/// when it was asked for).
pub fn run(first: Option<Request>) -> anyhow::Result<()> {
    // A shelf left open by a helper that stopped is open no longer.
    media_shelf::closed();
    iced_layershell::daemon(
        move || {
            let mut helper = Helper {
                open: None,
                kept: None,
            };
            let task = first.clone().map_or(Task::none(), |r| helper.request(r));
            (helper, task)
        },
        || "meridian-panels".to_owned(),
        update,
        view,
    )
    .style(|_: &Helper, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Helper, _| Theme::Dark)
    .subscription(subscription)
    .settings(Settings {
        layer_settings: LayerShellSettings {
            // Nothing on screen until asked.
            start_mode: StartMode::Background,
            ..LayerShellSettings::default()
        },
        default_font: crate::style::font(),
        ..Settings::default()
    })
    .run()
    .map_err(|e| anyhow::anyhow!("panels: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_read() {
        assert_eq!(Request::parse("clock 640"), Some(Request::Clock(640.0)));
        assert_eq!(Request::parse("status 12"), Some(Request::Status(12.0)));
        assert_eq!(Request::parse("remote 900"), Some(Request::Remote(900.0)));
        assert_eq!(
            Request::parse("messages 0"),
            Some(Request::Messages(0.0, None))
        );
        assert_eq!(
            Request::parse("messages 300 dm:ada"),
            Some(Request::Messages(300.0, Some("dm:ada".into())))
        );
        assert_eq!(Request::parse("search"), Some(Request::Search));
        assert_eq!(Request::parse("close"), Some(Request::Close));
        assert_eq!(
            Request::parse("hover status 900"),
            Some(Request::Hover(Box::new(Request::Status(900.0))))
        );
        assert_eq!(Request::parse("hover nonsense 1"), None);
        assert_eq!(Request::parse("clock"), Some(Request::Clock(0.0)));
        assert_eq!(Request::parse("dance 3"), None);
    }

    #[test]
    fn the_command_line_asks_the_same() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            Request::from_args(&args(&["panel", "clock", "640"])),
            Some(Request::Clock(640.0))
        );
        assert_eq!(
            Request::from_args(&args(&["panel", "messages", "0", "dm:ada"])),
            Some(Request::Messages(0.0, Some("dm:ada".into())))
        );
        assert_eq!(
            Request::from_args(&args(&["search"])),
            Some(Request::Search)
        );
    }
}
