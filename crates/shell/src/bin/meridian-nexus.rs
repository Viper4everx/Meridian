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
    button, column, container, image, mouse_area, pin, row, scrollable, stack, text, text_input,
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

/// Reads a location in the background.
fn load(location: Location) -> Task<Message> {
    let at = location.clone();
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || match &at {
                Location::Folder(path) => files::list(path)
                    .map(|e| (e, Vec::new()))
                    .map_err(|e| reason(&e)),
                Location::Trash => {
                    let items = Trash::home().map(|t| t.list()).unwrap_or_default();
                    let entries = items
                        .iter()
                        .filter_map(|t| {
                            let mut e = Entry::of(&t.path).ok()?;
                            e.name = t
                                .original
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| t.name.clone());
                            Some(e)
                        })
                        .collect();
                    Ok((entries, items))
                }
                Location::Starred => Ok((
                    saved_drives::config_dir()
                        .map(|d| Starred::load(&d).entries())
                        .unwrap_or_default(),
                    Vec::new(),
                )),
                Location::Cloud(_) => Ok((Vec::new(), Vec::new())),
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
        },
        move |result| Message::Listed(location.clone(), result),
    )
}

/// A problem in words for people.
fn reason(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => "You don't have permission to open this.".into(),
        std::io::ErrorKind::NotFound => "This isn't there any more.".into(),
        _ => {
            let s = e.to_string();
            // Strip the " (os error N)" ending.
            s.split(" (os error").next().unwrap_or(&s).to_string()
        }
    }
}

// ------------------------------------------------------------------ D-Bus

const DESKTOPS: (&str, &str, &str) = (
    "org.meridian.Compositor",
    "/org/meridian/Desktops",
    "org.meridian.Desktops1",
);

async fn window_counts() -> Vec<u8> {
    let Ok(conn) = zbus::Connection::session().await else {
        return Vec::new();
    };
    let Ok(reply) = conn
        .call_method(
            Some(DESKTOPS.0),
            DESKTOPS.1,
            Some(DESKTOPS.2),
            "WindowCounts",
            &(),
        )
        .await
    else {
        return Vec::new();
    };
    reply.body().deserialize::<Vec<u8>>().unwrap_or_default()
}

/// Starts a program through the compositor, on `desktop` (0: the current
/// one), so it opens where it should and is recorded like every app.
async fn launch(argv: Vec<String>, desktop: u8) -> Result<(), String> {
    let conn = zbus::Connection::session()
        .await
        .map_err(|e| e.to_string())?;
    conn.call_method(
        Some(DESKTOPS.0),
        DESKTOPS.1,
        Some(DESKTOPS.2),
        "Launch",
        &(argv, desktop),
    )
    .await
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// How a path is opened: folders in a new Nexus, files with their usual app.
fn opener(path: &Path) -> Vec<String> {
    vec![
        files::opener_program(path, path.is_dir()).into(),
        path.to_string_lossy().into_owned(),
    ]
}

/// Opens a path on a desktop; files opened are recorded in the audit log
/// with the app that opens them (D72; folders are not).
fn open_file(path: PathBuf, desktop: u8) -> Task<Message> {
    let open = Task::perform(launch(opener(&path), desktop), Message::Done);
    if path.is_dir() {
        return open;
    }
    let record = Task::perform(
        async move {
            let app = usual_app(&path).await;
            if let Ok(client) = meridian_audit::AuditClient::connect().await {
                let event = Event::FileOpened {
                    path: path.to_string_lossy().into_owned(),
                    app,
                };
                if let Err(err) = client.record(&event).await {
                    tracing::warn!("audit: {err}");
                }
            }
        },
        |()| Message::Recorded,
    );
    Task::batch([open, record])
}

/// Open with…: asks which app (D74); the command that opens the file in
/// it, or `None` when cancelled.
fn open_with(path: PathBuf) -> Result<Option<(PathBuf, Vec<String>, String)>, String> {
    use meridian_shell::open_with as ow;
    let mime = ow::mime_of(&path).ok_or("Amana doesn't know what kind of file this is.")?;
    let choices = ow::apps_for(&mime);
    if choices.is_empty() {
        return Err("No app on this computer opens this kind of file.".into());
    }
    let usual = ow::saved_choice(&mime).or_else(|| {
        std::process::Command::new("xdg-mime")
            .args(["query", "default", &mime])
            .output()
            .ok()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .trim_end_matches(".desktop")
                    .to_string()
            })
    });
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let Some(picked) = ow::ask(name.as_deref(), &choices, usual.as_deref()) else {
        return Ok(None);
    };
    let Some(choice) = choices.iter().find(|c| c.id == picked.id) else {
        return Ok(None);
    };
    if picked.always {
        ow::save_choice(&mime, &choice.id);
    }
    let argv = ow::exec_with(&choice.exec, &path.to_string_lossy());
    Ok(Some((path, argv, choice.id.clone())))
}

/// Records a file opened in a chosen app (audit log, D72).
async fn record_opened(path: PathBuf, app: String) {
    if let Ok(client) = meridian_audit::AuditClient::connect().await {
        let event = Event::FileOpened {
            path: path.to_string_lossy().into_owned(),
            app,
        };
        if let Err(err) = client.record(&event).await {
            tracing::warn!("audit: {err}");
        }
    }
}

/// The app that opens a file, for the audit log: Image Viewer for
/// pictures, else the usual app for its type ("org.kde.okular").
async fn usual_app(path: &Path) -> String {
    let program = files::opener_program(path, false);
    if program != "xdg-open" {
        return program.into();
    }
    let ask = |args: Vec<String>| async move {
        tokio::process::Command::new("xdg-mime")
            .args(args)
            .output()
            .await
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let kind = ask(vec![
        "query".into(),
        "filetype".into(),
        path.to_string_lossy().into_owned(),
    ])
    .await;
    let app = match kind {
        Some(kind) => ask(vec!["query".into(), "default".into(), kind]).await,
        None => None,
    };
    app.map_or_else(
        || "its usual app".into(),
        |a| a.trim_end_matches(".desktop").to_string(),
    )
}

/// Records events in the audit log (organization computers keep them;
/// personal computers drop them). Never blocks the window.
fn record(events: Vec<Event>) -> Task<Message> {
    Task::perform(
        async move {
            if let Ok(client) = meridian_audit::AuditClient::connect().await {
                for e in &events {
                    if let Err(err) = client.record(e).await {
                        tracing::warn!("audit: {err}");
                    }
                }
            }
        },
        |()| Message::Recorded,
    )
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

// ----------------------------------------------------------------- update

impl Nexus {
    fn index_of(&self, path: &Path) -> Option<usize> {
        self.entries.iter().position(|e| e.path == path)
    }

    fn current_dir(&self) -> Option<&Path> {
        match &self.location {
            Location::Folder(p) => Some(p),
            _ => None,
        }
    }

    fn save_colors(&self) {
        if let Some(dir) = saved_drives::config_dir() {
            if let Err(e) = self.colors.save(&dir) {
                tracing::warn!("folder colours: {e}");
            }
        }
    }

    fn save_starred(&self) {
        if let Some(dir) = saved_drives::config_dir() {
            if let Err(e) = self.starred.save(&dir) {
                tracing::warn!("starred: {e}");
            }
        }
    }

    /// The colour a folder is drawn in: the one chosen for it, or the
    /// theme's folder colour.
    fn folder_colour(&self, folder: &Path) -> (u8, u8, u8) {
        self.colors
            .get(folder)
            .unwrap_or_else(|| rgb(self.look.folder_bottom))
    }

    /// Shows the listed items whose names contain the Search text (any
    /// capitals); everything when it is empty.
    fn narrow(&mut self) {
        let q = self.query.trim().to_lowercase();
        self.entries = if q.is_empty() {
            self.listed.clone()
        } else {
            self.listed
                .iter()
                .filter(|e| e.name.to_lowercase().contains(&q))
                .cloned()
                .collect()
        };
        files::sort_by(&mut self.entries, self.sort.0, self.sort.1);
        let shown = &self.entries;
        self.selected.retain(|p| shown.iter().any(|e| &e.path == p));
        self.anchor = None;
    }

    /// Moves to `to` from Back or Forward (the history lists change, the
    /// Search text is cleared).
    fn step(&mut self, to: Location) -> Task<Message> {
        self.location = to.clone();
        self.query.clear();
        self.selected.clear();
        self.anchor = None;
        self.menu = None;
        self.renaming = None;
        self.listed.clear();
        self.entries.clear();
        load(to)
    }

    fn go(&mut self, to: Location) -> Task<Message> {
        if to != self.location {
            self.back
                .push(std::mem::replace(&mut self.location, to.clone()));
            self.forward.clear();
            self.query.clear();
        }
        self.selected.clear();
        self.anchor = None;
        self.menu = None;
        self.renaming = None;
        self.sidebar_open = false;
        self.listed.clear();
        self.entries.clear();
        load(to)
    }

    /// Thumbnails still to make for pictures in view (a few hundred at most).
    fn thumb_tasks(&mut self) -> Task<Message> {
        let Some(cache) = thumbs::cache_dir() else {
            return Task::none();
        };
        let wanted: Vec<PathBuf> = self
            .entries
            .iter()
            .filter(|e| e.kind.has_thumbnail() && !self.thumbs.contains_key(&e.path))
            .take(300)
            .map(|e| e.path.clone())
            .collect();
        let tasks = wanted.into_iter().map(|path| {
            self.thumbs.insert(path.clone(), None);
            let cache = cache.clone();
            Task::perform(
                async move {
                    let p = path.clone();
                    let found = tokio::task::spawn_blocking(move || {
                        thumbs::get(&cache, &p, thumbs::Size::Large)
                    })
                    .await
                    .ok()
                    .flatten();
                    (path, found)
                },
                |(path, found)| Message::Thumb(path, found),
            )
        });
        Task::batch(tasks)
    }

    fn targets(&self) -> Vec<PathBuf> {
        self.selected.iter().cloned().collect()
    }

    fn hold(&mut self, mode: clipboard::Mode) {
        let paths = self.targets();
        if paths.is_empty() || !matches!(self.location, Location::Folder(_)) {
            return;
        }
        if let Some(file) = clipboard::location() {
            let _ = clipboard::save(&file, &clipboard::Held { mode, paths });
        }
    }

    /// The view on screen: the list by default (D94), but the Gallery keeps
    /// its photo grid until the person picks a view themselves.
    fn shown_view(&self) -> View {
        if !self.view_chosen && self.in_gallery() {
            View::Icons
        } else {
            self.view
        }
    }

    /// Inside the Gallery folder, pictures show as a photo grid.
    fn in_gallery(&self) -> bool {
        let gallery = self.folders.iter().find(|(l, _)| *l == "Gallery");
        matches!((&self.location, gallery), (Location::Folder(p), Some((_, g))) if p.starts_with(g))
    }

    fn tile_width(&self) -> f32 {
        if self.in_gallery() {
            PHOTO_W
        } else {
            TILE_W
        }
    }

    fn columns(&self) -> usize {
        let content = self.size.width
            - if self.size.width < NARROW {
                0.0
            } else {
                SIDEBAR_W
            }
            - 32.0;
        ((content + TILE_GAP) / (self.tile_width() + TILE_GAP))
            .floor()
            .max(1.0) as usize
    }
}

fn update(h: &mut Nexus, message: Message) -> Task<Message> {
    match message {
        Message::Go(to) => return h.go(to),
        Message::Back => {
            if let Some(prev) = h.back.pop() {
                h.forward.push(h.location.clone());
                return h.step(prev);
            }
        }
        Message::Forward => {
            if let Some(next) = h.forward.pop() {
                h.back.push(h.location.clone());
                return h.step(next);
            }
        }
        Message::Search(q) => {
            h.query = q;
            h.narrow();
        }
        Message::Sort(by) => {
            // The same column again turns the order round.
            h.sort = if h.sort.0 == by {
                (by, !h.sort.1)
            } else {
                (by, true)
            };
            h.narrow();
        }
        Message::Up => {
            if let Some(parent) = h.current_dir().and_then(Path::parent) {
                let parent = parent.to_path_buf();
                return h.go(Location::Folder(parent));
            }
        }
        Message::Refresh => {
            // Not while someone is typing a name or looking at a menu.
            if h.renaming.is_none() && h.menu.is_none() {
                // Colours and stars chosen in another Nexus window.
                if let Some(dir) = saved_drives::config_dir() {
                    h.colors = FolderColors::load(&dir);
                    h.starred = Starred::load(&dir);
                }
                return Task::batch([
                    load(h.location.clone()),
                    Task::perform(devices::list(), Message::Devices),
                ]);
            }
        }
        Message::Listed(at, result) => {
            if at != h.location {
                return Task::none();
            }
            match result {
                Ok((entries, items)) => {
                    h.unreadable = None;
                    h.trashed = items.into_iter().map(|t| (t.path.clone(), t)).collect();
                    // Forget selections of things that are gone (or
                    // hidden by Search).
                    h.listed = entries;
                    h.narrow();
                    // A new folder's name field appears with this listing:
                    // put the typing cursor in it.
                    if h.renaming.is_some() {
                        return Task::batch([
                            h.thumb_tasks(),
                            iced::widget::operation::focus(RENAME_FIELD),
                            iced::widget::operation::select_all(RENAME_FIELD),
                        ]);
                    }
                    return h.thumb_tasks();
                }
                Err(why) => {
                    h.entries.clear();
                    h.unreadable = Some(why);
                }
            }
        }
        Message::Thumb(path, found) => {
            if let Some((w, hh, px)) = &found {
                let (cw, ch, cut) = thumbs::crop_to(*w, *hh, px, (PHOTO_W - 12.0) / PHOTO_H);
                h.covers
                    .insert(path.clone(), image::Handle::from_rgba(cw, ch, cut));
            }
            let handle = found.map(|(w, hh, px)| image::Handle::from_rgba(w, hh, px));
            h.thumbs.insert(path, handle);
        }
        Message::Click(path) => {
            h.menu = None;
            h.selected.clear();
            h.selected.insert(path.clone());
            h.anchor = h.index_of(&path);
            h.press = (h.location != Location::Trash).then_some((path, h.pointer));
        }
        Message::Activate(path) => {
            if h.location == Location::Trash {
                return update(h, Message::Properties(path));
            }
            if path.is_dir() {
                return h.go(Location::Folder(path));
            }
            match &h.choose {
                // In an Open window, double-clicking a file chooses it.
                Some(chooser::Request {
                    mode: chooser::Mode::Open { folders: false, .. },
                    ..
                }) => return finish_choice(vec![path]),
                Some(chooser::Request {
                    mode: chooser::Mode::Save { .. },
                    ..
                }) => {
                    h.save_name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    return Task::none();
                }
                _ => {}
            }
            return open_file(path, 0);
        }
        Message::BackgroundClick => {
            h.menu = None;
            h.selected.clear();
            h.press = None;
        }
        Message::RightClick(target) => {
            if let Some(t) = &target {
                if !h.selected.contains(t) {
                    h.selected.clear();
                    h.selected.insert(t.clone());
                }
            } else {
                h.selected.clear();
            }
            h.menu = Some(Menu {
                at: h.pointer,
                target,
                desktops_open: false,
            });
            return Task::perform(window_counts(), Message::Counts);
        }
        Message::Pointer(p) => {
            h.pointer = p;
            // Pressed on a file and moved away: drag it (once per press).
            let moved = h
                .press
                .as_ref()
                .is_some_and(|(_, at)| drag::starts_drag((at.x, at.y), (p.x, p.y)));
            if moved {
                if let Some((path, _)) = h.press.take() {
                    let mut paths: Vec<PathBuf> = h.selected.iter().cloned().collect();
                    if !paths.contains(&path) {
                        paths = vec![path];
                    }
                    return Task::perform(drag::drag_out(paths), |()| Message::Recorded);
                }
            }
        }
        Message::Released => h.press = None,
        Message::Counts(c) => h.window_counts = c,
        Message::Star(on) => {
            h.menu = None;
            let items: Vec<PathBuf> = h.selected.iter().cloned().collect();
            for p in &items {
                h.starred.set(p, on);
            }
            h.save_starred();
            // Unstarred items leave the Starred list at once.
            if h.location == Location::Starred {
                return load(Location::Starred);
            }
        }
        Message::FolderColor(name) => {
            h.menu = None;
            let folders: Vec<PathBuf> = h.selected.iter().filter(|p| p.is_dir()).cloned().collect();
            for f in &folders {
                h.colors.set(f, name);
            }
            h.save_colors();
        }
        Message::CloseMenu => {
            h.menu = None;
        }
        Message::ToggleDesktops => {
            if let Some(m) = &mut h.menu {
                m.desktops_open = !m.desktops_open;
            }
        }
        Message::OpenWith(path) => {
            h.menu = None;
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || open_with(path))
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                },
                Message::OpenWithPicked,
            );
        }
        Message::OpenWithPicked(picked) => match picked {
            Ok(Some((path, argv, app))) => {
                return Task::batch([
                    Task::perform(launch(argv, 0), Message::Done),
                    Task::perform(record_opened(path, app), |()| Message::Recorded),
                ]);
            }
            Ok(None) => {}
            Err(why) => h.dialog = Some(Dialog::Problem(why)),
        },
        Message::OpenOnDesktop(path, desktop) => {
            h.menu = None;
            return open_file(path, desktop);
        }
        Message::Cut => {
            h.menu = None;
            h.hold(clipboard::Mode::Cut);
        }
        Message::Copy => {
            h.menu = None;
            h.hold(clipboard::Mode::Copy);
        }
        Message::Paste => {
            h.menu = None;
            let (Some(dir), Some(file)) = (
                h.current_dir().map(Path::to_path_buf),
                clipboard::location(),
            ) else {
                return Task::none();
            };
            let Some(held) = clipboard::load(&file) else {
                return Task::none();
            };
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        let mut problems = Vec::new();
                        let mut events = Vec::new();
                        for p in &held.paths {
                            let result = match held.mode {
                                clipboard::Mode::Copy => files::copy_into(p, &dir),
                                clipboard::Mode::Cut => files::move_into(p, &dir),
                            };
                            match result {
                                Ok(target) => events.push(match held.mode {
                                    clipboard::Mode::Copy => Event::FileCreated {
                                        path: shown(&target),
                                    },
                                    // A move is recorded as a rename of the path.
                                    clipboard::Mode::Cut => Event::FileRenamed {
                                        from: shown(p),
                                        to: shown(&target),
                                    },
                                }),
                                Err(e) => problems.push(format!(
                                    "{}: {}",
                                    p.file_name()
                                        .map(|n| n.to_string_lossy())
                                        .unwrap_or_default(),
                                    reason(&e)
                                )),
                            }
                        }
                        // Something cut can only be pasted once.
                        if held.mode == clipboard::Mode::Cut {
                            clipboard::clear(&file);
                        }
                        let result = if problems.is_empty() {
                            Ok(())
                        } else {
                            Err(format!(
                                "Some items could not be pasted.\n{}",
                                problems.join("\n")
                            ))
                        };
                        (result, events)
                    })
                    .await
                    .unwrap_or_else(|e| (Err(e.to_string()), Vec::new()))
                },
                |(result, events)| Message::Pasted(result, events),
            );
        }
        Message::StartRename(path) => {
            h.menu = None;
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            h.renaming = Some((path, name, None));
            return Task::batch([
                iced::widget::operation::focus(RENAME_FIELD),
                iced::widget::operation::select_all(RENAME_FIELD),
            ]);
        }
        Message::RenameText(t) => {
            if let Some((_, name, problem)) = &mut h.renaming {
                *problem = files::check_name(&t).err();
                *name = t;
            }
        }
        Message::RenameDone => {
            if let Some((path, name, _)) = h.renaming.take() {
                match files::rename(&path, name.trim()) {
                    Ok(new) => {
                        h.selected.clear();
                        h.selected.insert(new.clone());
                        if h.colors.moved(&path, &new) {
                            h.save_colors();
                        }
                        if h.starred.moved(&path, &new) {
                            h.save_starred();
                        }
                        if new != path {
                            return Task::batch([
                                load(h.location.clone()),
                                record(vec![Event::FileRenamed {
                                    from: shown(&path),
                                    to: shown(&new),
                                }]),
                            ]);
                        }
                    }
                    Err(e) => {
                        h.dialog =
                            Some(Dialog::Problem(format!("Could not rename: {}", reason(&e))))
                    }
                }
                return load(h.location.clone());
            }
        }
        Message::NewFolder => {
            h.menu = None;
            if let Some(dir) = h.current_dir() {
                let target = files::free_name(dir, "New folder");
                match std::fs::create_dir(&target) {
                    Ok(()) => {
                        let name = target
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        h.selected.clear();
                        h.selected.insert(target.clone());
                        h.renaming = Some((target.clone(), name, None));
                        return Task::batch([
                            record(vec![Event::FileCreated {
                                path: shown(&target),
                            }]),
                            load(h.location.clone()),
                            iced::widget::operation::focus(RENAME_FIELD),
                            iced::widget::operation::select_all(RENAME_FIELD),
                        ]);
                    }
                    Err(e) => {
                        h.dialog = Some(Dialog::Problem(format!(
                            "Could not make a folder: {}",
                            reason(&e)
                        )))
                    }
                }
            }
        }
        Message::Delete => {
            h.menu = None;
            let paths = h.targets();
            if paths.is_empty() {
                return Task::none();
            }
            if h.location == Location::Trash {
                h.dialog = Some(Dialog::Delete(paths, true));
            } else {
                // Moving to the Trash can be undone, so no question; items
                // that can't go there are asked about afterwards.
                return delete(paths, false, h.location.clone());
            }
        }
        Message::Deleted(elsewhere, events) => {
            if !elsewhere.is_empty() {
                h.dialog = Some(Dialog::Delete(elsewhere, true));
            }
            return Task::batch([record(events), load(h.location.clone())]);
        }
        Message::Pasted(result, events) => {
            // Folders that were moved keep their colours.
            let (mut coloured, mut stars) = (false, false);
            for e in &events {
                if let Event::FileRenamed { from, to } = e {
                    coloured |= h.colors.moved(Path::new(from), Path::new(to));
                    stars |= h.starred.moved(Path::new(from), Path::new(to));
                }
            }
            if coloured {
                h.save_colors();
            }
            if stars {
                h.save_starred();
            }
            if let Err(why) = result {
                h.dialog = Some(Dialog::Problem(why));
            }
            return Task::batch([record(events), load(h.location.clone())]);
        }
        Message::Confirm => match h.dialog.take() {
            Some(Dialog::Replace(target)) => return finish_choice(vec![target]),
            Some(Dialog::Delete(paths, permanent)) => {
                return delete(paths, permanent, h.location.clone())
            }
            Some(Dialog::EmptyTrash) => {
                return Task::perform(
                    async {
                        tokio::task::spawn_blocking(|| {
                            Trash::home()
                                .ok_or_else(|| "No Trash".to_string())?
                                .empty()
                                .map(|_| ())
                                .map_err(|e| reason(&e))
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    Message::Done,
                );
            }
            _ => {}
        },
        Message::Cancel => {
            if h.dialog.is_none() {
                h.connect = None;
            }
            h.dialog = None;
            h.menu = None;
            h.renaming = None;
        }
        Message::Properties(path) => {
            h.menu = None;
            if let Ok(e) = Entry::of(&path) {
                let t = h.trashed.get(&path).cloned();
                h.dialog = Some(Dialog::Properties(Box::new(e), t));
            }
        }
        Message::Restore(path) => {
            h.menu = None;
            let name = h.trashed.get(&path).map(|t| t.name.clone());
            if let (Some(trash), Some(name)) = (Trash::home(), name) {
                if let Err(e) = trash.restore(&name) {
                    h.dialog = Some(Dialog::Problem(format!(
                        "Could not put it back: {}",
                        reason(&e)
                    )));
                }
            }
            return load(h.location.clone());
        }
        Message::RestoreSelected => {
            h.menu = None;
            let names: Vec<String> = h
                .selected
                .iter()
                .filter_map(|p| h.trashed.get(p).map(|t| t.name.clone()))
                .collect();
            if let Some(trash) = Trash::home() {
                let failed: Vec<String> = names
                    .iter()
                    .filter_map(|n| trash.restore(n).err().map(|e| reason(&e)))
                    .collect();
                if let Some(why) = failed.first() {
                    h.dialog = Some(Dialog::Problem(format!("Could not put it back: {why}")));
                }
            }
            h.selected.clear();
            return load(h.location.clone());
        }
        Message::EmptyTrash => {
            h.menu = None;
            h.dialog = Some(Dialog::EmptyTrash);
        }
        Message::Hover(p) => h.hovered = p,
        Message::SetView(v) => {
            h.view = v;
            h.view_chosen = true;
        }
        Message::ToggleSidebar => h.sidebar_open = !h.sidebar_open,
        Message::Share(path) => {
            h.menu = None;
            let Some(dir) = &h.directory else {
                return Task::none();
            };
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let info = dir.file_info(&name);
            let mut chosen = BTreeMap::new();
            // The current conversation, preselected when it may receive it.
            if let Some(c) = dir.conversation(&dir.current) {
                if meridian_access::for_conversation(&info, c, dir).allowed() {
                    chosen.insert(c.id.clone(), None);
                }
            }
            h.share = Some(ShareSheet {
                path,
                name,
                info,
                query: String::new(),
                chosen,
                asked: BTreeSet::new(),
                sent: None,
            });
        }
        Message::ShareQuery(q) => {
            if let Some(sh) = &mut h.share {
                sh.query = q;
            }
        }
        Message::ShareToggle(id) => {
            if let (Some(sh), Some(dir)) = (&mut h.share, &h.directory) {
                if sh.chosen.remove(&id).is_none() {
                    let decision = dir
                        .conversation(&id)
                        .map(|c| meridian_access::for_conversation(&sh.info, c, dir));
                    match decision {
                        Some(Decision::Allowed) => {
                            sh.chosen.insert(id, None);
                        }
                        // Someone without access: View only unless changed.
                        Some(Decision::NeedsGrant) => {
                            sh.chosen.insert(id, Some(Grant::ViewOnly));
                        }
                        _ => {}
                    }
                }
            }
        }
        Message::ShareGrant(id, grant) => {
            if let Some(sh) = &mut h.share {
                if let Some(slot) = sh.chosen.get_mut(&id) {
                    *slot = Some(grant);
                }
            }
        }
        Message::ShareAsk(id) => {
            if let (Some(sh), Some(dir)) = (&mut h.share, &h.directory) {
                let reason = dir
                    .conversation(&id)
                    .map(|c| meridian_access::for_conversation(&sh.info, c, dir))
                    .and_then(|d| match d {
                        Decision::Denied { reason, .. } => Some(reason),
                        _ => None,
                    })
                    .unwrap_or_default();
                let request = meridian_shell::nexus::share::ExceptionRequest {
                    conversation: id.clone(),
                    path: sh.path.clone(),
                    owner: sh.info.owner.clone(),
                    reason,
                    asked: meridian_shell::dates::now_secs(),
                };
                if let Some(store) = meridian_shell::nexus::share::store_dir() {
                    if let Err(e) = meridian_shell::nexus::share::ask_exception(&store, &request) {
                        tracing::warn!("exception request not saved: {e}");
                    }
                }
                sh.asked.insert(id);
            }
        }
        Message::ShareSend => {
            let (Some(sh), Some(dir)) = (&mut h.share, &h.directory) else {
                return Task::none();
            };
            let Some(store) = meridian_shell::nexus::share::store_dir() else {
                return Task::none();
            };
            let now = meridian_shell::dates::now_secs();
            let mut names = Vec::new();
            let mut events = Vec::new();
            for (id, grant) in &sh.chosen {
                let Some(c) = dir.conversation(id) else {
                    continue;
                };
                // Checked again at sending: the rules decide, not the sheet.
                if !meridian_access::for_conversation(&sh.info, c, dir).allowed() {
                    continue;
                }
                let card = meridian_shell::nexus::share::Card {
                    conversation: id.clone(),
                    path: sh.path.clone(),
                    name: sh.name.clone(),
                    label: sh.info.label,
                    department: sh.info.department.clone(),
                    grant: *grant,
                    sent: now,
                };
                if let Err(e) = meridian_shell::nexus::share::send(&store, &card) {
                    h.dialog = Some(Dialog::Problem(format!("Could not share: {e}")));
                    return Task::none();
                }
                names.push(c.name.clone());
                events.push(Event::FileShared {
                    path: shown(&sh.path),
                    recipient: c.name.clone(),
                    label: sh.info.label.name().to_string(),
                    access: grant.map(|g| g.name()).unwrap_or("Has access").to_string(),
                });
            }
            sh.sent = Some(names.join(", "));
            return record(events);
        }
        Message::ShareClose => h.share = None,
        Message::Recorded => {}
        Message::OpenDrive(i) => {
            let Some(d) = h.drives.get(i).cloned() else {
                return Task::none();
            };
            let at = saved_drives::mount_point(h.uid, &d);
            if saved_drives::is_connected(&at) {
                return h.go(Location::Folder(at));
            }
            // Connect with the remembered password (from the keyring), or
            // ask for it.
            let address = d.address.clone();
            return Task::perform(
                async move {
                    match saved_drives::config_dir() {
                        Some(dir) => saved_drives::password(&dir, &address).await,
                        None => None,
                    }
                },
                move |remembered| Message::DrivePassword(i, remembered),
            );
        }
        Message::DrivePassword(i, remembered) => {
            let Some(d) = h.drives.get(i).cloned() else {
                return Task::none();
            };
            h.connect = Some(ConnectForm {
                address: d.address.clone(),
                user: d.user.clone(),
                remember: remembered.is_some(),
                password: remembered.clone().unwrap_or_default(),
                ..ConnectForm::default()
            });
            if remembered.is_some() || d.user.is_empty() {
                return update(h, Message::ConnectGo);
            }
        }
        Message::ConnectOpen => h.connect = Some(ConnectForm::default()),
        Message::ConnectAddress(t) => {
            if let Some(f) = &mut h.connect {
                f.address = t;
                f.problem = None;
            }
        }
        Message::ConnectUser(t) => {
            if let Some(f) = &mut h.connect {
                f.user = t;
            }
        }
        Message::ConnectPassword(t) => {
            if let Some(f) = &mut h.connect {
                f.password = t;
            }
        }
        Message::ConnectRemember => {
            if let Some(f) = &mut h.connect {
                f.remember = !f.remember;
            }
        }
        Message::ConnectGo => {
            let Some(f) = &mut h.connect else {
                return Task::none();
            };
            if let Err(why) = meridian_config::drives::parse(&f.address) {
                f.problem = Some(why.to_string());
                return Task::none();
            }
            f.busy = true;
            f.problem = None;
            let (address, user, password) = (f.address.clone(), f.user.clone(), f.password.clone());
            return Task::perform(
                async move { saved_drives::connect(&address, &user, &password).await },
                Message::Connected,
            );
        }
        Message::Connected(result) => {
            let Some(f) = h.connect.as_mut() else {
                return Task::none();
            };
            f.busy = false;
            match result {
                Ok(path) => {
                    let form = h.connect.take().unwrap_or_default();
                    if let (Some(dir), Ok(share)) = (
                        saved_drives::config_dir(),
                        meridian_config::drives::parse(&form.address),
                    ) {
                        let saved = Saved {
                            label: share.label(),
                            address: share.address(),
                            user: form.user.clone(),
                        };
                        let _ = saved_drives::add(&dir, saved);
                        let keep = form.remember.then(|| form.password.clone());
                        let address = share.address();
                        let remember = Task::perform(
                            async move {
                                if let Err(e) =
                                    saved_drives::set_password(&dir, &address, keep.as_deref())
                                        .await
                                {
                                    tracing::warn!("drive password not remembered: {e}");
                                }
                            },
                            |()| Message::Recorded,
                        );
                        h.drives = saved_drives::config_dir()
                            .map(|d| saved_drives::load(&d))
                            .unwrap_or_default();
                        return Task::batch([remember, h.go(Location::Folder(path))]);
                    }
                    return h.go(Location::Folder(path));
                }
                Err(why) => f.problem = Some(why),
            }
        }
        Message::DisconnectDrive(at) => {
            let folder = at
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let home = h
                .folders
                .first()
                .map(|(_, p)| p.clone())
                .unwrap_or_else(|| h.home.clone());
            h.location = Location::Folder(home.clone());
            h.listed.clear();
            h.entries.clear();
            return Task::batch([
                Task::perform(
                    async move { saved_drives::disconnect(&folder).await },
                    Message::Done,
                ),
                load(Location::Folder(home)),
            ]);
        }
        Message::ForgetDrive(at) => {
            let d = h
                .drives
                .iter()
                .find(|d| saved_drives::mount_point(h.uid, d) == at)
                .cloned();
            let mut forgetting = Task::none();
            if let (Some(d), Some(dir)) = (d, saved_drives::config_dir()) {
                let mut list = saved_drives::load(&dir);
                list.retain(|x| x.address != d.address);
                h.drives = list;
                forgetting = Task::perform(
                    async move {
                        let _ = saved_drives::forget(&dir, &d.address).await;
                    },
                    |()| Message::Recorded,
                );
            }
            return Task::batch([forgetting, update(h, Message::DisconnectDrive(at))]);
        }
        Message::Devices(list) => h.devices = list,
        Message::OpenDevice(i) => {
            let Some(d) = h.devices.get(i).cloned() else {
                return Task::none();
            };
            if h.usb_rule == Rule::Block {
                h.dialog = Some(Dialog::Problem(
                    "IT has blocked storage devices on this computer.".into(),
                ));
                return Task::none();
            }
            if let Some(at) = &d.mounted {
                return h.go(Location::Folder(at.clone()));
            }
            let read_only = h.usb_rule == Rule::ReadOnly;
            return Task::perform(
                async move { devices::mount(&d, read_only).await },
                Message::Opened,
            );
        }
        Message::Opened(result) => match result {
            Ok(at) => {
                return Task::batch([
                    h.go(Location::Folder(at)),
                    Task::perform(devices::list(), Message::Devices),
                ]);
            }
            Err(why) => h.dialog = Some(Dialog::Problem(format!("Could not open it: {why}"))),
        },
        Message::Eject(i) => {
            let Some(d) = h.devices.get(i).cloned() else {
                return Task::none();
            };
            // Leave it first if Nexus is showing it.
            if let (Location::Folder(p), Some(m)) = (&h.location, &d.mounted) {
                if p.starts_with(m) {
                    let home = h
                        .folders
                        .first()
                        .map(|(_, p)| p.clone())
                        .unwrap_or_else(|| h.home.clone());
                    h.location = Location::Folder(home);
                }
            }
            return Task::perform(async move { devices::eject(&d).await }, Message::Done);
        }
        Message::SaveName(t) => h.save_name = t,
        Message::ChooseCancel => return finish_choice(Vec::new()),
        Message::ChooseDone => {
            let Some(req) = &h.choose else {
                return Task::none();
            };
            let dir = h.current_dir().map(Path::to_path_buf);
            match &req.mode {
                chooser::Mode::Open { folders, .. } => {
                    let mut chosen: Vec<PathBuf> = h
                        .selected
                        .iter()
                        .filter(|p| p.is_dir() == *folders)
                        .cloned()
                        .collect();
                    // Choosing a folder: the open folder itself if none is
                    // selected.
                    if chosen.is_empty() && *folders {
                        chosen.extend(dir);
                    }
                    if !chosen.is_empty() {
                        return finish_choice(chosen);
                    }
                }
                chooser::Mode::Save { .. } => {
                    let Some(dir) = dir else { return Task::none() };
                    match chooser::save_target(&dir, &h.save_name) {
                        Ok(target) if target.exists() => h.dialog = Some(Dialog::Replace(target)),
                        Ok(target) => return finish_choice(vec![target]),
                        Err(why) => h.dialog = Some(Dialog::Problem(why.to_string())),
                    }
                }
            }
        }
        Message::Key(key, mods) => return keys(h, key, mods),
        Message::Resized(s) => h.size = s,
        Message::Focus(f) => h.focused = f,
        Message::LookChanged => {
            h.look = Look::load();
            h.pictures.borrow_mut().clear();
        }
        Message::Done(result) => {
            if let Err(why) = result {
                h.dialog = Some(Dialog::Problem(why));
            }
            return Task::batch([
                load(h.location.clone()),
                Task::perform(devices::list(), Message::Devices),
            ]);
        }
    }
    Task::none()
}

fn delete(paths: Vec<PathBuf>, permanent: bool, at: Location) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                let trash = Trash::home().ok_or_else(|| "No Trash".to_string())?;
                let now = trash::now_local();
                let mut elsewhere = Vec::new();
                let mut events = Vec::new();
                for p in &paths {
                    let result = if permanent {
                        match (&at, p.file_name()) {
                            // In the Trash: forget its record too.
                            (Location::Trash, Some(name)) => trash.erase(&name.to_string_lossy()),
                            _ => match std::fs::symlink_metadata(p) {
                                Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
                                _ => std::fs::remove_file(p),
                            },
                        }
                    } else {
                        match trash.put(p, &now) {
                            Err(e) if trash::is_other_drive(&e) => {
                                elsewhere.push(p.clone());
                                Ok(())
                            }
                            other => other.map(|_| ()),
                        }
                    };
                    result.map_err(|e| format!("Could not delete: {}", reason(&e)))?;
                    if !elsewhere.contains(p) {
                        // In the Trash, the original place is what matters.
                        let original = match &at {
                            Location::Trash => p
                                .file_name()
                                .and_then(|n| {
                                    trash
                                        .list()
                                        .into_iter()
                                        .find(|t| t.name == n.to_string_lossy())
                                })
                                .map(|t| t.original)
                                .unwrap_or_else(|| p.clone()),
                            _ => p.clone(),
                        };
                        events.push(if permanent {
                            Event::FileDeleted {
                                path: shown(&original),
                            }
                        } else {
                            Event::FileTrashed { path: shown(p) }
                        });
                    }
                }
                Ok((elsewhere, events))
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
        },
        |result| match result {
            Ok((elsewhere, events)) => Message::Deleted(elsewhere, events),
            Err(why) => Message::Done(Err(why)),
        },
    )
}

fn keys(h: &mut Nexus, key: Key, mods: Modifiers) -> Task<Message> {
    if h.share.is_some() || h.connect.is_some() {
        if key == Key::Named(Named::Escape) {
            h.share = None;
            h.connect = None;
        }
        return Task::none();
    }
    if h.renaming.is_some() {
        if key == Key::Named(Named::Escape) {
            h.renaming = None;
        }
        return Task::none();
    }
    if h.dialog.is_some() {
        return match key {
            Key::Named(Named::Escape) => update(h, Message::Cancel),
            Key::Named(Named::Enter) => update(h, Message::Confirm),
            _ => Task::none(),
        };
    }
    if h.menu.is_some() && key == Key::Named(Named::Escape) {
        h.menu = None;
        return Task::none();
    }
    if (h.searching || !h.query.is_empty()) && key == Key::Named(Named::Escape) {
        h.searching = false;
        return update(h, Message::Search(String::new()));
    }
    let ctrl = mods.control();
    // Ctrl+F, or simply typing, shows the search box (D95).
    if let Key::Character(c) = key.as_ref() {
        let typed = !ctrl && !mods.alt() && !mods.logo() && c.chars().any(|ch| !ch.is_control());
        if (ctrl && c.eq_ignore_ascii_case("f")) || typed {
            let start = h.searching;
            h.searching = true;
            let focus = iced::widget::operation::focus(SEARCH_FIELD);
            if typed && !start {
                return Task::batch([update(h, Message::Search(c.to_string())), focus]);
            }
            return focus;
        }
    }
    match key.as_ref() {
        Key::Character("c") if ctrl => return update(h, Message::Copy),
        Key::Character("x") if ctrl => return update(h, Message::Cut),
        Key::Character("v") if ctrl => return update(h, Message::Paste),
        Key::Character("a") if ctrl => {
            h.selected = h.entries.iter().map(|e| e.path.clone()).collect();
        }
        Key::Character("n") if ctrl && mods.shift() => return update(h, Message::NewFolder),
        Key::Named(Named::Delete) => return update(h, Message::Delete),
        Key::Named(Named::F2) => {
            if let Some(p) = h.selected.iter().next().cloned() {
                if h.location != Location::Trash {
                    return update(h, Message::StartRename(p));
                }
            }
        }
        Key::Named(Named::Enter) => {
            if let Some(p) = h.selected.iter().next().cloned() {
                return update(h, Message::Activate(p));
            }
        }
        Key::Named(Named::Backspace) => return update(h, Message::Back),
        Key::Named(Named::ArrowUp) if mods.alt() => return update(h, Message::Up),
        Key::Named(Named::ArrowLeft) if mods.alt() => {
            return update(
                h,
                if h.rtl {
                    Message::Forward
                } else {
                    Message::Back
                },
            )
        }
        Key::Named(Named::ArrowRight) if mods.alt() => {
            return update(
                h,
                if h.rtl {
                    Message::Back
                } else {
                    Message::Forward
                },
            )
        }
        Key::Named(Named::Escape) => h.selected.clear(),
        Key::Named(
            n @ (Named::ArrowLeft | Named::ArrowRight | Named::ArrowUp | Named::ArrowDown),
        ) => {
            if h.entries.is_empty() {
                return Task::none();
            }
            let cols = if h.shown_view() == View::Icons {
                h.columns()
            } else {
                1
            };
            let current = h.selected.iter().next_back().and_then(|p| h.index_of(p));
            let last = h.entries.len() - 1;
            // Left and right swap in right-to-left languages.
            let (left, right) = if h.rtl { (1i64, -1i64) } else { (-1, 1) };
            let step = match n {
                Named::ArrowLeft if h.shown_view() == View::Icons => left,
                Named::ArrowRight if h.shown_view() == View::Icons => right,
                Named::ArrowUp => -(cols as i64),
                Named::ArrowDown => cols as i64,
                _ => 0,
            };
            let next = match current {
                None => 0,
                Some(i) => (i as i64 + step).clamp(0, last as i64) as usize,
            };
            let path = h.entries[next].path.clone();
            if mods.shift() {
                let start = h.anchor.unwrap_or(next);
                let (a, b) = if start <= next {
                    (start, next)
                } else {
                    (next, start)
                };
                h.selected = h.entries[a..=b].iter().map(|e| e.path.clone()).collect();
            } else {
                h.selected.clear();
                h.selected.insert(path);
                h.anchor = Some(next);
            }
        }
        _ => {}
    }
    Task::none()
}

// ------------------------------------------------------------------- view

fn rgb(c: Color) -> (u8, u8, u8) {
    style::rgb(c)
}

impl Nexus {
    /// A picture, made once: kind 0 a symbol, 1 a folder, 2 a file page
    /// (`which` is the file kind's number then).
    fn picture(&self, kind: u8, which: u8, px: u32, colour: (u8, u8, u8)) -> image::Handle {
        let key = (kind * 64 + which, px, colour);
        self.pictures
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| match kind {
                1 => {
                    // `colour` is the folder's colour (its face's bottom);
                    // the theme's own folder has its own top (D88).
                    let top = if colour == rgb(self.look.folder_bottom) {
                        rgb(self.look.folder_top)
                    } else {
                        meridian_icons::folder_top(colour)
                    };
                    // In the theme's folder shape (D88).
                    image::Handle::from_rgba(
                        px,
                        px,
                        meridian_icons::folder_shaped_rgba(
                            px,
                            self.look.folder_shape,
                            top,
                            colour,
                            rgb(self.look.folder_stroke),
                            rgb(self.look.folder_mark),
                        ),
                    )
                }
                2 => {
                    let file_kind = FileKind::all()[usize::from(which).min(9)];
                    let pixels = meridian_icons::file_icon_rgba(file_kind, px)
                        .unwrap_or_else(|| vec![0; (px * px * 4) as usize]);
                    image::Handle::from_rgba(px, px, pixels)
                }
                // Sidebar and toolbar symbols: crisp 1.8-point lines at
                // any size (D94); drawn at twice the size for sharpness.
                3 => {
                    symbols::handle_with_line(SYMBOLS[usize::from(which)], px, px / 2, 2.4, colour)
                }
                _ => {
                    symbols::handle_with_line(SYMBOLS[usize::from(which)], px, px / 2, 1.8, colour)
                }
            })
            .clone()
    }

    fn symbol(&self, s: Symbol, px: u32, colour: Color) -> Element<'_, Message> {
        let which = SYMBOLS.iter().position(|x| *x == s).unwrap_or(0) as u8;
        image(self.picture(0, which, px * 2, rgb(colour)))
            .width(px as f32)
            .height(px as f32)
            .into()
    }

    /// A bolder symbol (2.4-point lines): Back and Forward (D94).
    fn bold_symbol(&self, s: Symbol, px: u32, colour: Color) -> Element<'_, Message> {
        let which = SYMBOLS.iter().position(|x| *x == s).unwrap_or(0) as u8;
        image(self.picture(3, which, px * 2, rgb(colour)))
            .width(px as f32)
            .height(px as f32)
            .into()
    }

    /// The list view's small picture (D95, as in your theme pictures): the
    /// theme's folder (a folder's colour shows as a dot instead), or a
    /// plain page symbol in the theme's colour.
    fn list_picture(&self, e: &Entry, px: u32) -> Element<'_, Message> {
        if e.is_dir {
            return image(self.picture(1, 0, px * 2, rgb(self.look.folder_bottom)))
                .width(px as f32)
                .height(px as f32)
                .into();
        }
        self.symbol(Symbol::Document, px, self.look.list_icon)
    }

    /// The big picture of an entry: its thumbnail, a folder, or a page with
    /// the type written on it.
    fn item_picture(&self, e: &Entry, px: u32) -> Element<'_, Message> {
        if let Some(Some(handle)) = self.thumbs.get(&e.path) {
            return container(image(handle.clone()).content_fit(iced::ContentFit::Contain))
                .width(px as f32)
                .height(px as f32)
                .center_x(px as f32)
                .center_y(px as f32)
                .into();
        }
        if e.is_dir {
            return image(self.picture(1, 0, px * 2, self.folder_colour(&e.path)))
                .width(px as f32)
                .height(px as f32)
                .into();
        }
        let file_kind = FileKind::from_name(&e.name);
        let which = FileKind::all()
            .iter()
            .position(|k| *k == file_kind)
            .unwrap_or(9) as u8;
        let page = image(self.picture(2, which, px * 2, (0, 0, 0)))
            .width(px as f32)
            .height(px as f32);
        // Small icons show the badge colour alone; the type is written
        // from 48 pixels up, where it fits.
        if px < 48 {
            return page.into();
        }
        // The type written on the badge (the blueprint: "a coloured badge
        // naming the type").
        let s = px as f32 / 24.0;
        let (bx, by, bw, bh) = art::BADGE;
        let label = container(
            text(files::type_label(&e.name))
                .size((bh * s * 0.62).max(9.0))
                .color(Color::WHITE)
                .font(iced::Font {
                    weight: iced::font::Weight::Bold,
                    ..self.look.font
                }),
        )
        .width(bw * s)
        .height(bh * s)
        .center_x(bw * s)
        .center_y(bh * s);
        stack![page, pin(label).position(Point::new(bx * s, by * s))]
            .width(px as f32)
            .height(px as f32)
            .into()
    }
}

/// Every symbol Nexus uses, so pictures can be remembered by number.
const SYMBOLS: [Symbol; 31] = [
    Symbol::Folder,
    Symbol::Apps,
    Symbol::Document,
    Symbol::Picture,
    Symbol::Music,
    Symbol::Download,
    Symbol::Cloud,
    Symbol::Server,
    Symbol::Usb,
    Symbol::Trash,
    Symbol::Grid,
    Symbol::List,
    Symbol::Back,
    Symbol::Up,
    Symbol::Plus,
    Symbol::Cut,
    Symbol::Copy,
    Symbol::Paste,
    Symbol::Pencil,
    Symbol::Share,
    Symbol::Info,
    Symbol::Screen,
    Symbol::Chevron,
    Symbol::ChevronLeft,
    Symbol::Eject,
    Symbol::FolderPlus,
    Symbol::Search,
    Symbol::Star,
    // The Trash's Restore and Delete Forever (D99).
    Symbol::Restore,
    Symbol::TrashForever,
    // A network drive's Forget (D99).
    Symbol::Close,
];

fn shorten(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_string();
    }
    let keep: String = name.chars().take(max.saturating_sub(1)).collect();
    format!("{keep}…")
}

fn when(t: Option<SystemTime>, offset: i64) -> String {
    use meridian_shell::dates::local;
    let Some(secs) = t
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
    else {
        return String::new();
    };
    let (day, minutes) = local(secs, offset);
    day_and_time(day, minutes / 60, minutes % 60, offset)
}

/// As in your theme pictures (D95): "Today at", "Yesterday at", then
/// "Dec 7, 2026 at"; the time as the clock shows it (12-hour unless
/// Settings says 24, D98).
fn day_and_time(day: meridian_shell::dates::Day, hour: u32, minute: u32, offset: i64) -> String {
    use meridian_shell::dates::{days_from_civil, local, MONTHS};
    let (today, _) = local(meridian_shell::dates::now_secs(), offset);
    let time = meridian_config::clock::time(hour, minute);
    match days_from_civil(today) - days_from_civil(day) {
        0 => format!("Today at {time}"),
        1 => format!("Yesterday at {time}"),
        _ => format!(
            "{} {}, {} at {time}",
            &MONTHS[usize::from(day.month.clamp(1, 12) - 1)][..3],
            day.day,
            day.year
        ),
    }
}

/// When something went to the Trash ("2026-12-12T12:59:47", local time,
/// as the Trash notes it), in the same words as the other dates (D99).
fn deleted_when(stamp: &str, offset: i64) -> String {
    let parse = || -> Option<(meridian_shell::dates::Day, u32, u32)> {
        let (date, time) = stamp.split_once('T')?;
        let mut d = date.split('-');
        let day = meridian_shell::dates::Day {
            year: d.next()?.parse().ok()?,
            month: d.next()?.parse().ok()?,
            day: d.next()?.parse().ok()?,
        };
        let mut t = time.split(':');
        Some((day, t.next()?.parse().ok()?, t.next()?.parse().ok()?))
    };
    match parse() {
        Some((day, hour, minute)) => day_and_time(day, hour, minute, offset),
        None => stamp.replace('T', " "),
    }
}

/// A folder in the path at the bottom. The current one is marked: the
/// theme's own way (Swiss Ink's yellow highlighter with an ink edge, D88)
/// or a soft accent tint.
fn crumb_button<'a>(
    look: Look,
    content: Element<'a, Message>,
    current: bool,
) -> button::Button<'a, Message> {
    match (current, look.crumb) {
        (true, Some(fill)) => button(content).style(move |_, _| button::Style {
            background: Some(Background::Color(fill)),
            text_color: look.crumb_text.unwrap_or(look.text),
            border: Border {
                radius: if look.dashed {
                    iced::border::Radius {
                        top_left: 8.0,
                        top_right: 3.0,
                        bottom_right: 10.0,
                        bottom_left: 4.0,
                    }
                } else {
                    (look.radius * 0.6).clamp(3.0, 14.0).into()
                },
                // The theme's outline (D95), if it has one.
                color: look.crumb_box.unwrap_or(Color::TRANSPARENT),
                width: if look.crumb_box.is_some() { 1.5 } else { 0.0 },
            },
            ..button::Style::default()
        }),
        _ => plain_button(look, content, current),
    }
}

fn plain_button<'a>(
    look: Look,
    content: Element<'a, Message>,
    active: bool,
) -> button::Button<'a, Message> {
    button(content).style(move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: (active || hover).then_some(Background::Color(Color {
                a: if active { 0.16 } else { 0.08 },
                ..if active { look.accent } else { look.ink }
            })),
            text_color: if status == button::Status::Disabled {
                Color {
                    a: 0.4,
                    ..look.text
                }
            } else {
                look.text
            },
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    })
}

/// A place in the sidebar: the theme's selected look (D95) when `active`,
/// a soft tint under the pointer.
fn side_button<'a>(
    look: Look,
    content: Element<'a, Message>,
    active: bool,
) -> button::Button<'a, Message> {
    button(content).style(move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let fill = if active {
            Some(look.side_fill.unwrap_or(Color {
                a: 0.16,
                ..look.accent
            }))
        } else if hover {
            Some(Color {
                a: 0.08,
                ..look.ink
            })
        } else {
            None
        };
        button::Style {
            background: fill.map(Background::Color),
            text_color: look.text,
            border: Border {
                radius: (look.radius * 0.6).clamp(0.0, 14.0).into(),
                color: look
                    .side_box
                    .filter(|_| active)
                    .unwrap_or(Color::TRANSPARENT),
                width: if active && look.side_box.is_some() {
                    1.0
                } else {
                    0.0
                },
            },
            ..button::Style::default()
        }
    })
}

fn sidebar(h: &Nexus) -> Element<'_, Message> {
    let look = h.look;
    // Section names in small capitals, bold (D94).
    let heading = |t: &'static str| -> Element<'_, Message> {
        let bold = iced::Font {
            weight: iced::font::Weight::Bold,
            ..look.font
        };
        container(
            text(t.to_uppercase())
                .size(11)
                .font(bold)
                .color(look.side_heading)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .padding(iced::Padding {
            top: 14.0,
            bottom: 4.0,
            left: 10.0,
            right: 10.0,
        })
        .into()
    };
    // The selected place in the theme's own way (D95, from your theme
    // pictures): a fill, a bar down its left side, an outline, its own
    // text colour; or the soft tint of before.
    let entry =
        |sym: Symbol, label: String, to: Option<Location>, active: bool| -> Element<'_, Message> {
            let ink = match look.side_text {
                Some(c) if active => c,
                _ => look.text,
            };
            let weight = if active && look.side_text.is_some() {
                iced::font::Weight::Bold
            } else {
                iced::font::Weight::Normal
            };
            let content = row![
                h.symbol(sym, 18, ink),
                text(label).size(14).color(ink).font(iced::Font {
                    weight,
                    ..look.font
                })
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            let bar = look.side_bar.filter(|_| active);
            let content: Element<'_, Message> = match bar {
                Some(c) => row![
                    container(Space::new().width(3).height(20)).style(move |_: &Theme| {
                        container::Style {
                            background: Some(Background::Color(c)),
                            border: Border {
                                radius: 2.0.into(),
                                ..Border::default()
                            },
                            ..container::Style::default()
                        }
                    }),
                    content
                ]
                .spacing(7)
                .align_y(Alignment::Center)
                .into(),
                None => content.into(),
            };
            let mut b = side_button(look, content, active)
                .padding([6, 10])
                .width(Length::Fill);
            if bar.is_some() {
                b = b.padding(iced::Padding {
                    top: 6.0,
                    bottom: 6.0,
                    left: 0.0,
                    right: 10.0,
                });
            }
            if let Some(to) = to {
                b = b.on_press(Message::Go(to));
            }
            b.into()
        };
    let current_home = places::home_folder_of(&h.location, &h.folders);
    let mut col = Column::new().spacing(2).push(heading("Home")).push(entry(
        Symbol::Star,
        "Starred".into(),
        Some(Location::Starred),
        h.location == Location::Starred,
    ));
    for (i, (label, path)) in h.folders.iter().enumerate() {
        let sym = match *label {
            "Documents" => Symbol::Document,
            "Gallery" => Symbol::Picture,
            "Music" => Symbol::Music,
            _ => Symbol::Download,
        };
        col = col.push(entry(
            sym,
            (*label).to_string(),
            Some(Location::Folder(path.clone())),
            current_home == Some(i),
        ));
    }
    col = col.push(heading("Shared Drives"));
    // Online services (Google Drive, Box, Dropbox) are left out until the
    // person connects them (your request); signing in to them comes in a
    // later update, so none show yet.
    let here = match &h.location {
        Location::Folder(p) => Some(p.clone()),
        _ => None,
    };
    let inside = |m: &Path| here.as_ref().is_some_and(|p| p.starts_with(m));
    for (i, d) in h.drives.iter().enumerate() {
        let at = saved_drives::mount_point(h.uid, d);
        col = col.push(
            plain_button(
                look,
                row![
                    h.symbol(Symbol::Server, 18, look.text),
                    text(d.label.clone()).size(14)
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into(),
                inside(&at),
            )
            .padding([6, 10])
            .width(Length::Fill)
            .on_press(Message::OpenDrive(i)),
        );
    }
    col = col.push(
        plain_button(
            look,
            row![
                h.symbol(Symbol::Server, 18, look.text),
                // On one line, even in the narrower sidebar (D94); a drive
                // symbol and "+ Connect drive", as in your theme pictures.
                text("+ Connect drive")
                    .size(14)
                    .wrapping(iced::widget::text::Wrapping::None)
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into(),
            false,
        )
        .padding([6, 10])
        .width(Length::Fill)
        .on_press(Message::ConnectOpen),
    );
    // Nothing at all while nothing is plugged in (decision D36).
    if !h.devices.is_empty() {
        col = col.push(heading("Storage Devices"));
    }
    for (i, d) in h.devices.iter().enumerate() {
        let blocked = h.usb_rule == Rule::Block;
        let colour = if blocked {
            Color {
                a: 0.45,
                ..look.text
            }
        } else {
            look.text
        };
        let note = match h.usb_rule {
            Rule::Block => Some("Blocked by IT"),
            Rule::ReadOnly => Some("Read-only (IT)"),
            Rule::Allow => None,
        };
        let mut label = Column::new().push(text(d.title()).size(14).color(colour));
        if let Some(n) = note {
            label = label.push(text(n).size(11).color(look.text_2));
        }
        let open = plain_button(
            look,
            row![h.symbol(Symbol::Usb, 18, colour), label]
                .spacing(10)
                .align_y(Alignment::Center)
                .into(),
            d.mounted.as_deref().is_some_and(inside),
        )
        .padding([6, 10])
        .width(Length::Fill)
        .on_press(Message::OpenDevice(i));
        let eject = plain_button(look, h.symbol(Symbol::Eject, 16, look.text_2), false)
            .padding(6)
            .on_press(Message::Eject(i));
        col = col.push(row![open, eject].align_y(Alignment::Center));
    }
    col = col.push(Space::new().height(Length::Fill)).push(entry(
        Symbol::Trash,
        "Trash".into(),
        Some(Location::Trash),
        h.location == Location::Trash,
    ));
    container(col.padding(8))
        .width(SIDEBAR_W)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            // As an island (D88), the island draws the rounded background.
            background: (!look.islands).then_some(Background::Color(look.surface_2)),
            ..container::Style::default()
        })
        .into()
}

fn title_of(h: &Nexus) -> String {
    match &h.location {
        Location::Trash => "Trash".into(),
        Location::Starred => "Starred".into(),
        Location::Cloud(id) => places::CLOUD_SERVICES
            .iter()
            .find(|(k, _)| k == id)
            .map(|(_, n)| (*n).to_string())
            .unwrap_or_default(),
        Location::Folder(p) => {
            if let Some((label, _)) = h.folders.iter().find(|(_, f)| f == p) {
                (*label).to_string()
            } else if p == &h.home {
                "Home".into()
            } else {
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.to_string_lossy().into_owned())
            }
        }
    }
}

/// The leaning Back/Forward frame picture, made once per colour pair.
fn slant_frame(fill: (u8, u8, u8), edge: (u8, u8, u8)) -> image::Handle {
    type Kept = Option<(((u8, u8, u8), (u8, u8, u8)), image::Handle)>;
    thread_local! {
        static KEPT: std::cell::RefCell<Kept> = const { std::cell::RefCell::new(None) };
    }
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        if let Some((key, handle)) = k.as_ref() {
            if *key == (fill, edge) {
                return handle.clone();
            }
        }
        let handle = image::Handle::from_rgba(
            NAV_W,
            NAV_H,
            meridian_shell::bar_style::slanted_pill(NAV_W, NAV_H, 7.0, fill, Some(edge)),
        );
        *k = Some(((fill, edge), handle.clone()));
        handle
    })
}

/// The leaning Back/Forward frame's size (Mecha Cockpit, D88).
const NAV_W: u32 = 96;
const NAV_H: u32 = 38;

/// Below this width the toolbar's buttons lose their names.
const COMPACT: f32 = 760.0;
/// Height of the toolbar (the View menu opens just below it).
const TOOLBAR_H: f32 = 58.0;

/// The toolbar across the top of the window, under the title bar (decision
/// D36): Back and Forward, the folder's name, Search in the middle, then
/// New folder, Rename, Delete and View.
fn toolbar(h: &Nexus) -> Element<'_, Message> {
    let look = h.look;
    let compact = h.size.width < COMPACT;
    // Buttons that can't be used now are only a little softer, as in your
    // theme pictures (D95).
    let faded = look.text_2;
    // A symbol with its name underneath; softer when it can't be used now.
    let action = |s: Symbol, name: &'static str, msg: Option<Message>, active: bool| {
        let colour = if msg.is_some() { look.text } else { faded };
        let mut inner = Column::new()
            .align_x(Alignment::Center)
            .spacing(3)
            .push(h.symbol(s, 18, colour));
        if !compact {
            inner = inner.push(text(name).size(11).color(colour));
        }
        Element::from(
            plain_button(look, inner.into(), active)
                .padding(if compact { [7, 7] } else { [4, 8] })
                .on_press_maybe(msg),
        )
    };

    // Left: Back and Forward side by side in one rounded frame, then the
    // folder's name.
    let (back_sym, fwd_sym) = if h.rtl {
        (Symbol::Chevron, Symbol::ChevronLeft)
    } else {
        (Symbol::ChevronLeft, Symbol::Chevron)
    };
    let nav_button = |s: Symbol, msg: Option<Message>| {
        let colour = if msg.is_some() { look.text } else { faded };
        Element::from(
            plain_button(look, h.bold_symbol(s, 14, colour), false)
                .padding([11, 13])
                .on_press_maybe(msg),
        )
    };
    let mut nav = vec![
        nav_button(back_sym, (!h.back.is_empty()).then_some(Message::Back)),
        container(Space::new())
            .width(1)
            .height(24)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(look.line)),
                ..container::Style::default()
            })
            .into(),
        nav_button(fwd_sym, (!h.forward.is_empty()).then_some(Message::Forward)),
    ];
    if h.rtl {
        nav.reverse();
    }
    let slant = look.pill_slant;
    let nav = container(Row::with_children(nav).align_y(Alignment::Center))
        .padding(1)
        .style(move |_: &Theme| container::Style {
            border: Border {
                radius: 8.0.into(),
                // Mecha Cockpit: the leaning frame is a picture below.
                color: if slant { Color::TRANSPARENT } else { look.line },
                width: 1.0,
            },
            ..container::Style::default()
        });
    let nav: Element<'_, Message> = if slant {
        // Mecha Cockpit (D88): Back and Forward in a leaning frame, like
        // the desktop pills.
        let (w, hgt) = (NAV_W, NAV_H);
        let edge = rgb(look.accent_2);
        let fill = rgb(meridian_shell::style::solid(look.surface_3));
        let picture = slant_frame(fill, edge);
        stack![
            image(picture).width(w as f32).height(hgt as f32),
            container(nav).center(Length::Fill),
        ]
        .width(w as f32)
        .height(hgt as f32)
        .into()
    } else {
        nav.into()
    };
    let mut left: Vec<Element<'_, Message>> = Vec::new();
    if h.size.width < NARROW {
        left.push(action(
            Symbol::List,
            "Places",
            Some(Message::ToggleSidebar),
            h.sidebar_open,
        ));
    }
    left.push(nav);
    left.push(
        text(title_of(h))
            .size(17)
            .font(iced::Font {
                weight: if look.heading_regular {
                    iced::font::Weight::Normal
                } else {
                    iced::font::Weight::Bold
                },
                // Paper's serif titles (D88).
                ..look.title_font.unwrap_or(iced::Font::DEFAULT)
            })
            .color(look.text)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    if h.rtl {
        left.reverse();
    }

    // Middle: Search (the current folder only).
    let search_w = (h.size.width * 0.28).clamp(120.0, 260.0);
    let mut search_row = vec![
        h.symbol(Symbol::Search, 15, look.text_2),
        text_input("Search", &h.query)
            .id(SEARCH_FIELD)
            .on_input(Message::Search)
            .size(14)
            .padding([5, 4])
            .style(move |_: &Theme, _| text_input::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border::default(),
                icon: look.text_2,
                placeholder: look.text_2,
                value: look.text,
                selection: Color {
                    a: 0.35,
                    ..look.accent
                },
            })
            .into(),
    ];
    if h.rtl {
        search_row.reverse();
    }
    let search = container(
        Row::with_children(search_row)
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding([1, 10])
    .width(search_w)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface)),
        border: Border {
            radius: 8.0.into(),
            color: look.line,
            width: 1.0,
        },
        ..container::Style::default()
    });

    // Right: what can be done here.
    let in_folder = matches!(h.location, Location::Folder(_));
    let mut right: Vec<Element<'_, Message>> = Vec::new();
    match h.location {
        Location::Folder(ref p) => {
            if let Some(d) = h
                .drives
                .iter()
                .find(|d| p.starts_with(saved_drives::mount_point(h.uid, d)))
            {
                let at = saved_drives::mount_point(h.uid, d);
                // With icons, like the other buttons (your request, D99).
                right.push(action(
                    Symbol::Eject,
                    "Disconnect",
                    Some(Message::DisconnectDrive(at.clone())),
                    false,
                ));
                right.push(action(
                    Symbol::Close,
                    "Forget",
                    Some(Message::ForgetDrive(at)),
                    false,
                ));
            }
        }
        // With an icon, like the other buttons (your request, D99).
        Location::Trash => right.push(action(
            Symbol::Trash,
            "Empty Trash",
            (!h.entries.is_empty()).then_some(Message::EmptyTrash),
            false,
        )),
        Location::Starred | Location::Cloud(_) => {}
    }
    // The Trash: Restore instead of New Folder, Rename and Delete; Empty
    // Trash empties it (your request, D99). Deleting just some items
    // forever is in the right-click menu and on the Delete key.
    let in_trash = h.location == Location::Trash;
    if in_trash {
        right.push(action(
            Symbol::Restore,
            "Restore",
            (!h.selected.is_empty()).then_some(Message::RestoreSelected),
            false,
        ));
    } else {
        right.push(action(
            Symbol::FolderPlus,
            "New Folder",
            in_folder.then_some(Message::NewFolder),
            false,
        ));
        right.push(action(
            Symbol::Pencil,
            "Rename",
            match h.selected.iter().next() {
                Some(p)
                    if (in_folder || h.location == Location::Starred) && h.selected.len() == 1 =>
                {
                    Some(Message::StartRename(p.clone()))
                }
                _ => None,
            },
            false,
        ));
        right.push(action(
            Symbol::Trash,
            "Delete",
            (!h.selected.is_empty() && !matches!(h.location, Location::Cloud(_)))
                .then_some(Message::Delete),
            false,
        ));
    }
    // The symbol of the view it switches to (D95, as in your pictures).
    right.push(action(
        if h.shown_view() == View::List {
            Symbol::Grid
        } else {
            Symbol::List
        },
        "View",
        // One press switches between icons and list (your request).
        Some(Message::SetView(if h.shown_view() == View::Icons {
            View::List
        } else {
            View::Icons
        })),
        false,
    ));
    if h.rtl {
        right.reverse();
    }

    let left = container(
        Row::with_children(left)
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .clip(true)
    .align_x(if h.rtl {
        iced::alignment::Horizontal::Right
    } else {
        iced::alignment::Horizontal::Left
    });
    let right = container(
        Row::with_children(right)
            .spacing(if compact { 2 } else { 4 })
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .align_x(if h.rtl {
        iced::alignment::Horizontal::Left
    } else {
        iced::alignment::Horizontal::Right
    });
    // The search box only while searching (D95).
    let mut parts: Vec<Element<'_, Message>> = if h.searching || !h.query.is_empty() {
        vec![left.into(), search.into(), right.into()]
    } else {
        vec![left.into(), right.into()]
    };
    if h.rtl {
        parts.reverse();
    }
    let bar = container(
        Row::with_children(parts)
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .padding([0, 12])
    .height(TOOLBAR_H)
    .align_y(iced::alignment::Vertical::Center)
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface_2)),
        // Islands (D88): the title bar and toolbar are one rounded box.
        border: if look.islands {
            Border {
                radius: island_bottom(),
                color: look.line,
                width: 1.0,
            }
        } else {
            Border::default()
        },
        ..container::Style::default()
    });
    if look.islands {
        return bar.into();
    }
    // A line between the toolbar and the window below it, in the window
    // outline's colour.
    column![bar, outline_line(h, Length::Fill, Length::Fixed(2.0))].into()
}

/// How round floating islands are (Smoked Bento, D88).
const ISLAND_RADIUS: f32 = 12.0;
/// The gap between islands.
const ISLAND_GAP: f32 = 8.0;

/// Rounded bottom corners only (an island's lower part).
fn island_bottom() -> iced::border::Radius {
    iced::border::Radius {
        top_left: 0.0,
        top_right: 0.0,
        bottom_right: ISLAND_RADIUS,
        bottom_left: ISLAND_RADIUS,
    }
}

/// A floating island: a rounded box with a faint edge (D88).
fn island<'a>(look: Look, content: Element<'a, Message>, fill: Color) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: ISLAND_RADIUS.into(),
                color: look.line,
                width: 1.0,
            },
            ..container::Style::default()
        })
        .into()
}

/// A dividing line in the window outline's colour: under the toolbar,
/// above the bottom bar and between the sidebar and the files.
fn outline_line<'a>(h: &Nexus, width: Length, height: Length) -> Element<'a, Message> {
    let colour = meridian_shell::style::outline(h.look, h.focused);
    if h.look.dashed {
        // Swiss Ink (D88): a dashed pen line.
        return meridian_shell::pattern::dashes(colour, width == Length::Fill).into();
    }
    container(Space::new())
        .width(width)
        .height(height)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(colour)),
            ..container::Style::default()
        })
        .into()
}

/// One item in the icon view.
fn tile<'a>(h: &'a Nexus, e: &'a Entry) -> Element<'a, Message> {
    let look = h.look;
    let selected = h.selected.contains(&e.path);
    let hovered = h.hovered.as_ref() == Some(&e.path);
    let name: Element<'_, Message> = match &h.renaming {
        Some((p, value, _)) if p == &e.path => text_input("", value)
            .id(RENAME_FIELD)
            .on_input(Message::RenameText)
            .on_submit(Message::RenameDone)
            .size(13)
            .padding(3)
            .into(),
        _ => text(shorten(&e.name, 30))
            .size(13)
            .color(look.text)
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .into(),
    };
    let body = container(
        column![
            container(h.item_picture(e, 64)).center_x(Length::Fill),
            name
        ]
        .spacing(6),
    )
    .width(TILE_W)
    .height(126)
    .padding(6)
    // No box around items, only a soft tint under the pointer (D94).
    .style(move |_: &Theme| container::Style {
        background: if selected {
            Some(Background::Color(Color {
                a: 0.22,
                ..look.accent
            }))
        } else if hovered {
            Some(Background::Color(Color {
                a: 0.07,
                ..look.ink
            }))
        } else {
            None
        },
        border: Border {
            radius: 8.0.into(),
            color: if selected {
                Color {
                    a: 0.6,
                    ..look.accent
                }
            } else {
                Color::TRANSPARENT
            },
            width: 1.0,
        },
        ..container::Style::default()
    });
    mouse_area(body)
        .on_enter(Message::Hover(Some(e.path.clone())))
        .on_exit(Message::Hover(None))
        .on_press(Message::Click(e.path.clone()))
        .on_double_click(Message::Activate(e.path.clone()))
        .on_right_press(Message::RightClick(Some(e.path.clone())))
        .into()
}

/// One picture in the Gallery's photo grid: a large thumbnail filling its
/// box, the name below. Folders and other files keep their icon.
fn photo_tile<'a>(h: &'a Nexus, e: &'a Entry) -> Element<'a, Message> {
    let look = h.look;
    let selected = h.selected.contains(&e.path);
    let picture: Element<'a, Message> = match h.covers.get(&e.path) {
        // Already cut to the box's shape, so it fills it exactly.
        Some(handle) => image(handle.clone())
            .content_fit(iced::ContentFit::Fill)
            .width(PHOTO_W - 12.0)
            .height(PHOTO_H)
            .into(),
        None => container(h.item_picture(e, 64))
            .width(PHOTO_W - 12.0)
            .height(PHOTO_H)
            .center_x(PHOTO_W - 12.0)
            .center_y(PHOTO_H)
            .into(),
    };
    let name: Element<'a, Message> = match &h.renaming {
        Some((p, value, _)) if p == &e.path => text_input("", value)
            .id(RENAME_FIELD)
            .on_input(Message::RenameText)
            .on_submit(Message::RenameDone)
            .size(13)
            .padding(3)
            .into(),
        _ => text(shorten(&e.name, 24))
            .size(12)
            .color(look.text_2)
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .into(),
    };
    let body = container(column![picture, name].spacing(6))
        .width(PHOTO_W)
        .padding(6)
        .style(move |_: &Theme| container::Style {
            background: selected.then_some(Background::Color(Color {
                a: 0.22,
                ..look.accent
            })),
            border: Border {
                radius: 8.0.into(),
                color: if selected {
                    Color {
                        a: 0.6,
                        ..look.accent
                    }
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
            },
            ..container::Style::default()
        });
    mouse_area(body)
        .on_press(Message::Click(e.path.clone()))
        .on_double_click(Message::Activate(e.path.clone()))
        .on_right_press(Message::RightClick(Some(e.path.clone())))
        .into()
}

/// Column widths of the list view (shares of the row), the header and the
/// rows alike: Name, Size, Modified, Kind; in the Trash: Name, From, Deleted.
const COL_NAME: u16 = 5;
const COL_SIZE: u16 = 2;
const COL_MODIFIED: u16 = 3;
const COL_KIND: u16 = 2;
const COL_FROM: u16 = 4;
/// Narrower windows drop columns (window-sizes.md).
const LIST_WIDE: f32 = 760.0;
const LIST_MEDIUM: f32 = 560.0;

/// The list view's header (decision D39): column names; clicking one sorts
/// by it, again turns the order round; an arrow shows which and how.
fn list_header(h: &Nexus) -> Element<'_, Message> {
    let look = h.look;
    let wide = h.size.width >= LIST_WIDE;
    let medium = h.size.width >= LIST_MEDIUM;
    // In the list's font (Paper's italic serif, D95), semibold.
    let bold = iced::Font {
        weight: iced::font::Weight::Semibold,
        ..look.list_font
    };
    // Each column's name, its sort mark at the column's far end, and a
    // thin line before the next column (D95, as in your theme pictures).
    let column = |label: &'static str, by: Option<SortBy>, share: u16| -> Element<'_, Message> {
        let right = by == Some(SortBy::Size);
        let mut parts: Vec<Element<'_, Message>> = Vec::new();
        if right {
            parts.push(Space::new().width(Length::Fill).into());
        }
        parts.push(text(label).size(12).font(bold).color(look.text_2).into());
        if !right {
            parts.push(Space::new().width(Length::Fill).into());
        }
        if let Some(b) = by {
            if h.sort.0 == b {
                parts.push(
                    text(if h.sort.1 { "\u{02C4}" } else { "\u{02C5}" })
                        .size(11)
                        .color(look.text_2)
                        .into(),
                );
            }
        }
        if by != Some(SortBy::Kind) && label != "Deleted" {
            parts.push(
                container(Space::new().width(1).height(14))
                    .style(move |_: &Theme| container::Style {
                        background: Some(Background::Color(look.line)),
                        ..container::Style::default()
                    })
                    .into(),
            );
        }
        if h.rtl {
            parts.reverse();
        }
        let label = Row::with_children(parts)
            .spacing(6)
            .align_y(Alignment::Center);
        match by {
            Some(b) => button(label)
                .padding(0)
                .style(move |_, status| button::Style {
                    text_color: look.text_2,
                    background: matches!(status, button::Status::Hovered)
                        .then_some(Background::Color(Color::TRANSPARENT)),
                    ..button::Style::default()
                })
                .on_press(Message::Sort(b))
                .width(Length::FillPortion(share))
                .into(),
            None => container(label).width(Length::FillPortion(share)).into(),
        }
    };
    // The disclosure mark's and the picture's room, then the columns:
    // Name | Date Modified | Size | Kind (D94).
    let mut cells: Vec<Element<'_, Message>> = vec![
        Space::new().width(LIST_LEAD).into(),
        column("Name", Some(SortBy::Name), COL_NAME),
    ];
    if h.location == Location::Trash {
        if medium {
            cells.push(column("From", None, COL_FROM));
        }
        cells.push(column("Deleted", None, COL_MODIFIED));
    } else {
        if medium {
            cells.push(column(
                "Date Modified",
                Some(SortBy::Modified),
                COL_MODIFIED,
            ));
        }
        cells.push(column("Size", Some(SortBy::Size), COL_SIZE));
        if wide {
            cells.push(column("Kind", Some(SortBy::Kind), COL_KIND));
        }
    }
    if h.rtl {
        cells.reverse();
    }
    container(
        Row::with_children(cells)
            .spacing(12)
            .align_y(Alignment::Center),
    )
    // A shaded header row, 24 points tall (D94).
    .height(LIST_ROW_H)
    .padding([0, 10])
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface_2)),
        ..container::Style::default()
    })
    .into()
}

/// An empty row below the last item, shaded like the rows (D95).
fn filler_row<'a>(look: Look, index: usize) -> Element<'a, Message> {
    container(Space::new())
        .height(LIST_ROW_H)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: (index % 2 == 1).then_some(Background::Color(Color {
                a: 0.03,
                ..look.ink
            })),
            ..container::Style::default()
        })
        .into()
}

fn list_row<'a>(h: &'a Nexus, e: &'a Entry, offset: i64, index: usize) -> Element<'a, Message> {
    let look = h.look;
    let selected = h.selected.contains(&e.path);
    let name: Element<'_, Message> = match &h.renaming {
        Some((p, value, _)) if p == &e.path => text_input("", value)
            .id(RENAME_FIELD)
            .on_input(Message::RenameText)
            .on_submit(Message::RenameDone)
            .size(14)
            .padding(2)
            .into(),
        _ => text(e.name.clone())
            .size(14)
            .font(look.list_font)
            .color(look.text)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    };
    // Folders show a disclosure mark before their picture (D94).
    let mark = text(if e.is_dir { "\u{203A}" } else { "" })
        .size(14)
        .color(look.text_2)
        .width(10);
    // The name, then a folder's colour as a dot at the end of the column
    // (D95, as in your theme pictures).
    let mut name_cell = row![container(name).width(Length::Fill).clip(true)]
        .spacing(6)
        .align_y(Alignment::Center);
    if let Some((r, g, b)) = e.is_dir.then(|| h.colors.get(&e.path)).flatten() {
        name_cell = name_cell.push(container(Space::new().width(8).height(8)).style(
            move |_: &Theme| container::Style {
                background: Some(Background::Color(Color::from_rgb8(r, g, b))),
                border: Border {
                    radius: 4.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            },
        ));
    }
    let lead = row![mark, h.list_picture(e, 16)]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(LIST_LEAD);
    let mut cells: Vec<Element<'_, Message>> = vec![
        lead.into(),
        container(name_cell)
            .width(Length::FillPortion(COL_NAME))
            .clip(true)
            .into(),
    ];
    let wide = h.size.width >= LIST_WIDE;
    let medium = h.size.width >= LIST_MEDIUM;
    if h.location == Location::Trash {
        if let Some(t) = h.trashed.get(&e.path) {
            if medium {
                cells.push(
                    text(
                        t.original
                            .parent()
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                    )
                    .size(13)
                    .color(look.text_2)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .width(Length::FillPortion(COL_FROM))
                    .into(),
                );
            }
            cells.push(
                text(deleted_when(
                    &t.deleted,
                    meridian_shell::dates::local_offset(),
                ))
                .size(13)
                .color(look.text_2)
                .wrapping(iced::widget::text::Wrapping::None)
                .width(Length::FillPortion(COL_MODIFIED))
                .into(),
            );
        }
    } else {
        if medium {
            cells.push(
                text(when(e.modified, offset))
                    .size(13)
                    .color(look.list_meta)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .width(Length::FillPortion(COL_MODIFIED))
                    .into(),
            );
        }
        // Sizes line up on the right (D95).
        cells.push(
            text(if e.is_dir {
                "--".to_string()
            } else {
                files::human_size(e.size)
            })
            .size(13)
            .color(look.list_meta)
            .wrapping(iced::widget::text::Wrapping::None)
            .align_x(iced::alignment::Horizontal::Right)
            .width(Length::FillPortion(COL_SIZE))
            .into(),
        );
        if wide {
            cells.push(
                text(files::kind_label(&e.name, e.is_dir))
                    .size(13)
                    .color(look.list_meta)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .width(Length::FillPortion(COL_KIND))
                    .into(),
            );
        }
    }
    if h.rtl {
        cells.reverse();
    }
    let body = container(
        Row::with_children(cells)
            .spacing(12)
            .align_y(Alignment::Center),
    )
    // 24-point rows (D94).
    .height(LIST_ROW_H)
    .padding([0, 10])
    .width(Length::Fill)
    .clip(true)
    .style(move |_: &Theme| container::Style {
        // Every other row is shaded, like a table (decision D39).
        background: if selected {
            Some(Background::Color(Color {
                a: 0.22,
                ..look.accent
            }))
        } else if index % 2 == 1 {
            Some(Background::Color(Color {
                a: 0.03,
                ..look.ink
            }))
        } else {
            None
        },
        ..container::Style::default()
    });
    mouse_area(body)
        .on_press(Message::Click(e.path.clone()))
        .on_double_click(Message::Activate(e.path.clone()))
        .on_right_press(Message::RightClick(Some(e.path.clone())))
        .into()
}

fn content(h: &Nexus) -> Element<'_, Message> {
    let look = h.look;
    if let Location::Cloud(id) = h.location {
        let name = places::CLOUD_SERVICES
            .iter()
            .find(|(k, _)| *k == id)
            .map(|(_, n)| *n)
            .unwrap_or_default();
        return container(
            column![
                h.symbol(Symbol::Cloud, 48, look.text_2),
                text(name).size(22).color(look.text),
                text(format!(
                    "{name} connects once accounts come to Settings.\nUntil then, your files there can be opened in Brave."
                ))
                .size(14)
                .color(look.text_2)
                .align_x(iced::alignment::Horizontal::Center),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into();
    }
    if let Some(why) = &h.unreadable {
        return container(text(why.clone()).size(15).color(look.text_2))
            .center(Length::Fill)
            .into();
    }
    if h.entries.is_empty() {
        let note = if !h.query.trim().is_empty() && !h.listed.is_empty() {
            format!(
                "Nothing here has \u{201c}{}\u{201d} in its name.",
                h.query.trim()
            )
        } else {
            match h.location {
                Location::Trash => "The Trash is empty.",
                Location::Starred => {
                    "Nothing is starred yet.\nRight-click a file or folder and choose Add to Starred."
                }
                _ => "This folder is empty.",
            }
            .to_string()
        };
        return mouse_area(container(text(note).size(15).color(look.text_2)).center(Length::Fill))
            .on_press(Message::BackgroundClick)
            .on_right_press(Message::RightClick(None))
            .into();
    }
    let offset = meridian_shell::dates::local_offset();
    let items: Element<'_, Message> = match h.shown_view() {
        View::Icons => {
            let gallery = h.in_gallery();
            let tiles: Vec<Element<'_, Message>> = h
                .entries
                .iter()
                .map(|e| {
                    if gallery {
                        photo_tile(h, e)
                    } else {
                        tile(h, e)
                    }
                })
                .collect();
            Row::with_children(tiles)
                .spacing(TILE_GAP)
                .wrap()
                .vertical_spacing(TILE_GAP)
                .into()
        }
        // Built below, with rows to the bottom of the window.
        View::List => Space::new().into(),
    };
    // The list's header stays put while the rows scroll. The list runs
    // edge to edge, and its shaded rows go on to the bottom of the window
    // (D95, as in your theme pictures).
    if h.shown_view() == View::List {
        let count = h.entries.len();
        let rows = iced::widget::responsive(move |size| {
            let mut col = Column::with_children(
                h.entries
                    .iter()
                    .enumerate()
                    .map(|(i, e)| list_row(h, e, offset, i))
                    .collect::<Vec<_>>(),
            );
            let room = (size.height / LIST_ROW_H).floor() as usize;
            for i in count..room {
                col = col.push(filler_row(h.look, i));
            }
            scrollable(col.width(Length::Fill))
                .height(Length::Fill)
                .width(Length::Fill)
                .into()
        });
        return column![
            list_header(h),
            mouse_area(rows)
                .on_press(Message::BackgroundClick)
                .on_right_press(Message::RightClick(None)),
        ]
        .into();
    }
    // Clicking the empty space below the items clears the selection; a
    // right-click there opens the folder's own menu.
    mouse_area(
        scrollable(container(items).padding([8, 16]).width(Length::Fill))
            .height(Length::Fill)
            .width(Length::Fill),
    )
    .on_press(Message::BackgroundClick)
    .on_right_press(Message::RightClick(None))
    .into()
}

fn footer(h: &Nexus) -> Element<'_, Message> {
    let look = h.look;
    // The theme's footer (D95, from your theme pictures): its colour, a
    // typewriter font, capitals.
    let font = if look.foot_mono {
        iced::Font::MONOSPACE
    } else {
        look.font
    };
    let words = move |t: String| -> String {
        if look.foot_caps {
            t.to_uppercase()
        } else {
            t
        }
    };
    let mut items: Vec<Element<'_, Message>> = Vec::new();
    if let Location::Folder(p) = &h.location {
        let crumbs = files::breadcrumbs(p, &h.home);
        let last = crumbs.len().saturating_sub(1);
        for (i, (name, path)) in crumbs.into_iter().enumerate() {
            // Home folders by their sidebar names ("Gallery", not "Pictures").
            let name = h
                .folders
                .iter()
                .find(|(_, f)| *f == path)
                .map(|(label, _)| (*label).to_string())
                .unwrap_or(name);
            if i > 0 {
                items.push(h.symbol(
                    if h.rtl {
                        Symbol::ChevronLeft
                    } else {
                        Symbol::Chevron
                    },
                    12,
                    look.foot_text,
                ));
            }
            // The current folder in the theme's crumb colours; the others
            // in the footer's.
            let label = text(words(name)).size(13).font(font);
            let label = if i == last {
                label
            } else {
                label.color(look.foot_text)
            };
            items.push(
                crumb_button(look, label.into(), i == last)
                    .padding([3, 8])
                    .on_press(Message::Go(Location::Folder(path)))
                    .into(),
            );
        }
    }
    items.push(Space::new().width(Length::Fill).into());
    if !h.selected.is_empty() {
        let n = h.selected.len();
        items.push(
            text(if n == 1 {
                "1 selected".to_string()
            } else {
                format!("{n} selected")
            })
            .size(12)
            .color(look.text_2)
            .into(),
        );
    }
    // On organization computers only (blueprint).
    if h.organization {
        items.push(text("Managed by IT").size(12).color(look.text_2).into());
    }
    // How many items are here (D95, as in your theme pictures).
    if !matches!(h.location, Location::Cloud(_)) {
        let n = h.entries.len();
        items.push(
            text(words(if n == 1 {
                "1 item".to_string()
            } else {
                format!("{n} items")
            }))
            .size(12)
            .font(font)
            .color(look.foot_text)
            .into(),
        );
    }
    if h.rtl {
        items.reverse();
    }
    let bar = container(
        Row::with_children(items)
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding([6, 12])
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface_2)),
        border: if look.islands {
            Border {
                radius: island_bottom(),
                ..Border::default()
            }
        } else {
            Border::default()
        },
        ..container::Style::default()
    });
    // A clear line between the files and the folder path (your request).
    column![outline_line(h, Length::Fill, Length::Fixed(2.0)), bar].into()
}

/// Text and symbols for things that can't be used now, blended into the
/// background (symbol pictures are drawn in a solid colour).
fn faded(look: Look, under: Color) -> Color {
    let mix = |a: f32, b: f32| b + (a - b) * 0.4;
    Color {
        r: mix(look.text.r, under.r),
        g: mix(look.text.g, under.g),
        b: mix(look.text.b, under.b),
        a: 1.0,
    }
}

fn menu_item<'a>(
    h: &'a Nexus,
    s: Symbol,
    label: &'a str,
    msg: Option<Message>,
) -> Element<'a, Message> {
    let look = h.look;
    let enabled = msg.is_some();
    let colour = if enabled {
        look.text
    } else {
        faded(look, look.surface)
    };
    plain_button(
        look,
        row![h.symbol(s, 16, colour), text(label).size(14).color(colour)]
            .spacing(10)
            .align_y(Alignment::Center)
            .into(),
        false,
    )
    .padding([6, 10])
    .width(Length::Fill)
    .on_press_maybe(msg)
    .into()
}

fn menu_card<'a>(look: Look, content: Element<'a, Message>) -> Element<'a, Message> {
    container(content)
        .padding(6)
        .width(MENU_W)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            border: Border {
                radius: look.radius.into(),
                color: look.line,
                width: 1.0,
            },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
                offset: iced::Vector::new(0.0, 4.0),
                blur_radius: 14.0,
            },
            ..container::Style::default()
        })
        .into()
}

fn divider<'a>(look: Look) -> Element<'a, Message> {
    container(Space::new())
        .height(1)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.line)),
            ..container::Style::default()
        })
        .into()
}

fn context_menu<'a>(h: &'a Nexus, m: &'a Menu) -> Element<'a, Message> {
    let look = h.look;
    let in_trash = h.location == Location::Trash;
    let mut col = Column::new().spacing(2);
    match (&m.target, in_trash) {
        (Some(t), true) => {
            col = col
                .push(menu_item(
                    h,
                    Symbol::Restore,
                    "Restore",
                    Some(Message::Restore(t.clone())),
                ))
                .push(menu_item(
                    h,
                    Symbol::TrashForever,
                    "Delete Forever",
                    Some(Message::Delete),
                ))
                .push(divider(look))
                .push(menu_item(
                    h,
                    Symbol::Info,
                    "Properties",
                    Some(Message::Properties(t.clone())),
                ));
        }
        (Some(t), false) => {
            // The icon row: Cut, Copy, Paste, Rename, Delete (blueprint).
            let held = clipboard::location()
                .and_then(|f| clipboard::load(&f))
                .is_some();
            let icon = |s: Symbol, msg: Option<Message>| -> Element<'_, Message> {
                let colour = if msg.is_some() {
                    look.text
                } else {
                    faded(look, look.surface)
                };
                plain_button(look, h.symbol(s, 18, colour), false)
                    .padding(8)
                    .on_press_maybe(msg)
                    .into()
            };
            col = col.push(
                row![
                    icon(Symbol::Cut, Some(Message::Cut)),
                    icon(Symbol::Copy, Some(Message::Copy)),
                    icon(
                        Symbol::Paste,
                        (held && h.current_dir().is_some()).then_some(Message::Paste)
                    ),
                    icon(Symbol::Pencil, Some(Message::StartRename(t.clone()))),
                    icon(Symbol::Trash, Some(Message::Delete)),
                ]
                .spacing(4),
            );
            col = col.push(divider(look));
            if !t.is_dir() {
                col = col.push(menu_item(
                    h,
                    Symbol::Apps,
                    "Open with…",
                    Some(Message::OpenWith(t.clone())),
                ));
            }
            let chevron = if h.rtl {
                Symbol::ChevronLeft
            } else {
                Symbol::Chevron
            };
            col = col.push(
                plain_button(
                    look,
                    row![
                        h.symbol(Symbol::Screen, 16, look.text),
                        text("Open on desktop").size(14).width(Length::Fill),
                        h.symbol(chevron, 14, look.text_2)
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .into(),
                    m.desktops_open,
                )
                .padding([6, 10])
                .width(Length::Fill)
                .on_press(Message::ToggleDesktops),
            );
            if m.desktops_open {
                for (i, count) in h.window_counts.iter().enumerate() {
                    let d = (i + 1) as u8;
                    let label = match count {
                        0 => format!("Desktop {d} · empty"),
                        1 => format!("Desktop {d} · 1 window"),
                        n => format!("Desktop {d} · {n} windows"),
                    };
                    col = col.push(
                        container(
                            plain_button(look, text(label).size(13).into(), false)
                                .padding([5, 10])
                                .width(Length::Fill)
                                .on_press(Message::OpenOnDesktop(t.clone(), d)),
                        )
                        .padding(iced::Padding {
                            left: 22.0,
                            ..iced::Padding::ZERO
                        }),
                    );
                }
            }
            let starred = h.starred.contains(t);
            col = col.push(menu_item(
                h,
                Symbol::Star,
                if starred {
                    "Remove from Starred"
                } else {
                    "Add to Starred"
                },
                Some(Message::Star(!starred)),
            ));
            if t.is_dir() {
                col = col.push(folder_colors(h, t));
            }
            // Organization computers (they have a directory); files only.
            let shareable = h.directory.is_some() && !t.is_dir();
            col = col
                .push(menu_item(
                    h,
                    Symbol::Share,
                    "Share in Messages",
                    shareable.then(|| Message::Share(t.clone())),
                ))
                .push(divider(look))
                .push(menu_item(
                    h,
                    Symbol::Info,
                    "Properties",
                    Some(Message::Properties(t.clone())),
                ));
        }
        (None, true) => {
            col = col.push(menu_item(
                h,
                Symbol::Trash,
                "Empty Trash",
                (!h.entries.is_empty()).then_some(Message::EmptyTrash),
            ));
        }
        (None, false) => {
            let held = clipboard::location()
                .and_then(|f| clipboard::load(&f))
                .is_some();
            // Starred is a list, not a folder: nothing can be made or
            // pasted there.
            if h.current_dir().is_some() {
                col = col
                    .push(menu_item(
                        h,
                        Symbol::Plus,
                        "New folder",
                        Some(Message::NewFolder),
                    ))
                    .push(menu_item(
                        h,
                        Symbol::Paste,
                        "Paste",
                        held.then_some(Message::Paste),
                    ))
                    .push(divider(look));
            }
            col = col.push(menu_item(
                h,
                if h.shown_view() == View::Icons {
                    Symbol::List
                } else {
                    Symbol::Grid
                },
                if h.shown_view() == View::Icons {
                    "Show as list"
                } else {
                    "Show as icons"
                },
                Some(Message::SetView(if h.shown_view() == View::Icons {
                    View::List
                } else {
                    View::Icons
                })),
            ));
        }
    }
    menu_card(look, col.into())
}

/// "Folder color" in a folder's right-click menu (decision D37): the
/// theme's colour and eight others as round swatches; the chosen one has a
/// ring.
fn folder_colors<'a>(h: &'a Nexus, folder: &Path) -> Element<'a, Message> {
    let look = h.look;
    let current = h.colors.name(folder);
    let swatch = |rgb: (u8, u8, u8), name: Option<&'static str>| -> Element<'a, Message> {
        let chosen = current == name;
        let fill = Color::from_rgb8(rgb.0, rgb.1, rgb.2);
        button(Space::new().width(16).height(16))
            .padding(0)
            .style(move |_, status| button::Style {
                background: Some(Background::Color(fill)),
                border: Border {
                    radius: 9.0.into(),
                    color: if chosen {
                        look.text
                    } else if status == button::Status::Hovered {
                        Color {
                            a: 0.6,
                            ..look.text
                        }
                    } else {
                        Color::TRANSPARENT
                    },
                    width: 2.0,
                },
                ..button::Style::default()
            })
            .on_press(Message::FolderColor(name))
            .into()
    };
    let mut swatches = vec![swatch(rgb(look.folder_bottom), None)];
    for (name, rgb) in colors::PALETTE {
        swatches.push(swatch(rgb, Some(name)));
    }
    if h.rtl {
        swatches.reverse();
    }
    let mut title = vec![
        h.symbol(Symbol::Folder, 16, look.text),
        text("Folder color").size(14).into(),
    ];
    if h.rtl {
        title.reverse();
    }
    column![
        container(
            Row::with_children(title)
                .spacing(10)
                .align_y(Alignment::Center)
        )
        .padding([6, 10]),
        container(Row::with_children(swatches).spacing(5)).padding(iced::Padding {
            top: 0.0,
            bottom: 6.0,
            left: 12.0,
            right: 12.0,
        }),
    ]
    .into()
}

fn dialog_view<'a>(h: &'a Nexus, d: &'a Dialog) -> Element<'a, Message> {
    let look = h.look;
    let action = |label: &'a str, msg: Message, primary: bool| -> Element<'a, Message> {
        button(text(label).size(14))
            .padding([8, 16])
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if primary {
                        Color {
                            a: if hover { 0.85 } else { 1.0 },
                            ..look.accent
                        }
                    } else {
                        Color {
                            a: if hover { 0.14 } else { 0.08 },
                            ..look.ink
                        }
                    })),
                    text_color: if primary { look.on_accent } else { look.text },
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .on_press(msg)
            .into()
    };
    let (title, body, buttons): (String, Element<'a, Message>, Vec<Element<'a, Message>>) = match d
    {
        Dialog::Delete(paths, _) => {
            let what = if paths.len() == 1 {
                format!(
                    "\"{}\"",
                    paths[0]
                        .file_name()
                        .map(|n| n.to_string_lossy())
                        .unwrap_or_default()
                )
            } else {
                format!("these {} items", paths.len())
            };
            (
                format!("Delete {what} forever?"),
                text(if h.location == Location::Trash {
                    "They can't be restored."
                } else {
                    "They're on a drive that has no Trash, so they can't be restored."
                })
                .size(14)
                .color(look.text_2)
                .into(),
                vec![
                    action("Cancel", Message::Cancel, false),
                    action("Delete Forever", Message::Confirm, true),
                ],
            )
        }
        Dialog::EmptyTrash => (
            "Empty the Trash?".into(),
            text("Everything in it is deleted forever.")
                .size(14)
                .color(look.text_2)
                .into(),
            vec![
                action("Cancel", Message::Cancel, false),
                action("Empty Trash", Message::Confirm, true),
            ],
        ),
        Dialog::Replace(path) => (
            format!(
                "Replace \"{}\"?",
                path.file_name()
                    .map(|n| n.to_string_lossy())
                    .unwrap_or_default()
            ),
            text("A file with that name is already in this folder. Saving replaces it.")
                .size(14)
                .color(look.text_2)
                .into(),
            vec![
                action("Cancel", Message::Cancel, false),
                action("Replace", Message::Confirm, true),
            ],
        ),
        Dialog::Problem(why) => (
            "Something went wrong".into(),
            text(why.clone()).size(14).color(look.text_2).into(),
            vec![action("OK", Message::Cancel, true)],
        ),
        Dialog::Properties(e, t) => {
            let line = |k: &'static str, v: String| -> Element<'a, Message> {
                row![
                    text(k).size(13).color(look.text_2).width(110),
                    text(v).size(13).color(look.text)
                ]
                .spacing(10)
                .into()
            };
            let mut col = Column::new().spacing(6);
            col = col.push(line("Kind", e.kind.describe().to_string()));
            if !e.is_dir {
                col = col.push(line("Size", files::human_size(e.size)));
            } else if let Ok(n) = std::fs::read_dir(&e.path).map(|d| d.count()) {
                col = col.push(line(
                    "Contains",
                    if n == 1 {
                        "1 item".into()
                    } else {
                        format!("{n} items")
                    },
                ));
            }
            match t {
                Some(t) => {
                    col = col
                        .push(line(
                            "Was in",
                            t.original
                                .parent()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        ))
                        .push(line(
                            "Deleted",
                            deleted_when(&t.deleted, meridian_shell::dates::local_offset()),
                        ));
                }
                None => {
                    col = col
                        .push(line(
                            "Where",
                            e.path
                                .parent()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        ))
                        .push(line(
                            "Modified",
                            when(e.modified, meridian_shell::dates::local_offset()),
                        ));
                }
            }
            (
                e.name.clone(),
                col.into(),
                vec![action("Close", Message::Cancel, true)],
            )
        }
    };
    let mut buttons_row = Row::with_children(buttons).spacing(8);
    buttons_row = buttons_row.align_y(Alignment::Center);
    let card = container(
        column![
            text(title).size(18).color(look.text),
            body,
            container(buttons_row).align_right(Length::Fill)
        ]
        .spacing(14),
    )
    .padding(22)
    .max_width(460)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface)),
        border: Border {
            radius: look.radius.into(),
            color: look.line,
            width: 1.0,
        },
        ..container::Style::default()
    });
    // A dim layer that catches clicks outside.
    mouse_area(
        container(card)
            .center(Length::Fill)
            .style(|_: &Theme| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.35))),
                ..container::Style::default()
            }),
    )
    .on_press(Message::Cancel)
    .into()
}

/// A round badge with someone's initials.
fn avatar<'a>(name: &str, seed: &str) -> Element<'a, Message> {
    const COLOURS: [(u8, u8, u8); 6] = [
        (0x2F, 0x6F, 0xD6),
        (0x1E, 0x8A, 0x5A),
        (0xC0, 0x26, 0x6D),
        (0xE0, 0x78, 0x2B),
        (0x6C, 0x63, 0xFF),
        (0x0F, 0x76, 0x6E),
    ];
    let pick = seed.bytes().fold(0usize, |a, b| {
        a.wrapping_mul(31).wrapping_add(usize::from(b))
    });
    let (r, g, b) = COLOURS[pick % COLOURS.len()];
    let initials: String = name
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .collect::<String>()
        .to_uppercase();
    container(text(initials).size(12).color(Color::WHITE))
        .width(30)
        .height(30)
        .center_x(30)
        .center_y(30)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color::from_rgb8(r, g, b))),
            border: Border {
                radius: 15.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// The label chip: Internal, Confidential (amber), Restricted (red).
fn label_chip<'a>(look: Look, label: Label) -> Element<'a, Message> {
    let colour = match label {
        Label::Internal => look.accent,
        Label::Confidential => look.amber,
        Label::Restricted => look.red,
    };
    container(text(label.name()).size(12).color(colour))
        .padding([2, 8])
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color { a: 0.14, ..colour })),
            border: Border {
                radius: 10.0.into(),
                color: Color { a: 0.5, ..colour },
                width: 1.0,
            },
            ..container::Style::default()
        })
        .into()
}

fn share_view<'a>(h: &'a Nexus, sh: &'a ShareSheet) -> Element<'a, Message> {
    let look = h.look;
    let Some(dir) = &h.directory else {
        return Space::new().into();
    };
    let small_button =
        |label: &'a str, msg: Option<Message>, primary: bool| -> Element<'a, Message> {
            button(text(label).size(14))
                .padding([8, 16])
                .style(move |_, status| {
                    let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                    let disabled = status == button::Status::Disabled;
                    button::Style {
                        background: Some(Background::Color(if primary && !disabled {
                            Color {
                                a: if hover { 0.85 } else { 1.0 },
                                ..look.accent
                            }
                        } else {
                            Color {
                                a: if hover { 0.14 } else { 0.08 },
                                ..look.ink
                            }
                        })),
                        text_color: if disabled {
                            Color {
                                a: 0.4,
                                ..look.text
                            }
                        } else if primary {
                            look.on_accent
                        } else {
                            look.text
                        },
                        border: Border {
                            radius: 6.0.into(),
                            ..Border::default()
                        },
                        ..button::Style::default()
                    }
                })
                .on_press_maybe(msg)
                .into()
        };
    // The file, its label and department.
    let entry = Entry::of(&sh.path).ok();
    let mut head = Row::new().spacing(12).align_y(Alignment::Center);
    if let Some(e) = &entry {
        head = head.push(h.item_picture(e, 40));
    }
    head = head.push(
        column![
            text(sh.name.clone()).size(16).color(look.text),
            row![
                label_chip(look, sh.info.label),
                text(format!("{} department", sh.info.department))
                    .size(12)
                    .color(look.text_2)
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        ]
        .spacing(4),
    );
    let mut col = Column::new()
        .spacing(12)
        .push(text("Share in Messages").size(18).color(look.text))
        .push(head);

    if let Some(to) = &sh.sent {
        col = col
            .push(
                text(if to.is_empty() {
                    "Nothing was sent.".to_string()
                } else {
                    format!("Sent to {to}. It is in the conversation as a card that opens the original, not a copy.")
                })
                .size(14)
                .color(look.text_2),
            )
            .push(container(small_button("Done", Some(Message::ShareClose), true)).align_right(Length::Fill));
        return sheet_frame(look, col.into());
    }
    if sh.info.label == Label::Restricted {
        col = col
            .push(
                text(meridian_access::RESTRICTED_EXPLAINED)
                    .size(14)
                    .color(look.text_2),
            )
            .push(
                container(small_button("Close", Some(Message::ShareClose), true))
                    .align_right(Length::Fill),
            );
        return sheet_frame(look, col.into());
    }

    col = col.push(
        text_input("Search people and conversations", &sh.query)
            .on_input(Message::ShareQuery)
            .padding(9)
            .size(14),
    );
    let row_for = |c: &'a meridian_access::Conversation| -> Element<'a, Message> {
        let decision = meridian_access::for_conversation(&sh.info, c, dir);
        let chosen = sh.chosen.get(&c.id);
        let denied = !decision.allowed();
        let name_colour = if denied {
            Color {
                a: 0.45,
                ..look.text
            }
        } else {
            look.text
        };
        let mut info = Column::new()
            .spacing(2)
            .push(text(c.name.clone()).size(14).color(name_colour))
            .push(text(dir.detail(c)).size(12).color(Color {
                a: if denied { 0.5 } else { 1.0 },
                ..look.text_2
            }));
        if let Decision::Denied { reason, exception } = &decision {
            info = info.push(text(reason.clone()).size(12).color(look.amber));
            if *exception {
                if sh.asked.contains(&c.id) {
                    info = info.push(
                        text("Exception asked of the file's owner")
                            .size(12)
                            .color(look.text_2),
                    );
                } else {
                    info = info.push(
                        button(text("Ask for exception").size(12).color(look.accent))
                            .padding(0)
                            .style(|_, _| button::Style::default())
                            .on_press(Message::ShareAsk(c.id.clone())),
                    );
                }
            }
        }
        // A filled circle when chosen, an empty ring otherwise.
        let tick: Element<'a, Message> = container(Space::new())
            .width(18)
            .height(18)
            .style(move |_: &Theme| container::Style {
                background: chosen.is_some().then_some(Background::Color(look.accent)),
                border: Border {
                    radius: 9.0.into(),
                    color: if denied {
                        Color {
                            a: 0.25,
                            ..look.text
                        }
                    } else {
                        look.text_2
                    },
                    width: if chosen.is_some() { 0.0 } else { 1.5 },
                },
                ..container::Style::default()
            })
            .into();
        let mut line = Row::new()
            .spacing(10)
            .align_y(Alignment::Center)
            .push(tick)
            .push(avatar(&c.name, &c.id))
            .push(info.width(Length::Fill));
        // Someone without access: View only or Can edit, this file only.
        if let Some(Some(grant)) = chosen {
            for g in [Grant::ViewOnly, Grant::CanEdit] {
                line = line.push(
                    plain_button(look, text(g.name()).size(12).into(), *grant == g)
                        .padding([4, 8])
                        .on_press(Message::ShareGrant(c.id.clone(), g)),
                );
            }
        }
        let mut b = button(line)
            .padding([6, 8])
            .width(Length::Fill)
            .style(move |_, status| button::Style {
                background: matches!(status, button::Status::Hovered).then_some(Background::Color(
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
            });
        if !denied {
            b = b.on_press(Message::ShareToggle(c.id.clone()));
        }
        b.into()
    };
    let heading = |t: &'a str| -> Element<'a, Message> {
        container(text(t).size(12).color(look.text_2))
            .padding(iced::Padding {
                top: 6.0,
                ..iced::Padding::ZERO
            })
            .into()
    };
    let mut list = Column::new().spacing(2);
    if sh.query.trim().is_empty() {
        if let Some(c) = dir.conversation(&dir.current) {
            list = list.push(heading("Current conversation")).push(row_for(c));
        }
        list = list.push(heading("Recent"));
        for id in dir.recent.iter().filter(|id| **id != dir.current) {
            if let Some(c) = dir.conversation(id) {
                list = list.push(row_for(c));
            }
        }
    } else {
        let found = dir.search(&sh.query);
        if found.is_empty() {
            list = list.push(text("No one found.").size(13).color(look.text_2));
        }
        for c in found {
            list = list.push(row_for(c));
        }
    }
    let count = sh.chosen.len();
    col = col
        .push(
            scrollable(container(list).padding(iced::Padding {
                right: 14.0,
                ..iced::Padding::ZERO
            }))
            .height(Length::Fixed(300.0)),
        )
        .push(
            container(
                row![
                    small_button("Cancel", Some(Message::ShareClose), false),
                    small_button(
                        if count > 1 { "Send to all" } else { "Send" },
                        (count > 0).then_some(Message::ShareSend),
                        true
                    ),
                ]
                .spacing(8),
            )
            .align_right(Length::Fill),
        );
    sheet_frame(look, col.into())
}

/// "Connect a drive": address, user name, password and Remember.
fn connect_view<'a>(h: &'a Nexus, f: &'a ConnectForm) -> Element<'a, Message> {
    let look = h.look;
    let field = |label: &'a str, input: Element<'a, Message>| -> Element<'a, Message> {
        column![text(label).size(12).color(look.text_2), input]
            .spacing(4)
            .into()
    };
    let mut address = text_input(
        "\\\\nas\\photos, smb://nas/photos or nas:/export",
        &f.address,
    )
    .padding(9)
    .size(14);
    let mut user = text_input("Leave empty for a guest share", &f.user)
        .padding(9)
        .size(14);
    let mut password = text_input("", &f.password).secure(true).padding(9).size(14);
    if !f.busy {
        address = address
            .on_input(Message::ConnectAddress)
            .on_submit(Message::ConnectGo);
        user = user
            .on_input(Message::ConnectUser)
            .on_submit(Message::ConnectGo);
        password = password
            .on_input(Message::ConnectPassword)
            .on_submit(Message::ConnectGo);
    }
    let remember = button(
        row![
            container(Space::new())
                .width(16)
                .height(16)
                .style(move |_: &Theme| container::Style {
                    background: f.remember.then_some(Background::Color(look.accent)),
                    border: Border {
                        radius: 4.0.into(),
                        color: look.text_2,
                        width: if f.remember { 0.0 } else { 1.5 },
                    },
                    ..container::Style::default()
                }),
            text("Remember the password (kept where only you can read it)").size(13)
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(0)
    .style(move |_, _| button::Style {
        text_color: look.text,
        ..button::Style::default()
    })
    .on_press(Message::ConnectRemember);
    let mut col = Column::new()
        .spacing(12)
        .push(text("Connect a drive").size(18).color(look.text))
        .push(
            text("A network drive (NAS) shared the Windows way (SMB) or with NFS.")
                .size(13)
                .color(look.text_2),
        )
        .push(field("Address", address.into()))
        .push(field("User name", user.into()))
        .push(field("Password", password.into()))
        .push(remember);
    if let Some(p) = &f.problem {
        col = col.push(text(p.clone()).size(13).color(look.red));
    }
    let go = button(text(if f.busy { "Connecting…" } else { "Connect" }).size(14))
        .padding([8, 16])
        .style(move |_, status| button::Style {
            background: Some(Background::Color(Color {
                a: if matches!(status, button::Status::Hovered) {
                    0.85
                } else {
                    1.0
                },
                ..look.accent
            })),
            text_color: look.on_accent,
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press_maybe((!f.busy && !f.address.trim().is_empty()).then_some(Message::ConnectGo));
    let cancel = plain_button(look, text("Cancel").size(14).into(), false)
        .padding([8, 16])
        .on_press(Message::Cancel);
    col = col.push(container(row![cancel, go].spacing(8)).align_right(Length::Fill));
    sheet_frame(look, col.into())
}

fn sheet_frame<'a>(look: Look, content: Element<'a, Message>) -> Element<'a, Message> {
    let card = container(content)
        .padding(20)
        .width(Length::Fixed(520.0))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            border: Border {
                radius: look.radius.into(),
                color: look.line,
                width: 1.0,
            },
            ..container::Style::default()
        });
    container(card)
        .center(Length::Fill)
        .style(|_: &Theme| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.35))),
            ..container::Style::default()
        })
        .into()
}

/// The Open or Save window's bottom bar.
fn chooser_bar<'a>(h: &'a Nexus, r: &'a chooser::Request) -> Element<'a, Message> {
    let look = h.look;
    let primary = |label: &'a str, msg: Option<Message>| -> Element<'a, Message> {
        button(text(label).size(14))
            .padding([8, 18])
            .style(move |_, status| {
                let disabled = status == button::Status::Disabled;
                button::Style {
                    background: Some(Background::Color(if disabled {
                        Color { a: 0.1, ..look.ink }
                    } else {
                        Color {
                            a: if matches!(status, button::Status::Hovered) {
                                0.85
                            } else {
                                1.0
                            },
                            ..look.accent
                        }
                    })),
                    text_color: if disabled {
                        Color {
                            a: 0.4,
                            ..look.text
                        }
                    } else {
                        look.on_accent
                    },
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .on_press_maybe(msg)
            .into()
    };
    let cancel: Element<'a, Message> = plain_button(look, text("Cancel").size(14).into(), false)
        .padding([8, 16])
        .on_press(Message::ChooseCancel)
        .into();
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    match &r.mode {
        chooser::Mode::Open { folders, .. } => {
            let ready = if *folders {
                h.current_dir().is_some()
            } else {
                h.selected.iter().any(|p| !p.is_dir())
            };
            items.push(
                text(if *folders {
                    "Choose a folder, or open one and choose it."
                } else {
                    "Choose a file, then Open (or double-click it)."
                })
                .size(13)
                .color(look.text_2)
                .width(Length::Fill)
                .into(),
            );
            items.push(cancel);
            items.push(primary(
                if *folders { "Choose" } else { "Open" },
                ready.then_some(Message::ChooseDone),
            ));
        }
        chooser::Mode::Save { .. } => {
            items.push(text("Name").size(13).color(look.text_2).into());
            items.push(
                text_input("File name", &h.save_name)
                    .on_input(Message::SaveName)
                    .on_submit(Message::ChooseDone)
                    .padding(8)
                    .size(14)
                    .width(Length::Fill)
                    .into(),
            );
            items.push(cancel);
            let ready = h.current_dir().is_some() && !h.save_name.trim().is_empty();
            items.push(primary("Save", ready.then_some(Message::ChooseDone)));
        }
    }
    if h.rtl {
        items.reverse();
    }
    container(
        Row::with_children(items)
            .spacing(10)
            .align_y(Alignment::Center),
    )
    .padding([10, 14])
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface)),
        border: Border {
            color: look.line,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}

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
