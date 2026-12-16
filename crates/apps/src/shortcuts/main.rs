//! Shortcuts (blueprint 7.1, Milestone 8): see and change keyboard
//! shortcuts. See docs/architecture/milestone-8.md.
//!
//! The rules (which keys are allowed, clashes, the recorder) live in
//! `meridian_wm::shortcuts`; this file is the window around them. Changes
//! are saved through the settings service, which records them on
//! organization computers; the compositor then rebuilds its table.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iced::keyboard::{key::Named, Key, Modifiers};
use iced::widget::{
    button, container, image, mouse_area, row, text, text_input, Column, Space,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Subscription, Task, Theme,
};
use meridian_config::settings::{Layers, SettingsDirs};
use meridian_config::shortcut_settings::{self, StoredShortcut};
use meridian_shell::apps;
use meridian_shell::style::Look;
use meridian_wm::shortcuts::{
    auto_name, valid_target, web_address, Opener, Opens, RecordEvent, Recorder, Recording, Slot,
    CATALOGUE,
};
use meridian_wm::{KeyCombo, Mods, Shortcuts};

// Each part lives in its own file (named after it).
mod dbus;
mod keys;
mod update;
mod widgets;
mod sections;
mod form;

use dbus::*;
use keys::*;
use update::*;
use widgets::*;
use sections::*;
use form::*;
use meridian_config::words::{t, word};

const SETTINGS_NAME: &str = "org.meridian.Settings";
const SETTINGS_PATH: &str = "/org/meridian/Settings";
const SETTINGS_IFACE: &str = "org.meridian.Settings1";
const COMP_NAME: &str = "org.meridian.Compositor";
const COMP_PATH: &str = "/org/meridian/Desktops";
const COMP_IFACE: &str = "org.meridian.Desktops1";

const CONTENT_W: f32 = 680.0;
const ROW_H: f32 = 40.0;
const CHIP_W: f32 = 160.0;
const TILE: u32 = 22;
/// How long "Saved" stays beside a row.
const NOTE_TIME: Duration = Duration::from_secs(3);
/// How long a refusal ("Already used for …") stays.
const REFUSAL_TIME: Duration = Duration::from_secs(6);

/// The standard keys every app has (blueprint 7.1, "In every app").
const IN_EVERY_APP: &[(&str, &str)] = &[
    (word("Open all apps"), "Super"),
    (word("Rename"), "F2"),
    (word("Cut, copy, paste"), word("Ctrl+X, Ctrl+C, Ctrl+V")),
    (word("Undo"), word("Ctrl+Z")),
    (word("Select all"), word("Ctrl+A")),
    (word("Close the window"), word("Alt+F4")),
    (word("Back and forward in Nexus"), word("Alt+Left, Alt+Right")),
];

/// What is being recorded.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Target {
    System(&'static str),
    Custom(usize),
    /// The keys of the shortcut being added.
    New,
}

impl Target {
    fn slot(&self) -> Slot {
        match self {
            Target::System(id) => Slot::System(id),
            Target::Custom(i) => Slot::Custom(*i),
            Target::New => Slot::Custom(usize::MAX),
        }
    }
}

#[derive(Debug, Clone)]
enum Note {
    Saved,
    Refused(String),
}

/// "Add a shortcut".
#[derive(Debug, Clone)]
struct Form {
    opens: Opens,
    app: Option<String>,
    file: Option<PathBuf>,
    web: String,
    filter: String,
    keys: Option<KeyCombo>,
}

impl Form {
    fn new() -> Self {
        Self {
            opens: Opens::App,
            app: None,
            file: None,
            web: String::new(),
            filter: String::new(),
            keys: None,
        }
    }

    /// The checked target, if one is chosen.
    fn target(&self) -> Option<String> {
        let raw = match self.opens {
            Opens::App => self.app.clone()?,
            Opens::File => self.file.as_ref()?.to_string_lossy().into_owned(),
            Opens::Web => web_address(&self.web)?,
        };
        valid_target(self.opens, &raw).ok()
    }
}

struct App {
    look: Look,
    layers: Layers,
    organization: bool,
    table: Shortcuts,
    custom: Vec<StoredShortcut>,
    it: Vec<StoredShortcut>,
    query: String,
    recording: Option<(Target, Recorder)>,
    started: Instant,
    notes: HashMap<Target, (Note, Instant)>,
    form: Option<Form>,
    catalogue: Vec<apps::App>,
    files: Vec<PathBuf>,
    tiles: HashMap<String, image::Handle>,
    /// "All shortcuts are back to their defaults" is showing.
    reset_note: Option<Instant>,
}

#[derive(Debug, Clone)]
enum Message {
    Query(String),
    Record(Target),
    Key(Key, Modifiers),
    Tick,
    Unfocused,
    CloseRequested,
    Background,
    ResetOne(&'static str),
    ResetAll,
    Delete(usize),
    AddShortcut,
    FormOpens(Opens),
    FormApp(String),
    FormFile(PathBuf),
    FormWeb(String),
    FormFilter(String),
    FormSave,
    FormCancel,
    Saved(Result<(), String>, Target),
    ResetDone(Result<(), String>),
    Nothing,
}

fn view(m: &App) -> Element<'_, Message> {
    let look = m.look;
    let search = text_input(t("Search shortcuts…"), &m.query)
        .on_input(Message::Query)
        .size(14)
        .padding(10);
    let mut body = Column::new().push(search).spacing(4);
    if let Some(s) = system_section(m) {
        body = body.push(s);
    }
    body = body.push(custom_section(m));
    for s in [fixed_section(m), it_section(m), reference_section(m)]
        .into_iter()
        .flatten()
    {
        body = body.push(s);
    }
    let any_changed = CATALOGUE
        .iter()
        .any(|c| c.changeable && !m.is_default(c.id) && !m.locked(c.id));
    let mut foot = row![Space::new().width(Length::Fill)]
        .align_y(Alignment::Center)
        .spacing(10);
    if m.reset_note.is_some() {
        foot = foot.push(
            text(t("All shortcuts are back to their defaults"))
                .size(12)
                .color(look.accent),
        );
    }
    foot = foot.push(small_button(
        look,
        t("Reset all shortcuts"),
        any_changed.then_some(Message::ResetAll),
    ));
    body = body.push(container(foot).padding(iced::Padding::from([16, 0])));
    let page = container(body.max_width(CONTENT_W))
        .center_x(Length::Fill)
        .padding(20);
    mouse_area(
        container(meridian_shell::style::scroll(look, page).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(look.dark)),
                text_color: Some(look.text),
                ..container::Style::default()
            }),
    )
    .on_press(Message::Background)
    .into()
}

fn subscription(m: &App) -> Subscription<Message> {
    let events = iced::event::listen_with(|event, _status, _window| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            Some(Message::Key(key, modifiers))
        }
        iced::Event::Window(iced::window::Event::Unfocused) => Some(Message::Unfocused),
        iced::Event::Window(iced::window::Event::CloseRequested) => Some(Message::CloseRequested),
        _ => None,
    });
    let busy = m.recording.is_some() || !m.notes.is_empty() || m.reset_note.is_some();
    if busy {
        Subscription::batch([
            events,
            iced::time::every(Duration::from_millis(250)).map(|_| Message::Tick),
        ])
    } else {
        events
    }
}

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let look = Look::load();
    iced::application(
        move || {
            let (layers, organization) = load_layers();
            let mut app = App {
                look,
                layers,
                organization,
                table: Shortcuts::defaults(),
                custom: Vec::new(),
                it: Vec::new(),
                query: String::new(),
                recording: None,
                started: Instant::now(),
                notes: HashMap::new(),
                form: None,
                catalogue: apps::load(),
                files: Vec::new(),
                tiles: HashMap::new(),
                reset_note: None,
            };
            app.reload();
            let ids: Vec<String> = app.catalogue.iter().map(|a| a.id.clone()).collect();
            for id in ids {
                app.tile(&id);
            }
            (app, Task::none())
        },
        update,
        view,
    )
    .title(|_: &App| t("Shortcuts").to_string())
    .theme(move |_: &App| look.theme())
    .style(|_: &App, t: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: t.palette().text,
    })
    .default_font(look.font)
    .subscription(subscription)
    .exit_on_close_request(false)
    .window(iced::window::Settings {
        // See-through themes, with blur behind (D88).
        transparent: true,
        size: iced::Size::new(760.0, 680.0),
        // Never smaller than its content needs (blueprint, "Windows must
        // never collapse").
        min_size: Some(iced::Size::new(560.0, 420.0)),
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: "meridian-shortcuts".into(),
            ..Default::default()
        },
        ..iced::window::Settings::default()
    })
    .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, ctrl: bool, alt: bool, shift: bool) -> Option<RecordEvent> {
        let mut mods = Modifiers::empty();
        mods.set(Modifiers::CTRL, ctrl);
        mods.set(Modifiers::ALT, alt);
        mods.set(Modifiers::SHIFT, shift);
        record_event(&key, mods)
    }

    #[test]
    fn keys_get_the_compositors_names() {
        let ch = |c: &str| Key::Character(c.into());
        assert_eq!(
            press(ch("d"), true, true, false),
            Some(RecordEvent::Key(Some(
                "Ctrl+Alt+D".parse().unwrap_or_else(|e| panic!("{e}"))
            )))
        );
        assert_eq!(
            press(Key::Named(Named::ArrowRight), true, true, false),
            Some(RecordEvent::Key(Some(
                "Ctrl+Alt+Right".parse().unwrap_or_else(|e| panic!("{e}"))
            )))
        );
        // Shift gives the unshifted key's name, as in the compositor.
        assert_eq!(
            press(ch("S"), true, false, true),
            Some(RecordEvent::Key(Some(
                "Ctrl+Shift+S".parse().unwrap_or_else(|e| panic!("{e}"))
            )))
        );
        // Keys of other languages keep their xkb names.
        assert_eq!(key_name(&ch("é")).as_deref(), Some("eacute"));
        assert_eq!(key_name(&ch(",")).as_deref(), Some("comma"));
        // Modifiers alone keep recording going; Escape cancels.
        assert_eq!(
            press(Key::Named(Named::Control), true, false, false),
            Some(RecordEvent::Key(None))
        );
        assert_eq!(
            press(Key::Named(Named::Escape), false, false, false),
            Some(RecordEvent::Escape)
        );
    }

    #[test]
    fn the_form_only_accepts_real_targets() {
        let mut f = Form::new();
        assert_eq!(f.target(), None);
        f.app = Some("vlc.desktop".into());
        assert_eq!(f.target().as_deref(), Some("vlc.desktop"));
        f.opens = Opens::Web;
        f.web = "example".into();
        assert_eq!(f.target(), None);
        f.web = "example.org".into();
        assert_eq!(f.target().as_deref(), Some("https://example.org"));
        f.opens = Opens::File;
        f.file = Some(PathBuf::from("/home/amina/Documents/a.pdf"));
        assert_eq!(f.target().as_deref(), Some("/home/amina/Documents/a.pdf"));
    }
}
