//! The desktops, offered to the top bar over D-Bus.
//!
//! Session bus name `org.meridian.Compositor`, object `/org/meridian/Desktops`,
//! interface `org.meridian.Desktops1`:
//!
//! * `Current` and `Count` properties (desktops are numbered from 1);
//! * `Switch(desktop)` method, used when a pill is clicked;
//! * `Changed(current, count)` signal, sent whenever either changes;
//! * `WindowArrived(desktop)` signal, so that desktop's pill can pulse;
//! * `DragFiles(paths, transfer_key)`: Nexus drags files out to other apps
//!   (D64); the compositor runs the drag.
//!
//! Like the sleep watch, the D-Bus side runs on its own thread. It talks to
//! the compositor through two mailboxes: requests come in through a calloop
//! channel (read by the main loop), updates go out through a tokio channel.

use std::sync::{Arc, Mutex};

use smithay::reexports::calloop::{channel, LoopHandle};
use tokio::sync::mpsc;
use tracing::{info, warn};
use zbus::object_server::SignalEmitter;

use crate::state::Meridian;

pub const BUS_NAME: &str = "org.meridian.Compositor";
pub const PATH: &str = "/org/meridian/Desktops";

/// What the compositor tells the bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    Changed {
        current: u8,
        count: u8,
    },
    WindowArrived {
        desktop: u8,
    },
    /// For the desktop menu: is the desktop shown, are there windows.
    DesktopMenu {
        shown: bool,
        has_windows: bool,
    },
    /// The clipboard history, newest first: (text, source app).
    Clipboard(Vec<(String, String)>),
    /// The window switcher's list for the current desktop, and how many
    /// listed windows each desktop holds.
    Windows(Vec<WindowInfo>, Vec<u8>),
    /// Super+M: the switcher on this screen (the one with the pointer)
    /// should open (D96: there is one switcher per screen).
    OpenSwitcher(String),
    /// The next/previous window shortcut: the switcher on this screen
    /// brings that window forward and shows its label (+1 next, -1
    /// previous).
    CycleByKeyboard(i32, String),
    /// A screen was plugged in or out: the top bar and the switcher start
    /// or stop one copy per screen (D96).
    ScreensChanged,
}

/// One window as the switcher shows it: (id, title, app, focused,
/// minimized, maximized).
pub type WindowInfo = (u64, String, String, bool, bool, bool);

/// The compositor's side: send updates, remember what was last sent.
#[derive(Debug, Default)]
pub struct DesktopsBus {
    updates: Option<mpsc::UnboundedSender<Update>>,
    last: Option<(u8, u8)>,
    last_menu: Option<(bool, bool)>,
    last_windows: Option<(Vec<WindowInfo>, Vec<u8>)>,
}

impl DesktopsBus {
    /// Sends the desktop state if it changed since last time. Cheap; called
    /// after every layout change.
    pub fn publish(&mut self, current: u8, count: u8) {
        if self.last == Some((current, count)) {
            return;
        }
        self.last = Some((current, count));
        self.send(Update::Changed { current, count });
    }

    /// Sends the desktop menu's state if it changed.
    pub fn publish_menu(&mut self, shown: bool, has_windows: bool) {
        if self.last_menu == Some((shown, has_windows)) {
            return;
        }
        self.last_menu = Some((shown, has_windows));
        self.send(Update::DesktopMenu { shown, has_windows });
    }

    /// Sends the switcher's list if it changed (called often: after every
    /// layout change and every commit, so new titles show up).
    pub fn publish_windows(&mut self, windows: Vec<WindowInfo>, counts: Vec<u8>) {
        let now = Some((windows, counts));
        if self.last_windows == now {
            return;
        }
        self.last_windows.clone_from(&now);
        if let Some((windows, counts)) = now {
            self.send(Update::Windows(windows, counts));
        }
    }

    pub fn send(&self, update: Update) {
        if let Some(updates) = &self.updates {
            let _ = updates.send(update);
        }
    }
}

/// The values the D-Bus object answers with.
#[derive(Debug, Clone, Default)]
struct Shared {
    current: u8,
    count: u8,
    shown: bool,
    has_windows: bool,
    clipboard: Vec<(String, String)>,
    windows: Vec<WindowInfo>,
    counts: Vec<u8>,
}

/// What the bar and drawer ask the compositor to do.
#[derive(Debug, Clone)]
pub enum Request {
    Switch(u8),
    /// Start an app; desktop 0 = the current one.
    Launch(Vec<String>, u8),
    Lock,
    ShowApps,
    /// "cut", "copy" or "paste" for the last window used.
    Edit(String),
    ToggleShowDesktop,
    Arrange,
    SendWindow(u64, u8),
    Recopy(u32),
    /// Search's answer to a sum (D96): Meridian offers it as the clipboard.
    CopyText(String),
    Activate(u64),
    CloseWindow(u64),
    ToggleMaximize(u64),
    Cycle(i32),
    /// The Shortcuts app records a combination (true) or is done (false).
    PauseShortcuts(bool),
    /// The settings service changed a shortcut setting.
    ReloadShortcuts,
    /// Appearance Studio changed the look (Milestone 10).
    Restyle,
    /// The screenshot tool wants the screen under the pointer.
    Capture(CaptureReply),
    /// The screenshot tool saved a picture (path, what was taken).
    ScreenshotTaken(String, String),
    /// Settings changed something the compositor follows (Milestone 14).
    ReloadSettings,
    /// The system's language or keyboard layouts changed.
    Language(crate::language::Language),
    /// Remote help's phase changed (the frame around the screen).
    RemotePhase(Option<meridian_remote::Phase>),
    /// Nexus drags files out (paths, the document portal's key).
    DragFiles(Vec<String>, String),
    /// Screen sharing (D68): start sharing a screen or window.
    StartCast(crate::cast::Target, bool, Shareable<crate::cast::Reply>),
    StopCast(u32),
    /// The media panel's film (D105): where it shows, in the panel's
    /// points (x, y, width, height; full screen: the whole screen), or
    /// nowhere.
    VideoArea(i32, i32, i32, i32, bool),
    HideVideo,
    /// The film in the screen's corner, without the panel (step 7).
    VideoPip,
    /// The screens, for the "what to share" window.
    Screens(Shareable<tokio::sync::oneshot::Sender<Vec<(String, u32, u32)>>>),
}

/// A one-time answer channel inside a `Request` (which must be copyable).
pub type Shareable<T> = Arc<Mutex<Option<T>>>;

/// Where the main loop sends the captured screen. Shared, so `Request` can
/// still be copied; only the first answer is sent.
pub type CaptureReply =
    Arc<Mutex<Option<tokio::sync::oneshot::Sender<Result<crate::screenshot::Captured, String>>>>>;

struct Desktops {
    shared: Arc<Mutex<Shared>>,
    requests: channel::Sender<Request>,
}

impl Desktops {
    fn ask(&self, request: Request) -> zbus::fdo::Result<()> {
        self.requests
            .send(request)
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }
}

#[zbus::interface(name = "org.meridian.Desktops1")]
impl Desktops {
    #[zbus(property)]
    fn current(&self) -> u8 {
        self.shared.lock().map(|s| s.current).unwrap_or(1)
    }

    #[zbus(property)]
    fn count(&self) -> u8 {
        self.shared.lock().map(|s| s.count).unwrap_or(1)
    }

    /// Shows desktop `desktop` (1 = the first).
    fn switch(&self, desktop: u8) -> zbus::fdo::Result<()> {
        let count = self.shared.lock().map(|s| s.count).unwrap_or(1);
        if !(1..=count).contains(&desktop) {
            return Err(zbus::fdo::Error::InvalidArgs(format!(
                "there is no desktop {desktop}"
            )));
        }
        self.requests
            .send(Request::Switch(desktop))
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Starts an app (`argv`: program and arguments) on `desktop`, or on the
    /// current desktop when 0.
    fn launch(&self, argv: Vec<String>, desktop: u8) -> zbus::fdo::Result<()> {
        if argv.is_empty() {
            return Err(zbus::fdo::Error::InvalidArgs("nothing to start".into()));
        }
        self.requests
            .send(Request::Launch(argv, desktop))
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Locks the screen, as Super+L does.
    fn lock(&self) -> zbus::fdo::Result<()> {
        self.ask(Request::Lock)
    }

    /// Opens the All apps drawer (desktop menu: Show Apps).
    fn show_apps(&self) -> zbus::fdo::Result<()> {
        self.ask(Request::ShowApps)
    }

    /// Cut, copy or paste in the window used before the menu opened.
    fn edit(&self, action: String) -> zbus::fdo::Result<()> {
        if !matches!(action.as_str(), "cut" | "copy" | "paste") {
            return Err(zbus::fdo::Error::InvalidArgs(format!(
                "unknown action {action}"
            )));
        }
        self.ask(Request::Edit(action))
    }

    /// Show desktop / Show windows.
    fn toggle_show_desktop(&self) -> zbus::fdo::Result<()> {
        self.ask(Request::ToggleShowDesktop)
    }

    /// Arrange windows.
    fn arrange_windows(&self) -> zbus::fdo::Result<()> {
        self.ask(Request::Arrange)
    }

    /// Moves a window (its id from the Send to desktop menu) to a desktop.
    fn send_window(&self, window: u64, desktop: u8) -> zbus::fdo::Result<()> {
        self.ask(Request::SendWindow(window, desktop))
    }

    /// The clipboard history, newest first: (text, source app).
    fn clipboard_history(&self) -> Vec<(String, String)> {
        self.shared
            .lock()
            .map(|s| s.clipboard.clone())
            .unwrap_or_default()
    }

    /// Copies a history item again.
    fn recopy(&self, index: u32) -> zbus::fdo::Result<()> {
        self.ask(Request::Recopy(index))
    }

    /// Puts text on the clipboard (and in its history), offered by
    /// Meridian itself, so it stays there after the panel that copied it
    /// closes (Search's answers, D96).
    fn copy_text(&self, text: String) -> zbus::fdo::Result<()> {
        self.ask(Request::CopyText(text))
    }

    /// The desktop is shown (the menu then offers "Show windows").
    #[zbus(property)]
    fn desktop_shown(&self) -> bool {
        self.shared.lock().map(|s| s.shown).unwrap_or(false)
    }

    /// The current desktop has windows (Cut, Copy and Paste are possible).
    #[zbus(property)]
    fn has_windows(&self) -> bool {
        self.shared.lock().map(|s| s.has_windows).unwrap_or(false)
    }

    /// The window switcher's list for the current desktop, in the order the
    /// windows were opened, dialogs left out: (id, title, app, focused,
    /// minimized, maximized).
    fn windows(&self) -> Vec<WindowInfo> {
        self.shared
            .lock()
            .map(|s| s.windows.clone())
            .unwrap_or_default()
    }

    /// How many listed windows each desktop holds (index 0 = desktop 1).
    fn window_counts(&self) -> Vec<u8> {
        self.shared
            .lock()
            .map(|s| s.counts.clone())
            .unwrap_or_default()
    }

    /// Brings a window to the front with focus (restoring it if minimized).
    fn activate(&self, window: u64) -> zbus::fdo::Result<()> {
        self.ask(Request::Activate(window))
    }

    /// Asks a window's app to close it.
    fn close_window(&self, window: u64) -> zbus::fdo::Result<()> {
        self.ask(Request::CloseWindow(window))
    }

    /// Maximize, or Restore size when maximized.
    fn toggle_maximize(&self, window: u64) -> zbus::fdo::Result<()> {
        self.ask(Request::ToggleMaximize(window))
    }

    /// Scrolling over the switcher: the next (step > 0) or previous window
    /// to the front.
    fn cycle(&self, step: i32) -> zbus::fdo::Result<()> {
        self.ask(Request::Cycle(step))
    }

    /// While the Shortcuts app records a combination, system shortcuts are
    /// off (at most 12 seconds; `false` turns them back on at once).
    fn pause_shortcuts(&self, on: bool) -> zbus::fdo::Result<()> {
        self.ask(Request::PauseShortcuts(on))
    }

    /// For the screenshot tool: freezes the screen under the pointer.
    /// Answers the pixel file (RGBA), its width and height in pixels, the
    /// screen's scale, and the windows on it (x, y, width, height in
    /// points, front first).
    async fn capture(
        &self,
    ) -> zbus::fdo::Result<(String, u32, u32, f64, Vec<(i32, i32, i32, i32)>)> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.ask(Request::Capture(Arc::new(Mutex::new(Some(sender)))))?;
        let captured = receiver
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
            .map_err(zbus::fdo::Error::Failed)?;
        Ok((
            captured.file,
            captured.width,
            captured.height,
            captured.scale,
            captured.windows,
        ))
    }

    /// The screenshot tool saved `path` ("area", "window" or "full
    /// screen"): it goes on the clipboard and into the audit log.
    fn screenshot_taken(&self, path: String, area: String) -> zbus::fdo::Result<()> {
        self.ask(Request::ScreenshotTaken(path, area))
    }

    /// Screen sharing (D68), for the portal only: shares `kind` ("screen"
    /// or "window") `target` (a screen's name or a window's number), with
    /// the pointer drawn in or not. Answers the PipeWire stream's number,
    /// the picture's width and height, and the cast's number for
    /// `StopCast`.
    async fn start_cast(
        &self,
        kind: String,
        target: String,
        pointer: bool,
    ) -> zbus::fdo::Result<(u32, u32, u32)> {
        let target = match kind.as_str() {
            "screen" => crate::cast::Target::Screen(target),
            "window" => crate::cast::Target::Window(
                target
                    .parse()
                    .map_err(|_| zbus::fdo::Error::InvalidArgs("not a window".into()))?,
            ),
            _ => return Err(zbus::fdo::Error::InvalidArgs("screen or window".into())),
        };
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.ask(Request::StartCast(
            target,
            pointer,
            Arc::new(Mutex::new(Some(sender))),
        ))?;
        receiver
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
            .map_err(zbus::fdo::Error::Failed)
    }

    /// Stops sharing; `node` is the stream number `StartCast` answered.
    fn stop_cast(&self, node: u32) -> zbus::fdo::Result<()> {
        self.ask(Request::StopCast(node))
    }

    /// The screens: name, width and height in points.
    async fn screens(&self) -> zbus::fdo::Result<Vec<(String, u32, u32)>> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.ask(Request::Screens(Arc::new(Mutex::new(Some(sender)))))?;
        receiver
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    /// Nexus drags these files out to another app, while the mouse button
    /// is held down in it (D64). `transfer_key` is the document portal's
    /// key for apps in a sandbox, or empty.
    fn drag_files(&self, paths: Vec<String>, transfer_key: String) -> zbus::fdo::Result<()> {
        self.ask(Request::DragFiles(paths, transfer_key))
    }

    /// The media panel shows its film here (D105): a box in the panel's
    /// own points, or (`full_screen`) the whole screen the panel is on.
    fn video_area(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        full_screen: bool,
    ) -> zbus::fdo::Result<()> {
        self.ask(Request::VideoArea(x, y, width, height, full_screen))
    }

    /// The media panel closed (or shows no film): the film is not drawn.
    fn hide_video(&self) -> zbus::fdo::Result<()> {
        self.ask(Request::HideVideo)
    }

    /// Picture-in-picture: the film in the corner of the screen, without
    /// the panel; a click on it opens the panel again.
    fn video_pip(&self) -> zbus::fdo::Result<()> {
        self.ask(Request::VideoPip)
    }

    #[zbus(signal)]
    async fn windows_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    /// Super+M, for the switcher on `screen`.
    #[zbus(signal)]
    async fn open_switcher(emitter: &SignalEmitter<'_>, screen: &str) -> zbus::Result<()>;

    /// The next/previous window shortcut was pressed (+1 or -1), for the
    /// switcher on `screen`.
    #[zbus(signal)]
    async fn cycle_by_keyboard(
        emitter: &SignalEmitter<'_>,
        step: i32,
        screen: &str,
    ) -> zbus::Result<()>;

    /// A screen was plugged in or out (D96); `Screens` lists them.
    #[zbus(signal)]
    async fn screens_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>, current: u8, count: u8) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn window_arrived(emitter: &SignalEmitter<'_>, desktop: u8) -> zbus::Result<()>;
}

/// Starts the service. Called once, for a signed-in session.
pub fn start(handle: &LoopHandle<'static, Meridian>, state: &mut Meridian) {
    let (requests, incoming) = channel::channel::<Request>();
    let inserted = handle.insert_source(incoming, |event, _, state| {
        if let channel::Event::Msg(request) = event {
            match request {
                Request::Switch(desktop) => state.switch_to_desktop(desktop),
                Request::Launch(argv, desktop) => state.launch(&argv, desktop),
                Request::Lock => state.start_lock(),
                Request::ShowApps => state.open_all_apps(),
                Request::Edit(action) => state.edit_last_window(&action),
                Request::ToggleShowDesktop => state.toggle_show_desktop(),
                Request::Arrange => state.arrange_windows(),
                Request::SendWindow(window, desktop) => state.send_window(window, desktop),
                Request::Recopy(index) => state.recopy(index as usize),
                Request::CopyText(text) => state.copy_text(text),
                Request::Activate(window) => state.activate_window(window),
                Request::CloseWindow(window) => {
                    state.close_window(meridian_wm::WindowId::from_raw(window));
                }
                Request::ToggleMaximize(window) => state.toggle_maximize_window(window),
                Request::Cycle(step) => state.cycle_windows(step),
                Request::PauseShortcuts(on) => state.pause_shortcuts(on),
                Request::ReloadShortcuts => state.reload_shortcuts(),
                Request::Restyle => state.restyle(),
                Request::Capture(reply) => {
                    let captured = state.capture_screen();
                    if let Some(sender) = reply.lock().ok().and_then(|mut r| r.take()) {
                        let _ = sender.send(captured);
                    }
                }
                Request::ScreenshotTaken(path, area) => state.screenshot_taken(&path, &area),
                Request::ReloadSettings => state.reload_settings(),
                Request::Language(language) => state.apply_language(language),
                Request::DragFiles(paths, key) => state.start_file_drag(paths, key),
                Request::StartCast(target, pointer, reply) => {
                    if let Some(reply) = reply.lock().ok().and_then(|mut r| r.take()) {
                        state.start_cast(target, pointer, reply);
                    }
                }
                Request::StopCast(id) => state.stop_cast(id),
                Request::VideoArea(x, y, w, h, full) => state.set_video_area(x, y, w, h, full),
                Request::HideVideo => state.set_video_hidden(),
                Request::VideoPip => state.set_video_pip(),
                Request::Screens(reply) => {
                    if let Some(sender) = reply.lock().ok().and_then(|mut r| r.take()) {
                        let _ = sender.send(state.cast_screens());
                    }
                }
                Request::RemotePhase(phase) => {
                    if state.remote_frame.phase != phase {
                        state.remote_frame.phase = phase;
                        state.queue_redraw();
                    }
                }
            }
        }
    });
    if let Err(err) = inserted {
        warn!("desktops service disabled: {err}");
        return;
    }
    let (updates, mut outgoing) = mpsc::unbounded_channel::<Update>();
    let shared = Arc::new(Mutex::new(Shared {
        current: state.layout.current_desktop(),
        count: state.layout.desktop_count(),
        ..Shared::default()
    }));
    state.desktops_bus.updates = Some(updates);
    state.desktops_bus.last = Some((state.layout.current_desktop(), state.layout.desktop_count()));

    let started = std::thread::Builder::new()
        .name("desktops-bus".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(err) => return warn!("desktops service: {err}"),
            };
            let result: zbus::Result<()> = runtime.block_on(async move {
                let requests_for_settings = requests.clone();
                // Remote help (system bus): the frame around the screen.
                tokio::spawn(watch_remote_help(requests.clone()));
                // Language and keyboard changes (system bus).
                tokio::spawn(crate::language::watch(requests.clone()));
                let object = Desktops {
                    shared: Arc::clone(&shared),
                    requests,
                };
                let connection = zbus::connection::Builder::session()?
                    .name(BUS_NAME)?
                    .serve_at(PATH, object)?
                    .build()
                    .await?;
                info!("desktops service ready");
                // Shortcut settings changed (the Shortcuts app saved
                // something): rebuild the table.
                tokio::spawn(watch_settings(connection.clone(), requests_for_settings));
                let iface = connection
                    .object_server()
                    .interface::<_, Desktops>(PATH)
                    .await?;
                while let Some(update) = outgoing.recv().await {
                    let emitter = iface.signal_emitter();
                    match update {
                        Update::Changed { current, count } => {
                            if let Ok(mut s) = shared.lock() {
                                s.current = current;
                                s.count = count;
                            }
                            Desktops::changed(emitter, current, count).await?;
                            let iface = iface.get().await;
                            iface.current_changed(emitter).await?;
                            iface.count_changed(emitter).await?;
                        }
                        Update::WindowArrived { desktop } => {
                            Desktops::window_arrived(emitter, desktop).await?;
                        }
                        Update::DesktopMenu { shown, has_windows } => {
                            if let Ok(mut s) = shared.lock() {
                                s.shown = shown;
                                s.has_windows = has_windows;
                            }
                        }
                        Update::Clipboard(items) => {
                            if let Ok(mut s) = shared.lock() {
                                s.clipboard = items;
                            }
                        }
                        Update::Windows(windows, counts) => {
                            if let Ok(mut s) = shared.lock() {
                                s.windows = windows;
                                s.counts = counts;
                            }
                            Desktops::windows_changed(emitter).await?;
                        }
                        Update::OpenSwitcher(screen) => {
                            Desktops::open_switcher(emitter, &screen).await?;
                        }
                        Update::CycleByKeyboard(step, screen) => {
                            Desktops::cycle_by_keyboard(emitter, step, &screen).await?;
                        }
                        Update::ScreensChanged => {
                            Desktops::screens_changed(emitter).await?;
                        }
                    }
                }
                Ok(())
            });
            if let Err(err) = result {
                warn!("desktops service stopped: {err}");
            }
        });
    if let Err(err) = started {
        warn!("desktops service: {err}");
    }
}

/// Follows the remote help service on the system bus and passes its phase
/// on, so the frame around the screen matches it (Milestone 13). Keeps
/// trying if the service isn't there yet.
async fn watch_remote_help(requests: channel::Sender<Request>) {
    use futures_util::StreamExt;
    let phase_of = |text: &str| {
        serde_json::from_str::<meridian_remote::Status>(text)
            .ok()
            .map(|s| s.phase)
    };
    loop {
        let result: zbus::Result<()> = async {
            let conn = zbus::Connection::system().await?;
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface("org.meridian.RemoteHelp1")?
                .member("Changed")?
                .build();
            let mut signals = zbus::MessageStream::for_match_rule(rule, &conn, Some(16)).await?;
            // Where it stands now.
            let reply = conn
                .call_method(
                    Some("org.meridian.Daemon"),
                    "/org/meridian/RemoteHelp",
                    Some("org.meridian.RemoteHelp1"),
                    "Status",
                    &(),
                )
                .await?;
            let text: String = reply.body().deserialize()?;
            let _ = requests.send(Request::RemotePhase(phase_of(&text)));
            while let Some(Ok(message)) = signals.next().await {
                if let Ok(text) = message.body().deserialize::<String>() {
                    let _ = requests.send(Request::RemotePhase(phase_of(&text)));
                }
            }
            Ok(())
        }
        .await;
        if let Err(err) = result {
            tracing::debug!("remote help not reachable yet: {err}");
        }
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    }
}

/// Listens for the settings service's `Changed(section, key)` signal and
/// asks for the shortcut table to be rebuilt when a shortcut section changed.
async fn watch_settings(connection: zbus::Connection, requests: channel::Sender<Request>) {
    use futures_util::StreamExt;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.meridian.Settings1")
        .and_then(|b| b.member("Changed"))
        .map(|b| b.build());
    let Ok(rule) = rule else { return };
    let Ok(mut signals) = zbus::MessageStream::for_match_rule(rule, &connection, Some(16)).await
    else {
        return warn!("shortcuts will not reload after changes");
    };
    while let Some(Ok(message)) = signals.next().await {
        let Ok((section, _key)) = message.body().deserialize::<(String, String)>() else {
            continue;
        };
        if crate::shortcuts::SECTIONS.contains(&section.as_str()) {
            let _ = requests.send(Request::ReloadShortcuts);
        }
        if section == "appearance" {
            let _ = requests.send(Request::Restyle);
        }
        if ["desktops", "security", "display", "power", "touchpad"].contains(&section.as_str()) {
            let _ = requests.send(Request::ReloadSettings);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_are_sent() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut bus = DesktopsBus {
            updates: Some(tx),
            ..DesktopsBus::default()
        };
        bus.publish(1, 3);
        bus.publish(1, 3);
        bus.publish(2, 3);
        assert_eq!(
            rx.try_recv().ok(),
            Some(Update::Changed {
                current: 1,
                count: 3
            })
        );
        assert_eq!(
            rx.try_recv().ok(),
            Some(Update::Changed {
                current: 2,
                count: 3
            })
        );
        assert!(rx.try_recv().is_err());
    }
}
