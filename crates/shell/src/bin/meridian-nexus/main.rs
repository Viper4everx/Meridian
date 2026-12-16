//! `meridian-nexus [FOLDER-OR-FILE]`: Nexus, Meridian's own place for files
//! (blueprint section 6, Milestone 11, decision D35).
//!
//! A normal window, part of the desktop rather than an app: it opens from
//! Show Nexus, the app menu, folders in Search and shortcuts to a folder.
//! The logic (listing, Trash, thumbnails, names) lives in
//! `meridian_shell::nexus` with its tests; this file draws it.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use iced::keyboard::{key::Named, Key, Modifiers};
use iced::widget::{
    button, column, container, image, mouse_area, pin, row, stack, text, text_input,
    Column, Row, Space,
};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Point, Subscription, Task, Theme,
};
use meridian_access::{Decision, Directory, FileInfo, Grant, Label};
use meridian_audit::Event;
use meridian_icons::FileKind;
use meridian_shell::nexus::colors::{self, FolderColors};
use meridian_shell::nexus::devices::{self, Device, Rule};
use meridian_shell::nexus::drives::{self as saved_drives, Saved};
use meridian_shell::nexus::files::{self, Entry, SortBy};
use meridian_shell::nexus::places::{self, Location};
use meridian_shell::nexus::starred::Starred;
use meridian_shell::nexus::trash::{self, Trash, Trashed};
use meridian_shell::nexus::{art, chooser, clipboard, drag, thumbs};
use meridian_shell::style::{self, Look};
use meridian_shell::symbols::{self, Symbol};

// Each part of Nexus lives in its own file (named after it).
mod actions;
mod dialogs;
mod items;
mod keys;
mod list;
mod menus;
mod pictures;
mod sheets;
mod sidebar;
mod state;
mod toolbar;
mod update;
mod words;

use actions::*;
use dialogs::*;
use items::*;
use keys::*;
use list::*;
use menus::*;
use pictures::*;
use sheets::*;
use sidebar::*;
use toolbar::*;
use update::*;
use words::*;

const RENAME_FIELD: &str = "nexus-rename";
/// Width of one item in the icon view, with its gap.
const TILE_W: f32 = 112.0;
const TILE_GAP: f32 = 8.0;
/// A picture in the Gallery's photo grid: the thumbnail box and the tile.
const PHOTO_W: f32 = 176.0;
const PHOTO_H: f32 = 132.0;
const SIDEBAR_W: f32 = 176.0;
/// The search box (shown with Ctrl+F or by typing, D95).
const SEARCH_FIELD: &str = "nexus-search";
/// The list view's row height, and the room before a name: the folder
/// mark and the picture (D94).
const LIST_ROW_H: f32 = 24.0;
const LIST_LEAD: f32 = 34.0;
/// Below this width the sidebar folds into a button (window-sizes.md).
const NARROW: f32 = 620.0;
/// The menu's width (for keeping it inside the window).
const MENU_W: f32 = 236.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Icons,
    List,
}

/// What a right-click opened.
#[derive(Debug, Clone)]
struct Menu {
    at: Point,
    /// The item right-clicked; None for the empty space of the folder.
    target: Option<PathBuf>,
    /// The "Open on desktop" list is open.
    desktops_open: bool,
}

#[derive(Debug, Clone)]
enum Dialog {
    /// Move to Trash (false) or delete permanently (true).
    Delete(Vec<PathBuf>, bool),
    EmptyTrash,
    Properties(Box<Entry>, Option<Trashed>),
    Problem(String),
    /// Save over a file that is already there?
    Replace(PathBuf),
}

/// A drawn picture: (what, size in pixels, colour).
type PictureKey = (u8, u32, (u8, u8, u8));

struct Nexus {
    look: Look,
    rtl: bool,
    organization: bool,
    home: PathBuf,
    folders: Vec<(&'static str, PathBuf)>,
    location: Location,
    back: Vec<Location>,
    /// Places left with Back, for Forward.
    forward: Vec<Location>,
    /// Everything in the folder, as listed.
    listed: Vec<Entry>,
    /// What the toolbar's Search box holds (decision D36): only items
    /// whose names contain it are shown.
    query: String,
    /// The column items are sorted by, and whether A to Z (decision D39).
    sort: (SortBy, bool),
    /// The items shown: `listed`, narrowed by `query`.
    entries: Vec<Entry>,
    /// Items in the Trash, by their path inside it.
    trashed: HashMap<PathBuf, Trashed>,
    unreadable: Option<String>,
    selected: BTreeSet<PathBuf>,
    /// Where shift-selection starts, as an index into `entries`.
    anchor: Option<usize>,
    view: View,
    /// The search box is showing (D95: hidden until Ctrl+F or typing, as
    /// in your theme pictures).
    searching: bool,
    /// The person picked a view (else the Gallery shows its photo grid).
    view_chosen: bool,
    /// The item under the pointer in the icon view: a soft tint (D94).
    hovered: Option<PathBuf>,
    thumbs: HashMap<PathBuf, Option<image::Handle>>,
    /// The same thumbnails cut to the photo grid's shape (Gallery).
    covers: HashMap<PathBuf, image::Handle>,
    menu: Option<Menu>,
    pointer: Point,
    /// A file pressed with the mouse, and where: moving away with the
    /// button down drags it out to another app (D64).
    press: Option<(PathBuf, Point)>,
    size: iced::Size,
    renaming: Option<(PathBuf, String, Option<&'static str>)>,
    dialog: Option<Dialog>,
    /// Windows on each desktop (for Open on desktop).
    window_counts: Vec<u8>,
    sidebar_open: bool,
    /// Whether the window is in front (its dividing lines follow the
    /// window outline's colour, your request).
    focused: bool,
    pictures: RefCell<HashMap<PictureKey, image::Handle>>,
    /// The organization's directory (mock data; organization computers).
    directory: Option<Directory>,
    share: Option<ShareSheet>,
    /// Network drives the person saved (Shared Drives).
    drives: Vec<Saved>,
    /// Colours chosen for folders (decision D37).
    colors: FolderColors,
    /// Starred items (decision D38).
    starred: Starred,
    /// Storage devices plugged in now.
    devices: Vec<Device>,
    usb_rule: Rule,
    uid: u32,
    connect: Option<ConnectForm>,
    /// Nexus as an Open or Save window (`--choose`, decision D35).
    choose: Option<chooser::Request>,
    save_name: String,
}

/// What an Open or Save window chose, printed when Nexus ends.
static CHOSEN: std::sync::Mutex<Option<Vec<PathBuf>>> = std::sync::Mutex::new(None);

fn finish_choice(paths: Vec<PathBuf>) -> Task<Message> {
    if let Ok(mut c) = CHOSEN.lock() {
        *c = Some(paths);
    }
    iced::exit()
}

/// The "Connect a drive" window.
#[derive(Debug, Clone, Default)]
struct ConnectForm {
    address: String,
    user: String,
    password: String,
    remember: bool,
    problem: Option<String>,
    busy: bool,
}

/// The "Share in Messages" sheet (blueprint section 6).
#[derive(Debug, Clone)]
struct ShareSheet {
    path: PathBuf,
    name: String,
    info: FileInfo,
    query: String,
    /// Chosen conversations, with View only / Can edit for those without
    /// access yet.
    chosen: BTreeMap<String, Option<Grant>>,
    /// Conversations an exception was asked for.
    asked: BTreeSet<String>,
    /// Once sent: who it went to.
    sent: Option<String>,
}

#[derive(Debug, Clone)]
enum Message {
    Go(Location),
    Back,
    Forward,
    Up,
    Search(String),
    Sort(SortBy),
    Refresh,
    Listed(Location, Result<(Vec<Entry>, Vec<Trashed>), String>),
    Thumb(PathBuf, Option<(u32, u32, Vec<u8>)>),
    Click(PathBuf),
    Activate(PathBuf),
    BackgroundClick,
    RightClick(Option<PathBuf>),
    Pointer(Point),
    /// The left mouse button went up.
    Released,
    Counts(Vec<u8>),
    CloseMenu,
    ToggleDesktops,
    FolderColor(Option<&'static str>),
    Star(bool),
    OpenOnDesktop(PathBuf, u8),
    Cut,
    Copy,
    Paste,
    StartRename(PathBuf),
    RenameText(String),
    RenameDone,
    NewFolder,
    Delete,
    Confirm,
    Cancel,
    Properties(PathBuf),
    /// Right-click → Open with… (your answer, D74).
    OpenWith(PathBuf),
    /// The app picked in the Open with window: (path, command, app id).
    OpenWithPicked(Result<Option<(PathBuf, Vec<String>, String)>, String>),
    Restore(PathBuf),
    /// The Trash's Restore button: everything selected goes back (D99).
    RestoreSelected,
    EmptyTrash,
    SetView(View),
    /// The pointer is over an item in the icon view (or left it).
    Hover(Option<PathBuf>),
    ToggleSidebar,
    Key(Key, Modifiers),
    Resized(iced::Size),
    /// The window came to the front or went behind another.
    Focus(bool),
    LookChanged,
    Done(Result<(), String>),
    /// Deleting finished: items that could not go to the Trash, and what
    /// to record.
    Deleted(Vec<PathBuf>, Vec<Event>),
    Pasted(Result<(), String>, Vec<Event>),
    Share(PathBuf),
    ShareQuery(String),
    ShareToggle(String),
    ShareGrant(String, Grant),
    ShareAsk(String),
    ShareSend,
    ShareClose,
    Recorded,
    OpenDrive(usize),
    /// The remembered password of saved drive N (from the keyring), or none.
    DrivePassword(usize, Option<String>),
    ConnectOpen,
    ConnectAddress(String),
    ConnectUser(String),
    ConnectPassword(String),
    ConnectRemember,
    ConnectGo,
    Connected(Result<PathBuf, String>),
    DisconnectDrive(PathBuf),
    ForgetDrive(PathBuf),
    Devices(Vec<Device>),
    OpenDevice(usize),
    Eject(usize),
    Opened(Result<PathBuf, String>),
    SaveName(String),
    ChooseDone,
    ChooseCancel,
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn boot() -> (Nexus, Task<Message>) {
    let home = home_dir();
    let folders = places::home_folders(&home);
    let (purpose, _) = meridian_config::read_purpose(Path::new(meridian_config::PURPOSE_FILE));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let choose = chooser::parse(&args);
    // A folder or file given on the command line (or the Open/Save
    // window's starting folder); otherwise Documents.
    let arg = match &choose {
        Some(r) => r.folder.clone(),
        None => std::env::args_os().nth(1).map(PathBuf::from),
    };
    let (start, select) = match arg {
        Some(p) if p.is_dir() => (p, None),
        Some(p) if p.is_file() => (
            p.parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| home.clone()),
            Some(p),
        ),
        _ => (
            folders
                .first()
                .map(|(_, p)| p.clone())
                .filter(|p| p.is_dir())
                .unwrap_or_else(|| home.clone()),
            None,
        ),
    };
    let location = Location::Folder(start);
    let nexus = Nexus {
        look: Look::load(),
        rtl: style::is_rtl(),
        organization: purpose.is_organization(),
        home,
        folders,
        location: location.clone(),
        back: Vec::new(),
        forward: Vec::new(),
        listed: Vec::new(),
        query: String::new(),
        sort: (SortBy::Name, true),
        entries: Vec::new(),
        trashed: HashMap::new(),
        unreadable: None,
        selected: select.into_iter().collect(),
        anchor: None,
        // A list by default (D94, your choice).
        view: View::List,
        searching: false,
        view_chosen: false,
        hovered: None,
        thumbs: HashMap::new(),
        covers: HashMap::new(),
        menu: None,
        pointer: Point::ORIGIN,
        press: None,
        size: iced::Size::new(960.0, 620.0),
        renaming: None,
        dialog: None,
        window_counts: Vec::new(),
        sidebar_open: false,
        focused: true,
        pictures: RefCell::new(HashMap::new()),
        directory: purpose.is_organization().then(Directory::load),
        share: None,
        drives: saved_drives::config_dir()
            .map(|d| saved_drives::load(&d))
            .unwrap_or_default(),
        colors: saved_drives::config_dir()
            .map(|d| FolderColors::load(&d))
            .unwrap_or_default(),
        starred: saved_drives::config_dir()
            .map(|d| Starred::load(&d))
            .unwrap_or_default(),
        devices: Vec::new(),
        usb_rule: Rule::current(),
        uid: {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata("/proc/self")
                .map(|m| m.uid())
                .unwrap_or(0)
        },
        connect: None,
        save_name: match &choose {
            Some(chooser::Request {
                mode: chooser::Mode::Save { name },
                ..
            }) => name.clone(),
            _ => String::new(),
        },
        choose,
    };
    (
        nexus,
        Task::batch([
            load(location),
            Task::perform(devices::list(), Message::Devices),
        ]),
    )
}

// ------------------------------------------------------------------- view

fn view(h: &Nexus) -> Element<'_, Message> {
    let look = h.look;
    let narrow = h.size.width < NARROW;
    // The theme's faint pattern behind the files (D88).
    let canvas = stack![meridian_shell::pattern::pattern(look), content(h)]
        .width(Length::Fill)
        .height(Length::Fill);
    let mut main = column![canvas, footer(h)]
        .width(Length::Fill)
        .height(Length::Fill);
    if let Some(r) = &h.choose {
        main = main.push(chooser_bar(h, r));
    }
    let islands = look.islands;
    let mut parts: Vec<Element<'_, Message>> = Vec::new();
    if islands {
        // Smoked Bento (D88): the sidebar and the files float apart.
        if !narrow {
            parts.push(
                container(island(look, sidebar(h), look.surface_2))
                    .width(SIDEBAR_W)
                    .into(),
            );
            parts.push(Space::new().width(ISLAND_GAP).into());
        }
        parts.push(island(look, main.into(), look.surface));
    } else {
        if !narrow {
            parts.push(sidebar(h));
            parts.push(outline_line(h, Length::Fixed(2.0), Length::Fill));
        }
        parts.push(main.into());
    }
    if h.rtl {
        parts.reverse();
    }
    // The toolbar runs across the whole window, above the sidebar too.
    let gap: Element<'_, Message> = if islands {
        Space::new().height(ISLAND_GAP).into()
    } else {
        Space::new().height(0).into()
    };
    let body = container(column![
        toolbar(h),
        gap,
        Row::with_children(parts).height(Length::Fill)
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_: &Theme| container::Style {
        // Islands: the gaps show what is behind the window.
        background: (!islands).then_some(Background::Color(look.surface)),
        text_color: Some(look.text),
        ..container::Style::default()
    });
    let mut layers = stack![mouse_area(body).on_move(Message::Pointer)];
    if narrow && h.sidebar_open {
        layers = layers.push(
            mouse_area(
                container(sidebar(h))
                    .height(Length::Fill)
                    .width(Length::Fill)
                    // Below the toolbar, which stays usable.
                    .padding(iced::Padding {
                        top: TOOLBAR_H + 2.0,
                        ..iced::Padding::ZERO
                    })
                    .align_x(if h.rtl {
                        iced::alignment::Horizontal::Right
                    } else {
                        iced::alignment::Horizontal::Left
                    }),
            )
            .on_press(Message::ToggleSidebar),
        );
    }
    if let Some(m) = &h.menu {
        // Keep the menu inside the window.
        let height = 400.0;
        let x = if h.rtl { m.at.x - MENU_W } else { m.at.x };
        let x = x.clamp(4.0, (h.size.width - MENU_W - 4.0).max(4.0));
        let y = m.at.y.clamp(4.0, (h.size.height - height).max(4.0));
        layers = layers
            .push(
                mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                    .on_press(Message::CloseMenu)
                    .on_right_press(Message::CloseMenu),
            )
            .push(pin(context_menu(h, m)).position(Point::new(x, y)));
    }
    if let Some(sh) = &h.share {
        layers = layers.push(share_view(h, sh));
    }
    if let Some(f) = &h.connect {
        layers = layers.push(connect_view(h, f));
    }
    if let Some(d) = &h.dialog {
        layers = layers.push(dialog_view(h, d));
    }
    layers.into()
}

/// What Nexus watches for changes (D100): the open folder (or the Trash),
/// its own settings (folder colours and stars from another window), and
/// where USB drives appear.
fn watched(h: &Nexus) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    match &h.location {
        Location::Folder(p) => paths.push(p.clone()),
        Location::Trash => {
            if let Some(t) = Trash::home() {
                paths.extend(t.folders());
            }
        }
        Location::Media => paths.extend(places::media_folders(&h.home)),
        Location::Starred | Location::Cloud(_) => {}
    }
    if let Some(dir) = saved_drives::config_dir() {
        paths.push(dir);
    }
    if let Ok(user) = std::env::var("USER") {
        paths.push(PathBuf::from("/run/media").join(user));
    }
    paths.push(PathBuf::from("/media"));
    paths
}

// `Subscription::run_with` hands the data over as `&Vec`, so the type
// must be exactly that.
#[allow(clippy::ptr_arg)]
fn folder_news(paths: &Vec<PathBuf>) -> impl futures_util::Stream<Item = ()> {
    // Network drives don't report changes: look again every 30 seconds
    // as well.
    meridian_shell::watch::files(paths.clone(), Duration::from_secs(30))
}

fn subscription(h: &Nexus) -> Subscription<Message> {
    let events = iced::event::listen_with(|event, status, _window| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. })
            if status == iced::event::Status::Ignored
                || matches!(key, Key::Named(Named::Escape)) =>
        {
            Some(Message::Key(key, modifiers))
        }
        iced::Event::Window(iced::window::Event::Resized(size)) => Some(Message::Resized(size)),
        iced::Event::Window(iced::window::Event::Focused) => Some(Message::Focus(true)),
        iced::Event::Window(iced::window::Event::Unfocused) => Some(Message::Focus(false)),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
            Some(Message::Released)
        }
        iced::Event::Window(iced::window::Event::Opened { size, .. }) => {
            Some(Message::Resized(size))
        }
        _ => None,
    });
    Subscription::batch([
        events,
        // Folders change behind Nexus's back (downloads, other programs):
        // told by the system when they do (D100), instead of every 2 s.
        Subscription::run_with(watched(h), folder_news).map(|()| Message::Refresh),
        Subscription::run(style::appearance_changes).map(|()| Message::LookChanged),
    ])
}

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();
    let look = Look::load();
    let result = iced::application(boot, update, view)
        .title(|h: &Nexus| match &h.choose {
            Some(r) => r.title.clone(),
            None => format!("{} — Nexus", title_of(h)),
        })
        .theme(|h: &Nexus| h.look.theme())
        .style(|h: &Nexus, _t: &Theme| iced::theme::Style {
            background_color: if h.look.islands {
                Color::TRANSPARENT
            } else {
                h.look.surface
            },
            text_color: h.look.text,
        })
        .default_font(look.font)
        .subscription(subscription)
        .window(iced::window::Settings {
            size: iced::Size::new(960.0, 620.0),
            // See docs/window-sizes.md: the sidebar folds away below 620.
            min_size: Some(iced::Size::new(420.0, 360.0)),
            // See-through themes and Smoked Bento's gaps (D88) need a
            // window that can show what is behind it.
            transparent: true,
            platform_specific: iced::window::settings::PlatformSpecific {
                application_id: "meridian-nexus".into(),
                ..Default::default()
            },
            ..iced::window::Settings::default()
        })
        .run();
    // An Open or Save window answers on its output: the chosen paths, and
    // exit code 0; nothing chosen (Cancel, or the window closed) is 1.
    let choosing = chooser::parse(&std::env::args().skip(1).collect::<Vec<_>>()).is_some();
    if choosing {
        let chosen = CHOSEN
            .lock()
            .ok()
            .and_then(|mut c| c.take())
            .unwrap_or_default();
        if chosen.is_empty() {
            std::process::exit(1);
        }
        print!("{}", chooser::answer(&chosen));
        std::process::exit(0);
    }
    result
}
