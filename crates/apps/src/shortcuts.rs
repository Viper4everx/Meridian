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
    button, column, container, image, mouse_area, row, scrollable, text, text_input, Column, Space,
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
    ("Open all apps", "Super"),
    ("Rename", "F2"),
    ("Cut, copy, paste", "Ctrl+X, Ctrl+C, Ctrl+V"),
    ("Undo", "Ctrl+Z"),
    ("Select all", "Ctrl+A"),
    ("Close the window", "Alt+F4"),
    ("Back and forward in Nexus", "Alt+Left, Alt+Right"),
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

// ------------------------------------------------------------ talking

async fn settings_call<B>(method: &'static str, body: B) -> Result<(), String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    let conn = zbus::Connection::session()
        .await
        .map_err(|e| e.to_string())?;
    conn.call_method(
        Some(SETTINGS_NAME),
        SETTINGS_PATH,
        Some(SETTINGS_IFACE),
        method,
        &body,
    )
    .await
    .map(|_| ())
    .map_err(|e| match e {
        zbus::Error::MethodError(_, Some(detail), _) => detail,
        other => other.to_string(),
    })
}

/// Turns the compositor's system shortcuts off while recording (it turns
/// them back on by itself after 12 seconds).
async fn pause(on: bool) {
    let result = async {
        let conn = zbus::Connection::session().await?;
        conn.call_method(
            Some(COMP_NAME),
            COMP_PATH,
            Some(COMP_IFACE),
            "PauseShortcuts",
            &(on,),
        )
        .await?;
        zbus::Result::Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!("could not pause shortcuts: {err}");
    }
}

fn load_layers() -> (Layers, bool) {
    let (purpose, _) = meridian_config::read_purpose(Path::new(meridian_config::PURPOSE_FILE));
    (
        Layers::load(&SettingsDirs::installed(true), purpose),
        purpose.is_organization(),
    )
}

fn openers(items: &[StoredShortcut]) -> Vec<Opener> {
    items
        .iter()
        .filter_map(|s| Opener::from_fields(&s.name, &s.opens, &s.target, &s.keys).ok())
        .collect()
}

/// The files a custom shortcut can open: the person's own folders, two
/// levels deep, at most 400.
fn home_files() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for folder in ["Documents", "Downloads", "Pictures", "Music", "Videos"] {
        collect(&home.join(folder), 2, &mut out);
    }
    out.sort();
    out.truncate(400);
    out
}

fn collect(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let hidden = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with('.'));
        if hidden {
            continue;
        }
        if path.is_dir() {
            if depth > 1 {
                collect(&path, depth - 1, out);
            }
        } else {
            out.push(path);
        }
    }
}

// ------------------------------------------------------------ keys

/// The key's name the way the compositor names it (xkb key names, lower
/// case: "d", "right", "space", "eacute").
fn key_name(key: &Key) -> Option<String> {
    match key {
        Key::Named(named) => {
            let name = match named {
                Named::ArrowRight => "right",
                Named::ArrowLeft => "left",
                Named::ArrowUp => "up",
                Named::ArrowDown => "down",
                Named::Space => "space",
                Named::Enter => "return",
                Named::Tab => "tab",
                Named::Home => "home",
                Named::End => "end",
                Named::PageUp => "prior",
                Named::PageDown => "next",
                Named::Insert => "insert",
                Named::Delete => "delete",
                Named::Backspace => "backspace",
                Named::F1 => "f1",
                Named::F2 => "f2",
                Named::F3 => "f3",
                Named::F4 => "f4",
                Named::F5 => "f5",
                Named::F6 => "f6",
                Named::F7 => "f7",
                Named::F8 => "f8",
                Named::F9 => "f9",
                Named::F10 => "f10",
                Named::F11 => "f11",
                Named::F12 => "f12",
                _ => return None,
            };
            Some(name.to_string())
        }
        Key::Character(c) => {
            let ch = c.chars().next()?.to_lowercase().next()?;
            let sym = xkbcommon::xkb::utf32_to_keysym(ch as u32);
            let name = xkbcommon::xkb::keysym_get_name(sym);
            (!name.is_empty() && name != "NoSymbol").then(|| name.to_ascii_lowercase())
        }
        Key::Unidentified => None,
    }
}

fn is_modifier(key: &Key) -> bool {
    matches!(
        key,
        Key::Named(
            Named::Control
                | Named::Alt
                | Named::Shift
                | Named::Super
                | Named::Meta
                | Named::AltGraph
        )
    )
}

/// What a key press means while recording.
fn record_event(key: &Key, mods: Modifiers) -> Option<RecordEvent> {
    if *key == Key::Named(Named::Escape) && !mods.control() && !mods.alt() {
        return Some(RecordEvent::Escape);
    }
    if is_modifier(key) {
        return Some(RecordEvent::Key(None));
    }
    let name = key_name(key)?;
    Some(RecordEvent::Key(Some(KeyCombo {
        mods: Mods {
            ctrl: mods.control(),
            alt: mods.alt(),
            shift: mods.shift(),
            logo: mods.logo(),
        },
        key: name,
    })))
}

// ------------------------------------------------------------ updating

impl App {
    fn reload(&mut self) {
        let (layers, organization) = load_layers();
        self.custom = shortcut_settings::custom(&layers);
        self.it = if organization {
            shortcut_settings::it(&layers)
        } else {
            Vec::new()
        };
        self.table = Shortcuts::build(
            |id| shortcut_settings::system_keys(&layers, id),
            &openers(&self.custom),
            &openers(&self.it),
        );
        self.layers = layers;
        self.organization = organization;
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn locked(&self, id: &str) -> bool {
        self.layers.get("shortcuts", id).is_some_and(|e| e.locked)
    }

    fn keys_text(&self, id: &str) -> String {
        self.table
            .keys_of(id)
            .map(ToString::to_string)
            .or_else(|| meridian_wm::shortcuts::system(id).map(|c| c.default.to_string()))
            .unwrap_or_default()
    }

    fn is_default(&self, id: &str) -> bool {
        let default =
            meridian_wm::shortcuts::system(id).and_then(|c| c.default.parse::<KeyCombo>().ok());
        self.table.keys_of(id) == default.as_ref()
    }

    fn matches(&self, words: &[&str]) -> bool {
        let q = self.query.trim().to_lowercase();
        q.is_empty() || words.iter().any(|w| w.to_lowercase().contains(&q))
    }

    fn app_name(&self, id: &str) -> Option<String> {
        self.catalogue
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone())
    }

    fn tile(&mut self, id: &str) -> Option<image::Handle> {
        if let Some(h) = self.tiles.get(id) {
            return Some(h.clone());
        }
        let app = self.catalogue.iter().find(|a| a.id == id)?;
        let h = meridian_shell::symbols::app_tile(app, TILE);
        self.tiles.insert(id.to_string(), h.clone());
        Some(h)
    }

    fn stop_recording(&mut self) -> Task<Message> {
        if self.recording.take().is_some() {
            return Task::perform(pause(false), |()| Message::Nothing);
        }
        Task::none()
    }

    fn note(&mut self, target: Target, note: Note) {
        self.notes.insert(target, (note, Instant::now()));
    }

    /// The recorder has a combination: check it and save it.
    fn pressed(&mut self, target: Target, combo: KeyCombo) -> Task<Message> {
        let stop = self.stop_recording();
        if let Err(refusal) = self.table.check(&combo, &target.slot()) {
            self.note(target, Note::Refused(refusal.to_string()));
            return stop;
        }
        let save = match &target {
            Target::System(id) => {
                let id: &'static str = id;
                let is_default = meridian_wm::shortcuts::system(id)
                    .and_then(|c| c.default.parse::<KeyCombo>().ok())
                    .as_ref()
                    == Some(&combo);
                if is_default {
                    Task::perform(settings_call("Reset", ("shortcuts", id)), move |r| {
                        Message::Saved(r, Target::System(id))
                    })
                } else {
                    let value = format!("\"{combo}\"");
                    Task::perform(settings_call("Set", ("shortcuts", id, value)), move |r| {
                        Message::Saved(r, Target::System(id))
                    })
                }
            }
            Target::Custom(i) => {
                let i = *i;
                let mut list = self.custom.clone();
                if let Some(item) = list.get_mut(i) {
                    item.keys = combo.to_string();
                }
                self.save_custom(list, Target::Custom(i))
            }
            Target::New => {
                if let Some(form) = self.form.as_mut() {
                    form.keys = Some(combo);
                }
                Task::none()
            }
        };
        Task::batch([stop, save])
    }

    fn save_custom(&self, list: Vec<StoredShortcut>, target: Target) -> Task<Message> {
        let text = shortcut_settings::list_text(&list);
        Task::perform(
            settings_call("Set", ("custom_shortcuts", "list", text)),
            move |r| Message::Saved(r, target.clone()),
        )
    }
}

fn update(m: &mut App, message: Message) -> Task<Message> {
    // Recording ends cleanly when anything else is clicked (blueprint).
    let clicks = !matches!(
        message,
        Message::Key(..)
            | Message::Tick
            | Message::Saved(..)
            | Message::ResetDone(_)
            | Message::Nothing
    );
    let mut first = Task::none();
    if clicks && m.recording.is_some() {
        if let Message::Record(t) = &message {
            if m.recording.as_ref().is_some_and(|(r, _)| r == t) {
                // Clicking the same chip again cancels.
                return m.stop_recording();
            }
        }
        first = m.stop_recording();
    }
    let rest = match message {
        Message::Query(q) => {
            m.query = q;
            Task::none()
        }
        Message::Record(target) => {
            m.notes.remove(&target);
            m.recording = Some((target, Recorder::start(m.now_ms())));
            Task::perform(pause(true), |()| Message::Nothing)
        }
        Message::Key(key, mods) => {
            let Some((target, mut recorder)) = m.recording.clone() else {
                return Task::none();
            };
            let Some(event) = record_event(&key, mods) else {
                return Task::none();
            };
            if event == RecordEvent::Key(None) {
                recorder.activity(m.now_ms());
            }
            let state = recorder.feed(event).clone();
            m.recording = Some((target.clone(), recorder));
            match state {
                Recording::Waiting => Task::none(),
                Recording::Cancelled => m.stop_recording(),
                Recording::Pressed(combo) => m.pressed(target, combo),
            }
        }
        Message::Tick => {
            if let Some((target, mut recorder)) = m.recording.clone() {
                let state = recorder.feed(RecordEvent::Tick(m.now_ms())).clone();
                m.recording = Some((target, recorder));
                if state == Recording::Cancelled {
                    return m.stop_recording();
                }
            }
            let now = Instant::now();
            m.notes.retain(|_, (note, at)| {
                let keep = match note {
                    Note::Saved => NOTE_TIME,
                    Note::Refused(_) => REFUSAL_TIME,
                };
                now.duration_since(*at) < keep
            });
            if m.reset_note
                .is_some_and(|at| now.duration_since(at) >= NOTE_TIME)
            {
                m.reset_note = None;
            }
            Task::none()
        }
        Message::Unfocused | Message::Background => Task::none(),
        Message::CloseRequested => {
            // Shortcuts back on before the window goes.
            Task::batch([
                Task::perform(pause(false), |()| Message::Nothing),
                iced::exit(),
            ])
        }
        Message::ResetOne(id) => {
            Task::perform(settings_call("Reset", ("shortcuts", id)), move |r| {
                Message::Saved(r, Target::System(id))
            })
        }
        Message::ResetAll => {
            let ids: Vec<&'static str> = CATALOGUE
                .iter()
                .filter(|c| c.changeable && !m.locked(c.id))
                .map(|c| c.id)
                .collect();
            Task::perform(
                async move {
                    for id in ids {
                        settings_call("Reset", ("shortcuts", id)).await?;
                    }
                    Ok(())
                },
                Message::ResetDone,
            )
        }
        Message::Delete(i) => {
            let mut list = m.custom.clone();
            if i < list.len() {
                list.remove(i);
            }
            m.notes.remove(&Target::Custom(i));
            m.save_custom(list, Target::New)
        }
        Message::AddShortcut => {
            if m.files.is_empty() {
                m.files = home_files();
            }
            m.form = Some(Form::new());
            Task::none()
        }
        Message::FormOpens(opens) => {
            if let Some(f) = m.form.as_mut() {
                f.opens = opens;
                f.filter.clear();
            }
            Task::none()
        }
        Message::FormApp(id) => {
            if let Some(f) = m.form.as_mut() {
                f.app = Some(id);
            }
            Task::none()
        }
        Message::FormFile(p) => {
            if let Some(f) = m.form.as_mut() {
                f.file = Some(p);
            }
            Task::none()
        }
        Message::FormWeb(w) => {
            if let Some(f) = m.form.as_mut() {
                f.web = w;
            }
            Task::none()
        }
        Message::FormFilter(q) => {
            if let Some(f) = m.form.as_mut() {
                f.filter = q;
            }
            Task::none()
        }
        Message::FormCancel => {
            m.form = None;
            m.notes.remove(&Target::New);
            Task::none()
        }
        Message::FormSave => {
            let Some(form) = m.form.clone() else {
                return Task::none();
            };
            let (Some(target), Some(keys)) = (form.target(), form.keys.clone()) else {
                return Task::none();
            };
            if let Err(refusal) = m.table.check(&keys, &Target::New.slot()) {
                m.note(Target::New, Note::Refused(refusal.to_string()));
                return Task::none();
            }
            let app_name = (form.opens == Opens::App)
                .then(|| m.app_name(&target))
                .flatten();
            let mut list = m.custom.clone();
            list.push(StoredShortcut {
                name: auto_name(form.opens, &target, app_name.as_deref()),
                opens: form.opens.as_str().to_string(),
                target,
                keys: keys.to_string(),
            });
            let index = list.len() - 1;
            m.form = None;
            m.save_custom(list, Target::Custom(index))
        }
        Message::Saved(result, target) => {
            m.reload();
            match result {
                Ok(()) => m.note(target, Note::Saved),
                Err(why) => m.note(target, Note::Refused(format!("Not saved: {why}"))),
            }
            Task::none()
        }
        Message::ResetDone(result) => {
            m.reload();
            m.notes.clear();
            if result.is_ok() {
                m.reset_note = Some(Instant::now());
            }
            Task::none()
        }
        Message::Nothing => Task::none(),
    };
    Task::batch([first, rest])
}

// ------------------------------------------------------------ drawing

fn bold() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    }
}

fn heading<'a>(look: Look, label: &'a str) -> Element<'a, Message> {
    container(text(label).size(12).font(bold()).color(look.text_2))
        .padding(iced::Padding::from([16, 4]).bottom(6))
        .into()
}

fn note_line<'a>(look: Look, note: Option<&Note>) -> Option<Element<'a, Message>> {
    let (words, color) = match note? {
        Note::Saved => ("Saved".to_string(), look.accent),
        Note::Refused(why) => (why.clone(), Color::from_rgb8(0xF0, 0x8A, 0x8A)),
    };
    Some(
        container(text(words).size(12).color(color))
            .padding(iced::Padding::from([0, 8]).bottom(6))
            .into(),
    )
}

/// The key-chip button; "Press keys…" while recording.
fn chip<'a>(
    look: Look,
    label: String,
    recording: bool,
    press: Option<Message>,
) -> Element<'a, Message> {
    let label = if recording {
        "Press keys…".to_string()
    } else {
        label
    };
    let enabled = press.is_some();
    button(container(text(label).size(13)).center_x(Length::Fill))
        .width(CHIP_W)
        .padding(iced::Padding::from([6, 10]))
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if recording {
                Color {
                    a: 0.18,
                    ..look.accent
                }
            } else if enabled && status == button::Status::Hovered {
                look.surface_3
            } else {
                look.surface_2
            })),
            text_color: if enabled { look.text } else { look.text_2 },
            border: Border {
                color: if recording { look.accent } else { look.line },
                width: 1.0,
                radius: 6.0.into(),
            },
            ..button::Style::default()
        })
        .on_press_maybe(press)
        .into()
}

fn small_button<'a>(look: Look, label: &'a str, press: Option<Message>) -> Element<'a, Message> {
    let enabled = press.is_some();
    button(text(label).size(13))
        .padding(iced::Padding::from([6, 12]))
        .style(move |_, status| button::Style {
            background: (enabled && status == button::Status::Hovered).then_some(
                Background::Color(Color {
                    a: 0.08,
                    ..look.ink
                }),
            ),
            text_color: if enabled {
                look.text
            } else {
                Color {
                    a: 0.35,
                    ..look.text_2
                }
            },
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press_maybe(press)
        .into()
}

fn line<'a>(name: Element<'a, Message>, rest: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut r = iced::widget::Row::new()
        .push(container(name).width(Length::Fill))
        .spacing(10)
        .align_y(Alignment::Center)
        .height(ROW_H);
    for e in rest {
        r = r.push(e);
    }
    container(r).padding(iced::Padding::from([0, 8])).into()
}

fn card<'a>(look: Look, content: Element<'a, Message>) -> Element<'a, Message> {
    container(content)
        .padding(6)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            border: Border {
                color: look.line,
                width: 1.0,
                radius: look.radius.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn system_section(m: &App) -> Option<Element<'_, Message>> {
    let look = m.look;
    let mut col = Column::new();
    let mut any = false;
    for c in CATALOGUE.iter().filter(|c| c.changeable && c.shown()) {
        let keys = m.keys_text(c.id);
        if !m.matches(&[c.name, &keys]) {
            continue;
        }
        any = true;
        let target = Target::System(c.id);
        let recording = m.recording.as_ref().is_some_and(|(t, _)| *t == target);
        let locked = m.locked(c.id);
        let mut rest = vec![chip(
            look,
            keys,
            recording,
            (!locked).then(|| Message::Record(target.clone())),
        )];
        if locked {
            rest.push(
                container(text("Managed").size(12).color(look.text_2))
                    .width(70)
                    .into(),
            );
        } else {
            rest.push(
                container(small_button(
                    look,
                    "Reset",
                    (!m.is_default(c.id)).then_some(Message::ResetOne(c.id)),
                ))
                .width(70)
                .into(),
            );
        }
        col = col.push(line(text(c.name).size(14).into(), rest));
        if let Some(n) = note_line(look, m.notes.get(&target).map(|(n, _)| n)) {
            col = col.push(n);
        }
    }
    any.then(|| column![heading(look, "Your shortcuts"), card(look, col.into())].into())
}

fn custom_section(m: &App) -> Element<'_, Message> {
    let look = m.look;
    let mut col = Column::new();
    for (i, s) in m.custom.iter().enumerate() {
        if !m.matches(&[&s.name, &s.keys, &s.target]) {
            continue;
        }
        let target = Target::Custom(i);
        let recording = m.recording.as_ref().is_some_and(|(t, _)| *t == target);
        let keys = s
            .keys
            .parse::<KeyCombo>()
            .map(|k| k.to_string())
            .unwrap_or_else(|_| s.keys.clone());
        let mut name_row = row![].spacing(10).align_y(Alignment::Center);
        if s.opens == "app" {
            if let Some(h) = m.tiles.get(&s.target) {
                name_row = name_row.push(image(h.clone()).width(TILE as f32).height(TILE as f32));
            }
        }
        name_row = name_row.push(text(s.name.clone()).size(14));
        col = col.push(line(
            name_row.into(),
            vec![
                chip(look, keys, recording, Some(Message::Record(target.clone()))),
                container(small_button(look, "Delete", Some(Message::Delete(i))))
                    .width(70)
                    .into(),
            ],
        ));
        if let Some(n) = note_line(look, m.notes.get(&target).map(|(n, _)| n)) {
            col = col.push(n);
        }
    }
    let has_rows = !m.custom.is_empty();
    if m.form.is_none() {
        // The whole row is the button.
        col = col.push(
            button(text("+  Add a shortcut").size(13))
                .width(Length::Fill)
                .padding(iced::Padding::from([10, 12]))
                .style(move |_, status| button::Style {
                    background: (status == button::Status::Hovered).then_some(Background::Color(
                        Color {
                            a: 0.06,
                            ..look.ink
                        },
                    )),
                    text_color: look.text,
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press(Message::AddShortcut),
        );
    }
    let mut out = column![heading(look, "Custom shortcuts")];
    // No empty box while the form is open and nothing is saved yet.
    if has_rows || m.form.is_none() {
        out = out.push(card(look, col.into()));
    }
    if let Some(form) = &m.form {
        out = out.push(Space::new().height(8)).push(form_view(m, form));
    }
    out.into()
}

fn segment<'a>(look: Look, label: &'a str, on: bool, press: Message) -> Element<'a, Message> {
    button(text(label).size(13))
        .padding(iced::Padding::from([6, 14]))
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if on {
                Color {
                    a: 0.22,
                    ..look.accent
                }
            } else if status == button::Status::Hovered {
                look.surface_3
            } else {
                look.surface_2
            })),
            text_color: look.text,
            border: Border {
                color: if on { look.accent } else { look.line },
                width: 1.0,
                radius: 6.0.into(),
            },
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

fn pick_row<'a>(
    look: Look,
    on: bool,
    content: Element<'a, Message>,
    press: Message,
) -> Element<'a, Message> {
    button(content)
        .width(Length::Fill)
        .padding(iced::Padding::from([5, 8]))
        .style(move |_, status| button::Style {
            background: (on || status == button::Status::Hovered).then_some(Background::Color(
                if on {
                    Color {
                        a: 0.18,
                        ..look.accent
                    }
                } else {
                    Color {
                        a: 0.06,
                        ..look.ink
                    }
                },
            )),
            text_color: look.text,
            border: Border {
                radius: 5.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

fn form_view<'a>(m: &'a App, form: &'a Form) -> Element<'a, Message> {
    let look = m.look;
    let label = |t: &'a str| -> Element<'a, Message> {
        container(text(t).size(13).color(look.text_2))
            .width(100)
            .into()
    };
    // Opens.
    let opens = row![
        label("Opens"),
        segment(
            look,
            "App",
            form.opens == Opens::App,
            Message::FormOpens(Opens::App)
        ),
        segment(
            look,
            "File",
            form.opens == Opens::File,
            Message::FormOpens(Opens::File)
        ),
        segment(
            look,
            "Web page",
            form.opens == Opens::Web,
            Message::FormOpens(Opens::Web)
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    // Which one.
    let filter_box = text_input("Filter…", &form.filter)
        .on_input(Message::FormFilter)
        .size(13)
        .padding(6);
    let which: Element<'a, Message> = match form.opens {
        Opens::App => {
            let q = form.filter.trim().to_lowercase();
            let mut list = Column::new().spacing(2);
            for a in m
                .catalogue
                .iter()
                .filter(|a| q.is_empty() || a.name.to_lowercase().contains(&q))
            {
                let mut r = row![].spacing(10).align_y(Alignment::Center);
                if let Some(h) = m.tiles.get(&a.id) {
                    r = r.push(image(h.clone()).width(TILE as f32).height(TILE as f32));
                }
                r = r.push(text(a.name.clone()).size(13));
                list = list.push(pick_row(
                    look,
                    form.app.as_deref() == Some(a.id.as_str()),
                    r.into(),
                    Message::FormApp(a.id.clone()),
                ));
            }
            column![filter_box, scrollable(list).height(150)]
                .spacing(6)
                .into()
        }
        Opens::File => {
            let q = form.filter.trim().to_lowercase();
            let home = std::env::var("HOME").unwrap_or_default();
            let mut list = Column::new().spacing(2);
            let shown: Vec<&PathBuf> = m
                .files
                .iter()
                .filter(|p| q.is_empty() || p.to_string_lossy().to_lowercase().contains(&q))
                .take(200)
                .collect();
            if shown.is_empty() {
                list = list.push(
                    container(
                        text("No files in Documents, Downloads, Pictures, Music or Videos")
                            .size(13)
                            .color(look.text_2),
                    )
                    .padding(8),
                );
            }
            for p in shown {
                let full = p.to_string_lossy();
                let short = full
                    .strip_prefix(&format!("{home}/"))
                    .unwrap_or(&full)
                    .to_string();
                list = list.push(pick_row(
                    look,
                    form.file.as_ref() == Some(p),
                    text(short).size(13).into(),
                    Message::FormFile(p.clone()),
                ));
            }
            column![filter_box, scrollable(list).height(150)]
                .spacing(6)
                .into()
        }
        Opens::Web => {
            let hint: Element<'a, Message> =
                if form.web.trim().is_empty() || web_address(&form.web).is_some() {
                    Space::new().height(0).into()
                } else {
                    text("Type a web address, like example.org")
                        .size(12)
                        .color(look.text_2)
                        .into()
                };
            column![
                text_input("example.org", &form.web)
                    .on_input(Message::FormWeb)
                    .size(13)
                    .padding(6),
                hint
            ]
            .spacing(4)
            .into()
        }
    };
    let which = row![label("Which one"), container(which).width(Length::Fill)].spacing(8);
    // Keys.
    let recording = m.recording.as_ref().is_some_and(|(t, _)| *t == Target::New);
    let keys_label = form
        .keys
        .as_ref()
        .map_or_else(|| "Choose keys".to_string(), ToString::to_string);
    let keys = row![
        label("Keys"),
        chip(
            look,
            keys_label,
            recording,
            Some(Message::Record(Target::New))
        )
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let ready = form.target().is_some() && form.keys.is_some();
    let name = form.target().map(|t| {
        let app_name = (form.opens == Opens::App).then(|| m.app_name(&t)).flatten();
        auto_name(form.opens, &t, app_name.as_deref())
    });
    let mut col = column![
        text("Add a shortcut").size(15).font(bold()),
        opens,
        which,
        keys,
    ]
    .spacing(12);
    if let Some(n) = note_line(look, m.notes.get(&Target::New).map(|(n, _)| n)) {
        col = col.push(n);
    }
    let save_label = name.map_or_else(|| "Save".to_string(), |n| format!("Save \"{n}\""));
    col = col.push(
        row![
            Space::new().width(Length::Fill),
            small_button(look, "Cancel", Some(Message::FormCancel)),
            button(text(save_label).size(13))
                .padding(iced::Padding::from([6, 14]))
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(if ready {
                        look.accent
                    } else {
                        look.surface_3
                    })),
                    text_color: if ready { look.on_accent } else { look.text_2 },
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press_maybe(ready.then_some(Message::FormSave)),
        ]
        .spacing(8),
    );
    card(look, container(col).padding(10).into())
}

fn fixed_section(m: &App) -> Option<Element<'_, Message>> {
    let look = m.look;
    let mut col = Column::new();
    let mut any = false;
    for c in CATALOGUE.iter().filter(|c| !c.changeable && c.shown()) {
        if !m.matches(&[c.name, c.default]) {
            continue;
        }
        any = true;
        col = col.push(line(
            text(c.name).size(14).into(),
            vec![container(text(c.default).size(13).color(look.text_2))
                .width(CHIP_W + 80.0)
                .into()],
        ));
    }
    any.then(|| column![heading(look, "Fixed"), card(look, col.into())].into())
}

fn it_section(m: &App) -> Option<Element<'_, Message>> {
    if !m.organization || m.it.is_empty() {
        return None;
    }
    let look = m.look;
    let mut col = Column::new();
    let mut any = false;
    for s in &m.it {
        if !m.matches(&[&s.name, &s.keys]) {
            continue;
        }
        any = true;
        let keys = s
            .keys
            .parse::<KeyCombo>()
            .map(|k| k.to_string())
            .unwrap_or_else(|_| s.keys.clone());
        col = col.push(line(
            text(s.name.clone()).size(14).into(),
            vec![
                container(text(keys).size(13).color(look.text_2))
                    .width(CHIP_W)
                    .into(),
                container(text("Managed").size(12).color(look.text_2))
                    .width(70)
                    .into(),
            ],
        ));
    }
    any.then(|| column![heading(look, "Set by IT"), card(look, col.into())].into())
}

fn reference_section(m: &App) -> Option<Element<'_, Message>> {
    let look = m.look;
    let mut col = Column::new();
    let mut any = false;
    for (what, keys) in IN_EVERY_APP {
        if !m.matches(&[what, keys]) {
            continue;
        }
        any = true;
        col = col.push(line(
            text(*what).size(14).into(),
            vec![container(text(*keys).size(13).color(look.text_2))
                .width(CHIP_W + 80.0)
                .into()],
        ));
    }
    any.then(|| column![heading(look, "In every app"), card(look, col.into())].into())
}

fn view(m: &App) -> Element<'_, Message> {
    let look = m.look;
    let search = text_input("Search shortcuts…", &m.query)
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
            text("All shortcuts are back to their defaults")
                .size(12)
                .color(look.accent),
        );
    }
    foot = foot.push(small_button(
        look,
        "Reset all shortcuts",
        any_changed.then_some(Message::ResetAll),
    ));
    body = body.push(container(foot).padding(iced::Padding::from([16, 0])));
    let page = container(body.max_width(CONTENT_W))
        .center_x(Length::Fill)
        .padding(20);
    mouse_area(
        container(scrollable(page).height(Length::Fill))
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
    .title(|_: &App| "Shortcuts".to_string())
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
