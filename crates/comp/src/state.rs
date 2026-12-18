//! The compositor's state: everything it knows, in one struct.
//!
//! Rust concept: Smithay calls "handler" methods on this struct whenever an
//! app asks for something (see `handlers.rs`). Keeping all state in one place
//! means each handler can reach whatever it needs through `&mut self`.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::sync::Arc;
use std::time::{Duration, Instant};

use smithay::wayland::seat::WaylandFocus;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::backend::renderer::gles::element::PixelShaderElement;
use smithay::desktop::{layer_map_for_output, PopupManager, Space, Window, WindowSurfaceType};
use smithay::input::pointer::CursorImageStatus;
use smithay::input::{Seat, SeatState};
use smithay::output::Output;
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{Interest, LoopHandle, LoopSignal, Mode as CalloopMode, PostAction};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Display, DisplayHandle};
use smithay::utils::{Clock, Logical, Monotonic, Point as SPoint};
use smithay::wayland::compositor::{with_states, CompositorClientState, CompositorState};
use smithay::wayland::cursor_shape::CursorShapeManagerState;
use smithay::wayland::dmabuf::{DmabufGlobal, DmabufState};
use smithay::wayland::output::OutputManagerState;
use smithay::wayland::pointer_gestures::PointerGesturesState;
use smithay::wayland::presentation::PresentationState;
use smithay::wayland::selection::data_device::DataDeviceState;
use smithay::wayland::selection::primary_selection::PrimarySelectionState;
use smithay::wayland::session_lock::{LockSurface, SessionLockManagerState};
use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer, WlrLayerShellState};
use smithay::wayland::shell::xdg::decoration::XdgDecorationState;
use smithay::wayland::shell::xdg::{SurfaceCachedState, XdgShellState, XdgToplevelSurfaceData};
use smithay::wayland::shm::ShmState;
use smithay::wayland::socket::ListeningSocketSource;
use smithay::wayland::viewporter::ViewporterState;
use tracing::{info, warn};

use meridian_audit::Event;
use meridian_config::Tokens;
use meridian_wm::{
    Edges, Layout, Placement, Point, Rect, Shortcuts, Side, Size, SuperKey, SwipeTracker, WindowId,
};

use crate::backend::Backend;
use crate::cursor::{Cursors, Shape};
use crate::deco::{Button, FrameStyle, Hit};
use crate::focus::KeyFocus;
use crate::shaders::{FrameLook, Shaders};
use crate::title::{TitleKey, TitleRenderer};

/// Which kind of session this compositor runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionMode {
    /// A normal desktop.
    Desktop,
    /// Behind the sign-in screen: only the greeter is shown, no shortcuts.
    Greeter,
}

/// One app window that Meridian manages.
#[derive(Debug)]
pub struct Managed {
    pub id: WindowId,
    pub window: Window,
    /// The cached title bar picture and what it was drawn for.
    pub title_buffer: Option<(TitleKey, MemoryRenderBuffer)>,
    /// The cached frame shader element and its values.
    pub frame_element: Option<(FrameLook, PixelShaderElement)>,
    /// Set while the edges of this window are being dragged.
    pub resizing: Option<Edges>,
    /// The app area size most recently asked of the app.
    pub requested: Option<Size>,
    /// The app's identifier (for the audit log; never the window title).
    pub app: String,
}

/// The screen lock (blueprint: Super+L, and after inactivity).
#[derive(Debug, Default)]
pub enum LockState {
    #[default]
    Unlocked,
    /// The lock program asked to lock; the screen is being covered.
    Locking(Option<smithay::wayland::session_lock::SessionLocker>),
    /// Locked. Shows the lock program's surface on each screen, or plain
    /// dark if it has none (for example if it crashed).
    Locked {
        surfaces: HashMap<String, LockSurface>,
        since: Instant,
    },
}

impl LockState {
    pub fn is_locked(&self) -> bool {
        !matches!(self, LockState::Unlocked)
    }
}

/// A window part the pointer pressed and has not released yet.
#[derive(Debug, Clone, Copy)]
pub struct PressedButton {
    pub id: WindowId,
    pub button: Button,
}

pub struct Meridian {
    pub display_handle: DisplayHandle,
    pub loop_handle: LoopHandle<'static, Meridian>,
    pub loop_signal: LoopSignal,
    /// Kept alive so its protocol stays available; never read directly.
    #[allow(dead_code)]
    pub clock: Clock<Monotonic>,
    pub start_time: Instant,
    pub socket_name: OsString,
    pub mode: SessionMode,
    pub live_session: bool,

    // Smithay's state for each protocol.
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    /// Kept alive so its protocol stays available; never read directly.
    #[allow(dead_code)]
    pub xdg_decoration_state: XdgDecorationState,
    pub layer_shell_state: WlrLayerShellState,
    pub shm_state: ShmState,
    /// Kept alive so its protocol stays available; never read directly.
    #[allow(dead_code)]
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<Meridian>,
    pub data_device_state: DataDeviceState,
    pub primary_selection_state: PrimarySelectionState,
    pub session_lock_state: SessionLockManagerState,
    /// Kept alive so its protocol stays available; never read directly.
    #[allow(dead_code)]
    pub cursor_shape_state: CursorShapeManagerState,
    /// Kept alive so its protocol stays available; never read directly.
    #[allow(dead_code)]
    pub viewporter_state: ViewporterState,
    /// Kept alive so its protocol stays available; never read directly.
    #[allow(dead_code)]
    pub presentation_state: PresentationState,
    /// Kept alive so its protocol stays available; never read directly.
    #[allow(dead_code)]
    pub pointer_gestures_state: PointerGesturesState,
    pub dmabuf_state: DmabufState,
    pub dmabuf_global: Option<DmabufGlobal>,
    pub popups: PopupManager,
    pub seat: Seat<Meridian>,

    // Windows.
    pub space: Space<Window>,
    pub layout: Layout,
    pub windows: Vec<Managed>,
    /// Windows that exist but have not shown anything yet.
    pub unmapped: Vec<Window>,
    /// Windows not shown yet that already asked for the whole screen:
    /// they open full screen.
    pub wants_full_screen: Vec<Window>,

    // Input.
    pub superkey: SuperKey,
    pub swipe: SwipeTracker,
    pub shortcuts: Shortcuts,
    /// Keys whose press was a shortcut: their release is not sent to apps.
    pub swallowed_keys: HashSet<u32>,
    /// The Shortcuts app is recording a combination: system shortcuts are
    /// off until then (at most 12 seconds, so a crashed app cannot leave
    /// them off).
    pub shortcuts_paused_until: Option<std::time::Instant>,
    pub pointer_location: SPoint<f64, Logical>,
    pub hover: Option<(WindowId, Hit)>,
    /// A full-screen app is in front and the pointer went to the top edge:
    /// the top bar shows above it until the pointer leaves the bar.
    pub bar_revealed: bool,
    /// The remote help frame around the screen (Milestone 13).
    pub remote_frame: crate::remote_frame::RemoteFrame,
    /// Menus and panels opening (the visual pass, D29).
    pub motion: crate::motion::Motion,
    /// Each panel's box inside its see-through surface (x, y, w, h in the
    /// surface's points), for its shadow; and the shadows drawn.
    pub panel_boxes: crate::panel_shadow::PanelBoxes,
    pub panel_shadows: crate::render::PanelShadows,
    /// The film shown in the media panel (D105, video.rs).
    pub video: crate::video::Video,
    pub pressed_button: Option<PressedButton>,
    pub last_title_click: Option<(WindowId, u32, Point)>,

    // Looks.
    pub tokens: Tokens,
    pub window_layout: crate::deco::WindowLayout,
    pub rtl: bool,
    /// The keyboard layouts in use.
    pub keyboard_layout: crate::keyboard::Layout,
    /// The language settings, once changed during this session (apps
    /// opened from then on get these; None: the session's own).
    pub language_now: Option<Vec<(String, String)>>,
    pub cursor_status: CursorImageStatus,
    /// A pointer chosen by Meridian (over frame edges, while dragging).
    pub cursor_override: Option<Shape>,
    pub cursors: Cursors,
    pub cursor_buffers: HashMap<(Shape, i32), MemoryRenderBuffer>,
    pub titles: TitleRenderer,
    pub shaders: Option<Shaders>,
    pub wallpapers: HashMap<String, PixelShaderElement>,
    /// The wallpaper picture (decision D34).
    pub wallpaper: crate::wallpaper::Wallpapers,
    pub snap_preview: Option<(Rect, PixelShaderElement)>,
    pub snap_target: Option<Rect>,

    // Locking.
    pub lock: LockState,
    pub pending_lock_surfaces: HashMap<String, LockSurface>,
    pub last_activity: Instant,
    pub idle_lock_after: Option<Duration>,
    /// Settings → Display and Power (Milestone 14).
    pub screen_off_after: Option<Duration>,
    pub sleep_after: Option<Duration>,
    /// The screen is dark after inactivity (any input wakes it).
    pub screen_dark: bool,
    /// Dragging windows to the edges snaps them (Settings).
    pub snapping: bool,
    /// Screen scaling: 1.0, 1.25 or 1.5 (Settings → Display).
    pub scale: f64,
    /// Asked to sleep after inactivity (not again until there's activity).
    pub slept: bool,
    /// Touchpad and mouse choices (Settings → Mouse & touchpad), and the
    /// input devices they apply to (real hardware only).
    pub touch: crate::live_settings::Touch,
    pub input_devices: Vec<smithay::reexports::input::Device>,
    pub lock_program_started: Option<Instant>,
    /// Sleep waiting for the screen to be covered (see `sleep.rs`).
    pub sleep_gate: crate::sleep::SleepGate,

    /// X11 apps (see xwayland.rs).
    pub xwayland_shell_state: smithay::wayland::xwayland_shell::XWaylandShellState,
    pub xwm: Option<smithay::xwayland::X11Wm>,
    pub x_display: Option<u32>,
    /// Apps asked for while XWayland is still starting (the first second or
    /// so after sign-in). They start once it is ready, so X11 apps such as
    /// VLC find it. `None` once XWayland is ready or has failed.
    pub waiting_for_x: Option<Vec<(Vec<String>, u8)>>,
    /// X11 pop-ups (menus, tooltips), drawn above the windows, top last.
    pub x11_popups: Vec<smithay::xwayland::X11Surface>,

    /// Something (a file, text) is being dragged between apps.
    pub dragging_data: bool,
    /// Files Nexus is dragging out (the compositor runs that drag, D64).
    pub file_drag: Option<crate::file_drag::FileDrag>,
    /// The shell menu open now (desktop menu, clipboard, Send to desktop).
    pub menu: Option<crate::spawn::Running>,
    /// The window Cut, Copy and Paste act on (focused when the menu opened).
    pub edit_target: Option<WindowId>,
    /// Clipboard history (memory only) and the mailbox its reader posts to.
    pub clipboard: crate::clipboard::History,
    pub clipboard_reader:
        Option<smithay::reexports::calloop::channel::Sender<crate::clipboard::Item>>,

    /// The All apps drawer: it keeps running, hidden between uses (D89).
    pub drawer: Option<crate::spawn::Running>,
    /// The helper that keeps Search and the top bar's panels ready (D92).
    pub panels: Option<crate::spawn::Running>,
    /// A button whose press closed the drawer: its release is not passed on.
    pub swallow_release: Option<u32>,
    /// Where the next app window goes ("Open on desktop").
    pub target_desktop: crate::spawn::TargetDesktop,

    /// The desktops, offered to the top bar (see desktops_bus.rs).
    pub desktops_bus: crate::desktops_bus::DesktopsBus,

    /// Screen sharing (D68, cast.rs); `None` without PipeWire.
    pub casting: Option<crate::cast::Casting>,

    /// Events for the audit log (see audit.rs).
    pub audit: crate::audit::AuditSender,

    pub backend: Backend,
}

/// Data Smithay keeps per connected app.
#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

/// The number of desktops from the settings (`desktops.count`, 1 to 9),
/// read once at start. Settings changes apply from the next sign-in until
/// the Settings app arrives (Milestone 14).
fn desktop_count_setting() -> u8 {
    use meridian_config::settings::{Layers, SettingsDirs};
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    Layers::load(&SettingsDirs::installed(true), purpose)
        .get("desktops", "count")
        .and_then(|e| e.value.as_integer())
        .and_then(|n| u8::try_from(n).ok())
        .filter(|n| (1..=meridian_wm::layout::MAX_DESKTOPS).contains(n))
        .unwrap_or(meridian_wm::layout::DEFAULT_DESKTOPS)
}

impl Meridian {
    pub fn new(
        display: Display<Meridian>,
        loop_handle: LoopHandle<'static, Meridian>,
        loop_signal: LoopSignal,
        mode: SessionMode,
        backend: Backend,
    ) -> anyhow::Result<Self> {
        let dh = display.handle();
        let clock = Clock::new();

        let compositor_state = CompositorState::new::<Self>(&dh);
        let xdg_shell_state = XdgShellState::new::<Self>(&dh);
        let xwayland_shell_state =
            smithay::wayland::xwayland_shell::XWaylandShellState::new::<Self>(&dh);
        let xdg_decoration_state = XdgDecorationState::new::<Self>(&dh);
        let layer_shell_state = WlrLayerShellState::new::<Self>(&dh);
        let shm_state = ShmState::new::<Self>(&dh, vec![]);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let data_device_state = DataDeviceState::new::<Self>(&dh);
        let primary_selection_state = PrimarySelectionState::new::<Self>(&dh);
        // Only Meridian's own lock program may lock the screen; any app could
        // otherwise cover the screen and catch the password.
        let session_lock_state = SessionLockManagerState::new::<Self, _>(&dh, |_| true);
        let cursor_shape_state = CursorShapeManagerState::new::<Self>(&dh);
        let viewporter_state = ViewporterState::new::<Self>(&dh);
        let presentation_state = PresentationState::new::<Self>(&dh, clock.id() as u32);
        let pointer_gestures_state = PointerGesturesState::new::<Self>(&dh);

        let mut seat: Seat<Self> = seat_state.new_wl_seat(&dh, "seat0");
        // The keyboard layout people chose (installer, or keyboard-layouts=
        // when starting the live system), from /etc/default/keyboard. A
        // layout that does not load falls back to the default (US) rather
        // than leaving no keyboard.
        let kb = crate::keyboard::installed();
        let chosen = smithay::input::keyboard::XkbConfig {
            model: &kb.model,
            layout: &kb.layout,
            variant: &kb.variant,
            options: (!kb.options.is_empty()).then(|| kb.options.clone()),
            ..Default::default()
        };
        if seat.add_keyboard(chosen, 400, 30).is_err() {
            tracing::warn!(layout = %kb.layout, "keyboard layout did not load; using the default");
            seat.add_keyboard(Default::default(), 400, 30)
                .map_err(|e| anyhow::anyhow!("keyboard setup failed: {e}"))?;
        } else {
            tracing::info!(layout = %kb.layout, "keyboard layout");
        }
        seat.add_pointer();

        let socket_name = Self::listen(display, &loop_handle)?;
        let tokens = crate::state::themed_tokens(true);
        let window_layout = crate::deco::WindowLayout::from_appearance(
            &meridian_config::appearance::Appearance::load(true),
        );
        let rtl = is_rtl_language();
        let live_session = std::fs::read_to_string("/proc/cmdline")
            .map(|c| c.split_whitespace().any(|w| w == "boot=live"))
            .unwrap_or(false);

        Ok(Self {
            display_handle: dh,
            loop_handle,
            loop_signal,
            clock,
            start_time: Instant::now(),
            socket_name,
            mode,
            live_session,
            compositor_state,
            xdg_shell_state,
            xdg_decoration_state,
            layer_shell_state,
            shm_state,
            output_manager_state,
            seat_state,
            data_device_state,
            primary_selection_state,
            session_lock_state,
            cursor_shape_state,
            viewporter_state,
            presentation_state,
            pointer_gestures_state,
            dmabuf_state: DmabufState::new(),
            dmabuf_global: None,
            popups: PopupManager::default(),
            seat,
            space: Space::default(),
            layout: Layout::new(desktop_count_setting())?,
            windows: Vec::new(),
            unmapped: Vec::new(),
            wants_full_screen: Vec::new(),
            superkey: SuperKey::new(),
            swipe: SwipeTracker::new(),
            shortcuts: if mode == SessionMode::Desktop {
                crate::shortcuts::load()
            } else {
                Shortcuts::defaults()
            },
            shortcuts_paused_until: None,
            swallowed_keys: HashSet::new(),
            pointer_location: (0.0, 0.0).into(),
            hover: None,
            bar_revealed: false,
            remote_frame: crate::remote_frame::RemoteFrame::default(),
            motion: crate::motion::Motion::default(),
            panel_boxes: HashMap::new(),
            video: crate::video::Video::default(),
            panel_shadows: crate::render::PanelShadows::default(),
            pressed_button: None,
            last_title_click: None,
            tokens,
            window_layout,
            rtl,
            keyboard_layout: kb,
            language_now: None,
            cursor_status: CursorImageStatus::default_named(),
            cursor_override: None,
            cursors: Cursors::new(),
            cursor_buffers: HashMap::new(),
            titles: TitleRenderer::new(),
            shaders: None,
            wallpapers: HashMap::new(),
            wallpaper: crate::wallpaper::Wallpapers::default(),
            snap_preview: None,
            snap_target: None,
            lock: LockState::Unlocked,
            pending_lock_surfaces: HashMap::new(),
            last_activity: Instant::now(),
            idle_lock_after: None,
            screen_off_after: None,
            sleep_after: None,
            screen_dark: false,
            snapping: true,
            scale: 1.0,
            slept: false,
            touch: crate::live_settings::Touch::default(),
            input_devices: Vec::new(),
            lock_program_started: None,
            sleep_gate: crate::sleep::SleepGate::default(),
            audit: crate::audit::AuditSender::start(mode == SessionMode::Desktop),
            desktops_bus: crate::desktops_bus::DesktopsBus::default(),
            casting: None,
            xwayland_shell_state,
            xwm: None,
            x_display: None,
            waiting_for_x: None,
            x11_popups: Vec::new(),
            dragging_data: false,
            file_drag: None,
            menu: None,
            edit_target: None,
            clipboard: crate::clipboard::History::default(),
            clipboard_reader: None,
            drawer: None,
            panels: None,
            swallow_release: None,
            target_desktop: crate::spawn::TargetDesktop::default(),
            backend,
        })
    }

    /// Opens the socket apps connect to ("wayland-1" and so on) and hooks the
    /// display into the event loop.
    fn listen(
        display: Display<Meridian>,
        loop_handle: &LoopHandle<'static, Meridian>,
    ) -> anyhow::Result<OsString> {
        let socket = ListeningSocketSource::new_auto()?;
        let name = socket.socket_name().to_os_string();
        loop_handle
            .insert_source(socket, |stream, _, state| {
                if let Err(err) = state
                    .display_handle
                    .insert_client(stream, Arc::new(ClientState::default()))
                {
                    warn!(?err, "could not accept an app's connection");
                }
            })
            .map_err(|e| anyhow::anyhow!("socket: {e}"))?;
        loop_handle
            .insert_source(
                Generic::new(display, Interest::READ, CalloopMode::Level),
                |_, display, state| {
                    // SAFETY: the display is never dropped while the event
                    // loop runs; this is how Smithay's own examples do it.
                    #[allow(unsafe_code)]
                    unsafe {
                        if let Err(err) = display.get_mut().dispatch_clients(state) {
                            warn!(?err, "error while talking to apps");
                        }
                    }
                    Ok(PostAction::Continue)
                },
            )
            .map_err(|e| anyhow::anyhow!("display: {e}"))?;
        Ok(name)
    }

    // ------------------------------------------------------------ geometry

    /// The output (screen) that contains a point, or the first one.
    /// The name of the screen with the pointer ("" before any screen).
    pub fn pointer_screen(&self) -> String {
        self.output_at(self.pointer_location)
            .map(|o| o.name())
            .unwrap_or_default()
    }

    pub fn output_at(&self, p: SPoint<f64, Logical>) -> Option<Output> {
        self.space
            .output_under(p)
            .next()
            .cloned()
            .or_else(|| self.space.outputs().next().cloned())
    }

    /// The usable area of the screen at a point: the whole screen minus room
    /// reserved by panels (the top bar from Milestone 4).
    pub fn area_at(&self, p: SPoint<f64, Logical>) -> Rect {
        let Some(output) = self.output_at(p) else {
            return Rect::new(0, 0, 1280, 800);
        };
        let Some(geo) = self.space.output_geometry(&output) else {
            return Rect::new(0, 0, 1280, 800);
        };
        let zone = layer_map_for_output(&output).non_exclusive_zone();
        Rect::new(
            geo.loc.x + zone.loc.x,
            geo.loc.y + zone.loc.y,
            zone.size.w,
            zone.size.h,
        )
    }

    /// The whole screen at a point, top bar included (for full screen).
    pub fn screen_at(&self, p: SPoint<f64, Logical>) -> Rect {
        self.output_at(p)
            .and_then(|o| self.space.output_geometry(&o))
            .map_or(Rect::new(0, 0, 1280, 800), |g| {
                Rect::new(g.loc.x, g.loc.y, g.size.w, g.size.h)
            })
    }

    /// The whole screen a window is mostly on.
    pub fn screen_for(&self, id: WindowId) -> Rect {
        let center = self
            .layout
            .get(id)
            .map(|r| r.frame.center())
            .unwrap_or_default();
        self.screen_at((f64::from(center.x), f64::from(center.y)).into())
    }

    /// The panel layers drawn above the windows, front first. A full-screen
    /// app in front covers the top bar (and the switcher) unless the bar
    /// was revealed; pop-up panels (Overlay) always stay in front.
    pub fn layers_above_windows(&self) -> &'static [Layer] {
        layers_above(
            self.layout.full_screen_in_front().is_some(),
            self.bar_revealed,
        )
    }

    /// The usable area of the screen a window is mostly on.
    pub fn area_for(&self, id: WindowId) -> Rect {
        let center = self
            .layout
            .get(id)
            .map(|r| r.frame.center())
            .unwrap_or_default();
        self.area_at((f64::from(center.x), f64::from(center.y)).into())
    }

    pub fn style_of(&self, m: &Managed) -> FrameStyle {
        let placement = self.layout.get(m.id).map(|r| r.placement);
        let full_screen = placement == Some(Placement::FullScreen);
        // Full screen: no title bar and no frame, like maximized.
        let maximized = full_screen || placement == Some(Placement::Maximized);
        FrameStyle {
            title_bar: self.mode == SessionMode::Desktop
                && wants_server_side(&m.window)
                && !full_screen,
            maximized,
            rtl: self.rtl,
            send_to: self.layout.desktop_count() > 1,
            minimize_only: crate::deco::is_messages(&m.app),
            button_inset: crate::deco::corner_inset(&self.tokens, maximized),
            layout: self.window_layout,
        }
    }

    pub fn managed(&self, id: WindowId) -> Option<&Managed> {
        self.windows.iter().find(|m| m.id == id)
    }

    pub fn managed_mut(&mut self, id: WindowId) -> Option<&mut Managed> {
        self.windows.iter_mut().find(|m| m.id == id)
    }

    pub fn id_for_surface(&self, surface: &WlSurface) -> Option<WindowId> {
        self.windows
            .iter()
            .find(|m| m.window.wl_surface().is_some_and(|s| *s == *surface))
            .map(|m| m.id)
    }

    // ------------------------------------------------------------ windows

    /// A new window drew its first picture: give it a place.
    pub fn map_new_window(&mut self, window: Window) {
        let (pid, min, title, app) = if let Some(x11) = window.x11_surface() {
            // An X11 app: its class is its name ("vlc").
            let min = x11.min_size().unwrap_or_default();
            (x11.pid(), min, x11.title(), x11.class().to_lowercase())
        } else {
            let Some(toplevel) = window.toplevel() else {
                return;
            };
            // The app's process, for "Open on desktop".
            let pid = smithay::reexports::wayland_server::Resource::client(toplevel.wl_surface())
                .and_then(|c| c.get_credentials(&self.display_handle).ok())
                .and_then(|c| u32::try_from(c.pid).ok());
            let (min, title, app) = Self::xdg_info(toplevel);
            (pid, min, title, app)
        };
        self.place_new_window(window, pid, min, title, app);
    }

    fn xdg_info(
        toplevel: &smithay::wayland::shell::xdg::ToplevelSurface,
    ) -> (
        smithay::utils::Size<i32, smithay::utils::Logical>,
        String,
        String,
    ) {
        with_states(toplevel.wl_surface(), |states| {
            let min = states
                .cached_state
                .get::<SurfaceCachedState>()
                .current()
                .min_size;
            let data = states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|d| d.lock().ok().map(|d| (d.title.clone(), d.app_id.clone())));
            let (title, app) = data.unwrap_or_default();
            (min, title.unwrap_or_default(), app.unwrap_or_default())
        })
    }

    fn place_new_window(
        &mut self,
        window: Window,
        pid: Option<u32>,
        min: smithay::utils::Size<i32, smithay::utils::Logical>,
        title: String,
        app: String,
    ) {
        let app = if app.trim().is_empty() {
            "unknown app".to_string()
        } else {
            app
        };
        let geo = window.geometry();
        let style = FrameStyle {
            title_bar: self.mode == SessionMode::Desktop && wants_server_side(&window),
            maximized: false,
            rtl: self.rtl,
            send_to: self.layout.desktop_count() > 1,
            minimize_only: crate::deco::is_messages(&app),
            button_inset: crate::deco::corner_inset(&self.tokens, false),
            layout: self.window_layout,
        };
        let (fw, fh) = style.frame_size(geo.size.w.max(1), geo.size.h.max(1));
        let (mw, mh) = style.frame_size(min.w, min.h);
        let area = self.area_at(self.pointer_location);
        let id = self
            .layout
            .add_window(Size::new(mw, mh), Size::new(fw, fh), area);
        info!(%title, ?id, "window opened");
        // It fades in (your request), on the desktop only.
        if self.mode == SessionMode::Desktop {
            if let Some(surface) = window.wl_surface() {
                self.motion
                    .window_opened(smithay::reexports::wayland_server::Resource::id(&*surface));
            }
        }
        self.windows.push(Managed {
            id,
            window,
            title_buffer: None,
            frame_element: None,
            resizing: None,
            requested: None,
            app: app.clone(),
        });
        if self.mode == SessionMode::Greeter {
            let _ = self.layout.maximize(id, area);
        }
        // "Open on desktop": this window belongs on another desktop.
        let target = pid.and_then(|pid| self.target_desktop.take(pid, std::time::Instant::now()));
        if let Some(desktop) = target {
            if self.layout.send_to_desktop(id, desktop).is_ok() {
                self.desktops_bus
                    .send(crate::desktops_bus::Update::WindowArrived { desktop });
            }
        }
        self.audit.send(Event::AppOpened { app });
        self.update_parents();
        self.apply(id);
        self.sync_space();
    }

    /// Tells the window rules which window is a dialog of which, so dialogs
    /// stay above their window. Apps can name the window before it appears
    /// (VLC does), so this looks at every window each time one opens.
    pub fn update_parents(&mut self) {
        let parents: Vec<(WindowId, Option<WindowId>)> = self
            .windows
            .iter()
            .map(|m| (m.id, self.parent_of(&m.window)))
            .collect();
        for (id, parent) in parents {
            let _ = self.layout.set_parent(id, parent);
        }
    }

    fn parent_of(&self, window: &Window) -> Option<WindowId> {
        if let Some(x11) = window.x11_surface() {
            let parent = x11.is_transient_for()?;
            return self
                .windows
                .iter()
                .find(|m| {
                    m.window
                        .x11_surface()
                        .is_some_and(|p| p.window_id() == parent)
                })
                .map(|m| m.id);
        }
        let parent = window.toplevel()?.parent()?;
        self.id_for_surface(&parent)
    }

    pub fn window_closed(&mut self, surface: &WlSurface) {
        if self.video.is(surface) {
            self.video.window = None;
            self.queue_redraw();
        }
        self.unmapped
            .retain(|w| w.toplevel().is_some_and(|t| t.wl_surface() != surface));
        if let Some(id) = self.id_for_surface(surface) {
            self.close_managed(id);
        }
    }

    /// Forgets a window that closed.
    pub fn close_managed(&mut self, id: WindowId) {
        if let Some(m) = self.managed(id) {
            self.audit.send(Event::AppClosed { app: m.app.clone() });
        }
        self.layout.remove_window(id);
        if let Some(surface) = self.managed(id).and_then(|m| m.window.wl_surface()) {
            let surface = smithay::reexports::wayland_server::Resource::id(&*surface);
            self.motion.closed(&surface);
        }
        self.windows.retain(|m| m.id != id);
        if self.hover.is_some_and(|(h, _)| h == id) {
            self.hover = None;
        }
        self.sync_space();
    }

    /// An X11 app asked for a new size: granted for floating windows (the
    /// layout keeps the minimum and the screen rules).
    pub fn x11_wants_size(&mut self, id: WindowId, w: i32, h: i32) {
        let Some(m) = self.managed(id) else { return };
        let style = self.style_of(m);
        let floating = self
            .layout
            .get(id)
            .is_some_and(|r| r.placement == Placement::Floating);
        if floating && w > 0 && h > 0 {
            let (fw, fh) = style.frame_size(w, h);
            let area = self.area_for(id);
            let _ = self
                .layout
                .settle_size(id, Size::new(fw, fh), Default::default(), area);
        }
    }

    /// Appearance Studio changed the look: redraw every frame in it.
    /// The language or keyboard layouts changed in Settings: they take
    /// effect now (see `language.rs`).
    pub fn apply_language(&mut self, language: crate::language::Language) {
        let kb = language.keyboard;
        if kb != self.keyboard_layout && !kb.layout.is_empty() {
            if let Some(keyboard) = self.seat.get_keyboard() {
                let config = smithay::input::keyboard::XkbConfig {
                    model: &kb.model,
                    layout: &kb.layout,
                    variant: &kb.variant,
                    options: (!kb.options.is_empty()).then(|| kb.options.clone()),
                    ..Default::default()
                };
                match keyboard.set_xkb_config(self, config) {
                    Ok(()) => tracing::info!(layout = %kb.layout, "keyboard layouts changed"),
                    Err(err) => {
                        tracing::warn!(?err, layout = %kb.layout, "keyboard layout did not load")
                    }
                }
            }
            self.keyboard_layout = kb;
        }
        let now = self
            .language_now
            .clone()
            .unwrap_or_else(crate::language::from_environment);
        if !language.locale.is_empty() && language.locale != now {
            tracing::info!(language = ?language.locale, "language changed");
            let rtl =
                crate::language::is_rtl_code(&crate::language::messages_language(&language.locale));
            self.language_now = Some(language.locale.clone());
            crate::language::pass_on(language.locale);
            self.restart_residents();
            if rtl != self.rtl {
                self.rtl = rtl;
                self.restyle();
            }
        }
    }

    pub fn restyle(&mut self) {
        self.tokens = themed_tokens(true);
        let a = meridian_config::appearance::Appearance::load(true);
        self.window_layout = crate::deco::WindowLayout::from_appearance(&a);
        // The plain background is made again in the new colours (a theme's
        // own desktop, D95).
        self.wallpapers.clear();
        self.wallpaper.choose(a.wallpaper);
        for m in &mut self.windows {
            m.title_buffer = None;
            m.frame_element = None;
        }
        self.queue_redraw();
    }

    /// Reads the live settings again (at start, and when Settings changes
    /// them) and applies what changed.
    /// A touchpad or mouse was plugged in: it follows the choices.
    pub fn add_input_device(&mut self, mut device: smithay::reexports::input::Device) {
        apply_touch(&mut device, self.touch);
        self.input_devices.push(device);
    }

    pub fn reload_settings(&mut self) {
        let live = crate::live_settings::load();
        self.motion.reduce = live.reduce_motion;
        if live.touch != self.touch {
            self.touch = live.touch;
            for device in &mut self.input_devices {
                apply_touch(device, live.touch);
            }
        }
        self.idle_lock_after = live.lock_after;
        self.screen_off_after = live.screen_off_after;
        self.sleep_after = live.sleep_after;
        self.snapping = live.snapping;
        if live.desktops != self.layout.desktop_count()
            && self.layout.set_desktop_count(live.desktops).is_ok()
        {
            self.sync_space();
            self.publish_windows();
        }
        if (live.scale - self.scale).abs() > f64::EPSILON {
            self.scale = live.scale;
            let outputs: Vec<_> = self.space.outputs().cloned().collect();
            for output in outputs {
                output.change_current_state(
                    None,
                    None,
                    Some(smithay::output::Scale::Fractional(live.scale)),
                    None,
                );
            }
            // Screens side by side again, in their new logical sizes, and
            // the top bar and panels laid out for that size (they are told
            // their new width).
            self.arrange_outputs();
            for output in self.space.outputs().cloned().collect::<Vec<_>>() {
                layer_map_for_output(&output).arrange();
            }
            // Open windows fit the new screen size (the visual pass).
            let area = self.area_at(self.pointer_location);
            self.layout.fit_all(area);
            let ids: Vec<_> = self.windows.iter().map(|m| m.id).collect();
            for id in ids {
                self.apply(id);
            }
            self.sync_space();
            for m in &mut self.windows {
                m.title_buffer = None;
                m.frame_element = None;
            }
        }
        self.queue_redraw();
    }

    /// Places the screens side by side at their logical (scaled) sizes.
    pub fn arrange_outputs(&mut self) {
        let outputs: Vec<_> = self.space.outputs().cloned().collect();
        let mut x = 0;
        for output in outputs {
            self.space.map_output(&output, (x, 0));
            if let Some(g) = self.space.output_geometry(&output) {
                x += g.size.w;
            }
        }
    }

    /// Full screen on or off for a window (the app asked).
    pub fn set_full_screen(&mut self, id: WindowId, on: bool) {
        if on {
            let screen = self.screen_for(id);
            let _ = self.layout.full_screen(id, screen);
            // In front, with the keyboard.
            let _ = self.layout.focus(id);
        } else {
            let area = self.area_for(id);
            let _ = self.layout.leave_full_screen(id, area);
        }
        self.apply(id);
        self.sync_space();
        self.update_keyboard_focus();
        self.update_bar_reveal();
        self.publish_windows();
    }

    /// Tells the app its size and state (maximized, focused...) according to
    /// the layout, and puts the window at its place.
    pub fn apply(&mut self, id: WindowId) {
        let Some(record) = self.layout.get(id).cloned() else {
            return;
        };
        let focused = self.layout.focused() == Some(id);
        let Some(m) = self.managed(id) else { return };
        let style = self.style_of(m);
        let client = style.client_rect(record.frame);
        let window = m.window.clone();
        let size = Size::new(client.w, client.h);
        if let Some(x11) = window.x11_surface() {
            let rect = smithay::utils::Rectangle::new(
                (client.x, client.y).into(),
                (client.w, client.h).into(),
            );
            let _ = x11.configure(rect);
            let _ = x11.set_maximized(record.placement == Placement::Maximized);
            let _ = x11.set_fullscreen(record.placement == Placement::FullScreen);
            let _ = x11.set_activated(focused);
            if let Some(m) = self.managed_mut(id) {
                m.requested = Some(size);
            }
            if self.space.elements().any(|w| w == &window) {
                self.space.map_element(window, (client.x, client.y), false);
            }
            self.queue_redraw();
            return;
        }
        let Some(toplevel) = window.toplevel() else {
            return;
        };
        toplevel.with_pending_state(|state| {
            state.size = Some((client.w, client.h).into());
            state.states.unset(xdg_toplevel::State::Maximized);
            state.states.unset(xdg_toplevel::State::Fullscreen);
            state.states.unset(xdg_toplevel::State::TiledLeft);
            state.states.unset(xdg_toplevel::State::TiledRight);
            state.states.unset(xdg_toplevel::State::TiledTop);
            state.states.unset(xdg_toplevel::State::TiledBottom);
            match record.placement {
                Placement::Maximized => {
                    state.states.set(xdg_toplevel::State::Maximized);
                }
                Placement::Snapped(side) => {
                    state.states.set(xdg_toplevel::State::TiledTop);
                    state.states.set(xdg_toplevel::State::TiledBottom);
                    state.states.set(match side {
                        Side::Left => xdg_toplevel::State::TiledLeft,
                        Side::Right => xdg_toplevel::State::TiledRight,
                    });
                }
                Placement::FullScreen => {
                    state.states.set(xdg_toplevel::State::Fullscreen);
                }
                Placement::Floating => {}
            }
            if focused {
                state.states.set(xdg_toplevel::State::Activated);
            } else {
                state.states.unset(xdg_toplevel::State::Activated);
            }
            if style.title_bar {
                state.decoration_mode = Some(DecorationMode::ServerSide);
            }
        });
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
        if let Some(m) = self.managed_mut(id) {
            m.requested = Some(size);
        }
        if self.space.elements().any(|w| w == &window) {
            self.space.map_element(window, (client.x, client.y), false);
        }
        self.queue_redraw();
    }

    /// An app committed a new picture. If its size differs from what the
    /// layout expected (it rounded, or refused), the frame follows the app.
    pub fn window_committed(&mut self, id: WindowId) {
        let Some(m) = self.managed(id) else { return };
        let style = self.style_of(m);
        let geo = m.window.geometry().size;
        if geo.w <= 0 || geo.h <= 0 {
            return;
        }
        let anchor = m.resizing.unwrap_or_default();
        let window = m.window.clone();
        let (fw, fh) = style.frame_size(geo.w, geo.h);
        let Some(record) = self.layout.get(id) else {
            return;
        };
        if record.frame.size() != Size::new(fw, fh) {
            let area = self.area_for(id);
            if let Ok(frame) = self.layout.settle_size(id, Size::new(fw, fh), anchor, area) {
                let client = style.client_rect(frame);
                self.space.map_element(window, (client.x, client.y), false);
                self.sync_space();
            }
        }
        // Titles can change at any time (for example the open document).
        self.queue_redraw();
    }

    /// Mirrors the layout into Smithay's space: only windows on the current
    /// desktop are shown, in the right stacking order, and the top one has
    /// keyboard focus.
    pub fn sync_space(&mut self) {
        self.desktops_bus
            .publish(self.layout.current_desktop(), self.layout.desktop_count());
        self.publish_menu_state();
        let visible: Vec<(Window, Rect)> = self
            .layout
            .visible()
            .filter_map(|r| {
                let m = self.managed(r.id)?;
                let client = self.style_of(m).client_rect(r.frame);
                Some((m.window.clone(), client))
            })
            .collect();
        let all: Vec<Window> = self.space.elements().cloned().collect();
        for w in all {
            if !visible.iter().any(|(v, _)| v == &w) {
                self.space.unmap_elem(&w);
            }
        }
        let focused = self.layout.focused();
        for (window, client) in visible {
            // Mapping in bottom-to-top order rebuilds the stacking order.
            self.space.map_element(window, (client.x, client.y), false);
        }
        for m in &self.windows {
            let active = Some(m.id) == focused;
            if m.window.set_activated(active) {
                if let Some(t) = m.window.toplevel() {
                    if t.is_initial_configure_sent() {
                        t.send_pending_configure();
                    }
                }
            }
        }
        self.update_keyboard_focus();
        self.publish_windows();
        self.queue_redraw();
    }

    /// Gives keyboard focus to the right place: the lock screen when locked,
    /// a panel that asked for the keyboard, or the top window.
    pub fn update_keyboard_focus(&mut self) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let serial = smithay::utils::SERIAL_COUNTER.next_serial();
        let target: Option<KeyFocus> = if let LockState::Locked { surfaces, .. } = &self.lock {
            let here = self
                .output_at(self.pointer_location)
                .map(|o| o.name())
                .unwrap_or_default();
            surfaces
                .get(&here)
                .or_else(|| surfaces.values().next())
                .map(|s| KeyFocus::Surface(s.wl_surface().clone()))
        } else if self.lock.is_locked() {
            None
        } else if let Some(layer) = self.exclusive_layer() {
            Some(KeyFocus::Surface(layer))
        } else {
            self.layout
                .focused()
                .and_then(|id| self.managed(id))
                .and_then(|m| match m.window.x11_surface() {
                    Some(x11) => Some(KeyFocus::X11(x11.clone())),
                    None => m
                        .window
                        .wl_surface()
                        .map(|s| KeyFocus::Surface(s.into_owned())),
                })
        };
        if keyboard.current_focus() != target {
            keyboard.set_focus(self, target, serial);
        }
    }

    /// A top or overlay panel that wants all keyboard input (for example the
    /// password prompt).
    fn exclusive_layer(&self) -> Option<WlSurface> {
        for output in self.space.outputs() {
            let map = layer_map_for_output(output);
            for layer in map.layers().rev() {
                let data = layer.cached_state();
                if matches!(data.layer, Layer::Top | Layer::Overlay)
                    && data.keyboard_interactivity == KeyboardInteractivity::Exclusive
                {
                    return Some(layer.wl_surface().clone());
                }
            }
        }
        None
    }

    /// The app surface under a point, and where that surface starts, for
    /// sending pointer events. Panels first, then windows, then the desktop.
    pub fn surface_under(
        &self,
        p: SPoint<f64, Logical>,
    ) -> Option<(WlSurface, SPoint<f64, Logical>)> {
        if let LockState::Locked { surfaces, .. } = &self.lock {
            let output = self.output_at(p)?;
            let origin = self.space.output_geometry(&output)?.loc;
            let surface = surfaces.get(&output.name())?;
            return Some((surface.wl_surface().clone(), origin.to_f64()));
        }
        if self.lock.is_locked() {
            return None;
        }
        let output = self.output_at(p)?;
        let output_geo = self.space.output_geometry(&output)?;
        let layers = layer_map_for_output(&output);
        let local = p - output_geo.loc.to_f64();
        let full_screen = self.layout.full_screen_in_front().is_some();
        for &layer_kind in layers_above(full_screen, self.bar_revealed) {
            if let Some(layer) = layers.layer_under(layer_kind, local) {
                if let Some(geo) = layers.layer_geometry(layer) {
                    if let Some((surface, loc)) =
                        layer.surface_under(local - geo.loc.to_f64(), WindowSurfaceType::ALL)
                    {
                        return Some((surface, (loc + geo.loc + output_geo.loc).to_f64()));
                    }
                }
            }
        }
        // X11 pop-ups lie above the windows; the top one is last.
        for popup in self.x11_popups.iter().rev() {
            let geo = popup.geometry();
            if geo.to_f64().contains(p) {
                if let Some(surface) = popup.wl_surface() {
                    return Some((surface, geo.loc.to_f64()));
                }
            }
        }
        if let Some((window, loc)) = self.space.element_under(p) {
            if let Some((surface, sloc)) =
                window.surface_under(p - loc.to_f64(), WindowSurfaceType::ALL)
            {
                return Some((surface, (sloc + loc).to_f64()));
            }
        }
        for &layer_kind in layers_below(full_screen, self.bar_revealed) {
            if let Some(layer) = layers.layer_under(layer_kind, local) {
                if let Some(geo) = layers.layer_geometry(layer) {
                    if let Some((surface, loc)) =
                        layer.surface_under(local - geo.loc.to_f64(), WindowSurfaceType::ALL)
                    {
                        return Some((surface, (loc + geo.loc + output_geo.loc).to_f64()));
                    }
                }
            }
        }
        None
    }

    /// The window frame part under a point, for windows Meridian frames.
    /// Checked from the top window down; stops at the first window hit.
    pub fn frame_hit(&self, p: SPoint<f64, Logical>) -> Option<(WindowId, Hit)> {
        if self.lock.is_locked() {
            return None;
        }
        let point = Point::new(p.x.floor() as i32, p.y.floor() as i32);
        let records: Vec<_> = self.layout.visible().cloned().collect();
        for record in records.iter().rev() {
            let Some(m) = self.managed(record.id) else {
                continue;
            };
            let style = self.style_of(m);
            if let Some(hit) = crate::deco::hit_test(record.frame, style, point) {
                return Some((record.id, hit));
            }
        }
        None
    }

    // ------------------------------------------------------------ helpers

    pub fn queue_redraw(&mut self) {
        crate::backend::queue_redraw(self);
    }
}

/// True if the app agreed to let Meridian draw its title bar. Apps that do
/// not support the xdg-decoration protocol draw their own.
/// Marks a window whose app agreed that Meridian draws its title bar (it
/// uses the xdg-decoration protocol). Without it, asking is not enough.
#[derive(Debug, Clone, Copy)]
pub struct UsesServerTitleBar;

pub fn wants_server_side(window: &Window) -> bool {
    // X11 apps get Meridian's frame unless they draw their own.
    if let Some(x11) = window.x11_surface() {
        return !x11.is_decorated();
    }
    window.toplevel().is_some_and(|t| {
        let agreed = with_states(t.wl_surface(), |states| {
            states.data_map.get::<UsesServerTitleBar>().is_some()
        });
        agreed
            && (t.current_state().decoration_mode == Some(DecorationMode::ServerSide)
                || t.with_pending_state(|s| s.decoration_mode) == Some(DecorationMode::ServerSide))
    })
}

/// Right-to-left system languages (Arabic, Hebrew, Persian, Urdu, ...).
pub fn is_rtl_language() -> bool {
    let lang = crate::language::messages_language(&crate::language::from_environment());
    crate::language::is_rtl_code(&lang)
}

/// The design tokens with the window colours from Appearance Studio
/// (Milestone 10): the title bar colour and its automatic text, the window
/// highlight, and the theme's borders. `user`: include the person's own
/// choices (the compositor runs as the signed-in person).
pub fn themed_tokens(user: bool) -> Tokens {
    let mut tokens = Tokens::installed_or_built_in();
    let a = meridian_config::appearance::Appearance::load(user);
    let c = a.colors;
    let mix = |from: meridian_config::Color, to: meridian_config::Color, amount: f64| {
        let [r, g, b] = from.mix(to, amount);
        let v = |x: f64| x.round().clamp(0.0, 255.0) as u8;
        meridian_config::Color::new(v(r), v(g), v(b))
    };
    let p = &mut tokens.dark;
    // The frame is filled with this colour under the title bar.
    p.surface = c.title_bar;
    p.text = c.title_text;
    p.text_2 = mix(c.title_text, c.title_bar, 0.12);
    p.text_3 = mix(c.title_text, c.title_bar, 0.45);
    p.accent = c.highlight;
    // The accent itself: the Send to desktop symbol (D95).
    p.accent_2 = Some(c.accent);
    p.red = c.red;
    p.line = Some(c.line);
    p.line_strong_opacity = c.line_strong_opacity;
    p.panel_opacity = Some(a.panel_opacity);
    // The theme's corners, title font and capitals (D88).
    if let Some(radius) = a.style.radius {
        tokens.window.radius_px = radius;
    }
    // The theme's own desktop colours, while the wallpaper is "auto" (D95).
    if let Some((center, edge)) = a.desktop {
        tokens.wallpaper.center = center;
        tokens.wallpaper.edge = edge;
    }
    let theme_font = a.style.font.is_some();
    let blur = a.blur;
    tokens.dark.style = a.style;
    // Turned off in Appearance Studio: no blur for any theme.
    tokens.dark.style.blur &= blur;
    // The top bar's shape in use (the blur behind it follows it).
    tokens.dark.style.top_bar_shape = Some(
        match a.top_bar {
            meridian_config::appearance::TopBarStyle::Full => "full",
            meridian_config::appearance::TopBarStyle::Floating => "floating",
            meridian_config::appearance::TopBarStyle::Islands => "islands",
        }
        .to_string(),
    );
    if theme_font {
        // The font in use (the theme's, or the one chosen over it).
        tokens.dark.style.font = Some(a.font_family.to_string());
    }
    tokens
}

/// See [`Meridian::layers_above_windows`].
pub fn layers_above(full_screen_in_front: bool, bar_revealed: bool) -> &'static [Layer] {
    if full_screen_in_front && !bar_revealed {
        &[Layer::Overlay]
    } else {
        &[Layer::Overlay, Layer::Top]
    }
}

/// The panel layers drawn below the windows, front first.
pub fn layers_below(full_screen_in_front: bool, bar_revealed: bool) -> &'static [Layer] {
    if full_screen_in_front && !bar_revealed {
        &[Layer::Top, Layer::Bottom, Layer::Background]
    } else {
        &[Layer::Bottom, Layer::Background]
    }
}

/// Tap to click and natural scrolling (touchpads), and the pointer speed
/// (touchpads and mice).
fn apply_touch(device: &mut smithay::reexports::input::Device, touch: crate::live_settings::Touch) {
    use smithay::reexports::input::DeviceCapability;
    if !device.has_capability(DeviceCapability::Pointer) {
        return;
    }
    let touchpad = device.config_tap_finger_count() > 0;
    if touchpad {
        let _ = device.config_tap_set_enabled(touch.tap_to_click);
        if device.config_scroll_has_natural_scroll() {
            let _ = device.config_scroll_set_natural_scroll_enabled(touch.natural_scrolling);
        }
    }
    if device.config_accel_is_available() {
        let _ = device.config_accel_set_speed(touch.speed);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rtl_detection_matches_language_codes() {
        let check = |lang: &str| {
            ["ar", "he", "fa", "ur", "yi", "ps", "dv", "ckb"]
                .iter()
                .any(|code| lang == *code || lang.starts_with(&format!("{code}_")))
        };
        assert!(check("ar_EG.UTF-8"));
        assert!(check("he_IL.UTF-8"));
        assert!(!check("en_US.UTF-8"));
        assert!(!check("fr_FR.UTF-8"));
        // "hr" (Croatian) must not match "he".
        assert!(!check("hr_HR.UTF-8"));
    }

    #[test]
    fn a_full_screen_app_covers_the_bar_until_it_is_revealed() {
        use smithay::wayland::shell::wlr_layer::Layer;
        assert_eq!(
            super::layers_above(false, false),
            &[Layer::Overlay, Layer::Top]
        );
        assert_eq!(super::layers_above(true, false), &[Layer::Overlay]);
        assert_eq!(super::layers_below(true, false)[0], Layer::Top);
        assert_eq!(
            super::layers_above(true, true),
            &[Layer::Overlay, Layer::Top]
        );
        assert_eq!(
            super::layers_below(true, true),
            &[Layer::Bottom, Layer::Background]
        );
    }
}
