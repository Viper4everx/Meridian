//! The desktops, offered to the top bar over D-Bus.
//!
//! Session bus name `org.meridian.Compositor`, object `/org/meridian/Desktops`,
//! interface `org.meridian.Desktops1`:
//!
//! * `Current` and `Count` properties (desktops are numbered from 1);
//! * `Switch(desktop)` method, used when a pill is clicked;
//! * `Changed(current, count)` signal, sent whenever either changes;
//! * `WindowArrived(desktop)` signal, so that desktop's pill can pulse.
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
}

/// The compositor's side: send updates, remember what was last sent.
#[derive(Debug, Default)]
pub struct DesktopsBus {
    updates: Option<mpsc::UnboundedSender<Update>>,
    last: Option<(u8, u8)>,
    last_menu: Option<(bool, bool)>,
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
}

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
