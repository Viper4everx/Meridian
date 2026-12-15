//! Answers to apps' requests, one block per Wayland protocol.
//!
//! Rust concept: each `impl SomethingHandler for Meridian` fills in the
//! methods a Smithay trait requires. Smithay calls them; the `delegate_*!`
//! macros connect the protocol messages to these methods.

use std::time::Instant;

use smithay::backend::renderer::utils::on_commit_buffer_handler;
use smithay::desktop::{
    find_popup_root_surface, get_popup_toplevel_coords, layer_map_for_output, LayerSurface,
    PopupKind, Window, WindowSurfaceType,
};
use smithay::input::pointer::{CursorImageStatus, Focus};
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::protocol::{wl_buffer, wl_output, wl_seat, wl_surface::WlSurface};
use smithay::reexports::wayland_server::{Client, Resource};
use smithay::utils::Serial;
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    get_parent, is_sync_subsurface, with_states, CompositorClientState, CompositorHandler,
    CompositorState,
};
use smithay::wayland::dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier};
use smithay::wayland::output::OutputHandler;
use smithay::wayland::selection::data_device::{
    set_data_device_focus, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState,
    ServerDndGrabHandler,
};
use smithay::wayland::selection::primary_selection::{
    set_primary_focus, PrimarySelectionHandler, PrimarySelectionState,
};
use smithay::wayland::selection::SelectionHandler;
use smithay::wayland::session_lock::{
    LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
};
use smithay::wayland::shell::wlr_layer::{
    Layer, LayerSurface as WlrLayerSurface, WlrLayerShellHandler, WlrLayerShellState,
};
use smithay::wayland::shell::xdg::decoration::XdgDecorationHandler;
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::wayland::tablet_manager::TabletSeatHandler;
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::{
    delegate_compositor, delegate_cursor_shape, delegate_data_device, delegate_dmabuf,
    delegate_layer_shell, delegate_output, delegate_pointer_gestures, delegate_presentation,
    delegate_primary_selection, delegate_seat, delegate_session_lock, delegate_shm,
    delegate_viewporter, delegate_xdg_decoration, delegate_xdg_shell,
};
use tracing::{info, warn};

use crate::grabs::{MoveGrab, ResizeGrab};
use crate::state::{ClientState, LockState, Meridian};
use meridian_wm::Edges;

// ------------------------------------------------------------ compositor

impl CompositorHandler for Meridian {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        match client.get_data::<ClientState>() {
            Some(state) => &state.compositor_state,
            // Every client we accept gets ClientState, so this never
            // happens; a shared default keeps the signature honest.
            None => {
                static FALLBACK: std::sync::OnceLock<CompositorClientState> =
                    std::sync::OnceLock::new();
                FALLBACK.get_or_init(CompositorClientState::default)
            }
        }
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        crate::backend::early_import(self, surface);

        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }

            // A window waiting to be shown: send its first configure, and
            // show it once it has drawn something.
            if let Some(index) = self
                .unmapped
                .iter()
                .position(|w| w.toplevel().is_some_and(|t| t.wl_surface() == &root))
            {
                let window = self.unmapped[index].clone();
                window.on_commit();
                if let Some(toplevel) = window.toplevel() {
                    let film = crate::video::is_video(toplevel);
                    if !toplevel.is_initial_configure_sent() {
                        if film {
                            // Its first size: the panel's area, if shown.
                            let size = self
                                .video
                                .area
                                .as_ref()
                                .map_or((640, 360).into(), |a| a.rect.size);
                            toplevel.with_pending_state(|s| s.size = Some(size));
                        }
                        toplevel.send_configure();
                    } else if film && has_buffer(&root) {
                        // The media panel's film (D105): kept aside, never
                        // an ordinary window.
                        self.unmapped.remove(index);
                        self.video.window = Some(window);
                        self.video.configure();
                        self.queue_redraw();
                    } else if has_buffer(&root) {
                        self.unmapped.remove(index);
                        let full = self.wants_full_screen.iter().any(|w| w == &window);
                        self.wants_full_screen.retain(|w| w != &window);
                        self.map_new_window(window);
                        if full {
                            if let Some(id) = self.id_for_surface(&root) {
                                self.set_full_screen(id, true);
                            }
                        }
                    }
                }
            } else if self.video.is(&root) {
                if let Some(w) = &self.video.window {
                    w.on_commit();
                }
            } else if let Some(id) = self.id_for_surface(&root) {
                if let Some(m) = self.managed(id) {
                    m.window.on_commit();
                }
                self.window_committed(id);
            }
        }

        // Menus and tooltips.
        self.popups.commit(surface);
        if let Some(PopupKind::Xdg(ref popup)) = self.popups.find_popup(surface) {
            if !popup.is_initial_configure_sent() {
                if let Err(err) = popup.send_configure() {
                    warn!(?err, "popup configure failed");
                }
            }
        }

        // Panels (layer surfaces).
        let mut layer_changed = false;
        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            let mut map = layer_map_for_output(&output);
            if let Some(layer) = map
                .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                .cloned()
            {
                map.arrange();
                let initial = with_states(surface, |states| {
                    states
                        .data_map
                        .get::<smithay::wayland::shell::wlr_layer::LayerSurfaceData>()
                        .and_then(|d| d.lock().ok().map(|d| d.initial_configure_sent))
                        .unwrap_or(true)
                });
                if !initial {
                    layer.layer_surface().send_configure();
                }
                // Where the panel is inside its see-through surface, for
                // its shadow (the visual pass, D29).
                if crate::motion::animates(layer.namespace()) {
                    let id = surface.id();
                    let size = map
                        .layer_geometry(&layer)
                        .map_or((0, 0), |g| (g.size.w, g.size.h));
                    match crate::panel_shadow::surface_box(surface, size) {
                        Some(b) => {
                            self.panel_boxes.insert(id, b);
                        }
                        None => {
                            self.panel_boxes.remove(&id);
                        }
                    }
                }
                layer_changed = true;
            }
        }
        if layer_changed {
            self.update_keyboard_focus();
        }

        // The lock screen's surface.
        if let LockState::Locked { surfaces, .. } = &self.lock {
            if surfaces.values().any(|s| s.wl_surface() == surface) {
                self.update_keyboard_focus();
            }
        }

        // A new title shows in the window switcher (sent only on change).
        self.publish_windows();
        // A pointer picture set by an app.
        self.queue_redraw();
    }
}

fn has_buffer(surface: &WlSurface) -> bool {
    with_states(surface, |states| {
        states
            .data_map
            .get::<smithay::backend::renderer::utils::RendererSurfaceStateUserData>()
            .is_some_and(|d| d.lock().is_ok_and(|d| d.buffer().is_some()))
    })
}

impl BufferHandler for Meridian {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for Meridian {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

delegate_compositor!(Meridian);
delegate_shm!(Meridian);

// ------------------------------------------------------------ windows

impl XdgShellHandler for Meridian {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    /// An app said which window a dialog belongs to (or changed it).
    fn parent_changed(&mut self, _surface: ToplevelSurface) {
        self.update_parents();
        self.sync_space();
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        // Ask every app to let Meridian draw its title bar. Apps that
        // support the decoration protocol confirm it before their first
        // picture; others draw their own.
        surface.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        self.unmapped.push(Window::new_wayland_window(surface));
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        self.wants_full_screen
            .retain(|w| w.toplevel().is_none_or(|t| t != &surface));
        self.window_closed(surface.wl_surface());
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        self.unconstrain_popup(&surface);
        if let Err(err) = self.popups.track_popup(PopupKind::Xdg(surface)) {
            warn!(?err, "could not track a popup");
        }
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    /// Apps that draw their own title bar ask to be moved when it is dragged.
    fn move_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial) {
        let Some(seat) = Seat::<Self>::from_resource(&seat) else {
            return;
        };
        let Some(id) = self.id_for_surface(surface.wl_surface()) else {
            return;
        };
        let Some(pointer) = seat.get_pointer() else {
            return;
        };
        if !pointer.has_grab(serial) {
            return;
        }
        let Some(start) = pointer.grab_start_data() else {
            return;
        };
        let grab = MoveGrab::new(self, start, id);
        pointer.set_grab(self, grab, serial, Focus::Clear);
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        seat: wl_seat::WlSeat,
        serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        let Some(seat) = Seat::<Self>::from_resource(&seat) else {
            return;
        };
        let Some(id) = self.id_for_surface(surface.wl_surface()) else {
            return;
        };
        let Some(pointer) = seat.get_pointer() else {
            return;
        };
        if !pointer.has_grab(serial) {
            return;
        }
        let Some(start) = pointer.grab_start_data() else {
            return;
        };
        let edges = edges_from_xdg(edges);
        if let Some(grab) = ResizeGrab::new(self, start, id, edges) {
            pointer.set_grab(self, grab, serial, Focus::Clear);
        }
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        if let Some(id) = self.id_for_surface(surface.wl_surface()) {
            let area = self.area_for(id);
            let _ = self.layout.maximize(id, area);
            self.apply(id);
            self.sync_space();
        }
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        if let Some(id) = self.id_for_surface(surface.wl_surface()) {
            let area = self.area_for(id);
            let _ = self.layout.restore(id, area);
            self.apply(id);
            self.sync_space();
        }
    }

    /// A video, game or presentation asks for the whole screen.
    fn fullscreen_request(
        &mut self,
        surface: ToplevelSurface,
        _output: Option<smithay::reexports::wayland_server::protocol::wl_output::WlOutput>,
    ) {
        match self.id_for_surface(surface.wl_surface()) {
            Some(id) => self.set_full_screen(id, true),
            // Not shown yet: remembered, so it opens full screen; answer
            // anyway, as the protocol asks.
            None => {
                if let Some(w) = self
                    .unmapped
                    .iter()
                    .find(|w| w.toplevel().is_some_and(|t| t == &surface))
                    .cloned()
                {
                    if !self.wants_full_screen.contains(&w) {
                        self.wants_full_screen.push(w);
                    }
                }
                surface.send_configure();
            }
        }
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        self.wants_full_screen
            .retain(|w| w.toplevel().is_none_or(|t| t != &surface));
        if let Some(id) = self.id_for_surface(surface.wl_surface()) {
            self.set_full_screen(id, false);
        }
    }

    fn title_changed(&mut self, _surface: ToplevelSurface) {
        self.queue_redraw();
    }

    fn grab(&mut self, _surface: PopupSurface, _seat: wl_seat::WlSeat, _serial: Serial) {
        // Popup keyboard grabs are not needed for menus to work; they are
        // handled when Meridian's own menus arrive (Milestone 6).
    }
}

delegate_xdg_shell!(Meridian);

impl Meridian {
    /// Keeps menus on screen: a menu that would stick out is flipped or
    /// slid back inside (the app describes how, in its "positioner").
    fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else {
            return;
        };
        let Some(window) = self
            .space
            .elements()
            .find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == &root))
        else {
            // A popup of a panel: keep it inside that panel's screen.
            return;
        };
        let Some(window_geo) = self.space.element_geometry(window) else {
            return;
        };
        let Some(output) = self.output_at(window_geo.loc.to_f64()) else {
            return;
        };
        let Some(output_geo) = self.space.output_geometry(&output) else {
            return;
        };
        let mut target = output_geo;
        target.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
        target.loc -= window_geo.loc;
        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }
}

pub fn edges_from_xdg(edge: xdg_toplevel::ResizeEdge) -> Edges {
    use xdg_toplevel::ResizeEdge as E;
    let mut edges = Edges::default();
    match edge {
        E::Top => edges.top = true,
        E::Bottom => edges.bottom = true,
        E::Left => edges.left = true,
        E::Right => edges.right = true,
        E::TopLeft => {
            edges.top = true;
            edges.left = true;
        }
        E::TopRight => {
            edges.top = true;
            edges.right = true;
        }
        E::BottomLeft => {
            edges.bottom = true;
            edges.left = true;
        }
        E::BottomRight => {
            edges.bottom = true;
            edges.right = true;
        }
        _ => {}
    }
    edges
}

impl XdgDecorationHandler for Meridian {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        // Remember that this app takes part in the title-bar arrangement;
        // apps that never do (GTK 3, for example) draw their own.
        with_states(toplevel.wl_surface(), |states| {
            states
                .data_map
                .insert_if_missing(|| crate::state::UsesServerTitleBar);
        });
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ServerSide);
        });
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
    }

    /// Meridian draws the title bar, unless the app says it draws its own
    /// window buttons (Obsidian, VS Code and other Electron apps): then it
    /// keeps them, so there is one set, not two (your answer, D64).
    fn request_mode(&mut self, toplevel: ToplevelSurface, mode: DecorationMode) {
        if mode != DecorationMode::ClientSide {
            self.new_decoration(toplevel);
            return;
        }
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(DecorationMode::ClientSide);
        });
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        self.new_decoration(toplevel);
    }
}

delegate_xdg_decoration!(Meridian);

// ------------------------------------------------------------ panels

impl WlrLayerShellHandler for Meridian {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(
        &mut self,
        surface: WlrLayerSurface,
        output: Option<wl_output::WlOutput>,
        _layer: Layer,
        namespace: String,
    ) {
        let output = output
            .as_ref()
            .and_then(Output::from_resource)
            .or_else(|| self.output_at(self.pointer_location));
        let Some(output) = output else {
            warn!("a panel opened before any screen was ready; closing it");
            surface.send_close();
            return;
        };
        let mut map = layer_map_for_output(&output);
        // Menus and panels fade and slide in (the visual pass, D29).
        self.motion.opened(surface.wl_surface().id(), &namespace);
        if let Err(err) = map.map_layer(&LayerSurface::new(surface, namespace.clone())) {
            warn!(?err, %namespace, "could not show a panel");
        }
        drop(map);
        info!(%namespace, "panel opened");
    }

    fn layer_destroyed(&mut self, surface: WlrLayerSurface) {
        self.motion.closed(&surface.wl_surface().id());
        self.panel_boxes.remove(&surface.wl_surface().id());
        self.panel_shadows.forget(&surface.wl_surface().id());
        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            let mut map = layer_map_for_output(&output);
            let found = map
                .layers()
                .find(|l| l.layer_surface() == &surface)
                .cloned();
            if let Some(layer) = found {
                map.unmap_layer(&layer);
            }
        }
        self.update_keyboard_focus();
        self.queue_redraw();
    }
}

delegate_layer_shell!(Meridian);

// ------------------------------------------------------------ input seat

impl SeatHandler for Meridian {
    type KeyboardFocus = crate::focus::KeyFocus;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Meridian> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        self.cursor_status = image;
        self.queue_redraw();
    }

    /// Copy and paste follow the keyboard: the focused app can read the
    /// clipboard.
    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&crate::focus::KeyFocus>) {
        let dh = &self.display_handle;
        let client = focused
            .and_then(smithay::wayland::seat::WaylandFocus::wl_surface)
            .and_then(|s| dh.get_client(s.id()).ok());
        set_data_device_focus(dh, seat, client.clone());
        set_primary_focus(dh, seat, client);
    }
}

delegate_seat!(Meridian);

impl TabletSeatHandler for Meridian {}

delegate_cursor_shape!(Meridian);
delegate_pointer_gestures!(Meridian);

// ------------------------------------------------------------ clipboard

impl SelectionHandler for Meridian {
    type SelectionUserData = crate::clipboard::Offer;

    /// An app copied something (or cleared the clipboard).
    fn new_selection(
        &mut self,
        ty: smithay::wayland::selection::SelectionTarget,
        source: Option<smithay::wayland::selection::SelectionSource>,
        seat: Seat<Self>,
    ) {
        let mime_types = source.as_ref().map(|s| s.mime_types());
        // X11 apps see the same clipboard.
        if let Some(xwm) = self.xwm.as_mut() {
            if let Err(err) = xwm.new_selection(ty, mime_types.clone()) {
                warn!(?err, "could not pass the clipboard to X11 apps");
            }
        }
        // The history keeps plain text from the clipboard (not the
        // "primary" selection), never passwords.
        if ty != smithay::wayland::selection::SelectionTarget::Clipboard {
            return;
        }
        let Some(mime_types) = mime_types else { return };
        if crate::clipboard::is_password(&mime_types) {
            return;
        }
        let Some(mime) = crate::clipboard::wanted_mime(&mime_types) else {
            return;
        };
        let Some(reader_tx) = self.clipboard_reader.clone() else {
            return;
        };
        let source_app = self
            .layout
            .focused()
            .and_then(|id| self.managed(id))
            .map(|m| m.app.clone())
            .unwrap_or_else(|| "unknown app".into());
        let mime = mime.to_string();
        // Smithay stores the new selection only after this call returns, so
        // read it on the next turn of the event loop.
        self.loop_handle.insert_idle(move |state| {
            let (reader, writer) = match std::io::pipe() {
                Ok(pair) => pair,
                Err(err) => return warn!("clipboard history: {err}"),
            };
            if let Err(err) =
                smithay::wayland::selection::data_device::request_data_device_client_selection(
                    &state.seat,
                    mime,
                    writer.into(),
                )
            {
                return warn!(?err, "clipboard history: could not read the copy");
            }
            crate::clipboard::read_in_background(reader, source_app, reader_tx);
        });
        let _ = seat;
    }

    /// An app pastes what Meridian offers: an item copied again from the
    /// history, or a copy made in an X11 app.
    fn send_selection(
        &mut self,
        ty: smithay::wayland::selection::SelectionTarget,
        mime_type: String,
        fd: std::os::fd::OwnedFd,
        _seat: Seat<Self>,
        offer: &crate::clipboard::Offer,
    ) {
        match offer {
            crate::clipboard::Offer::Text(text) => {
                crate::clipboard::write_in_background(text.clone(), fd);
            }
            crate::clipboard::Offer::Image(bytes) => {
                crate::clipboard::write_bytes_in_background(bytes.clone(), fd);
            }
            crate::clipboard::Offer::X11 => {
                if let Some(xwm) = self.xwm.as_mut() {
                    if let Err(err) =
                        xwm.send_selection(ty, mime_type, fd, self.loop_handle.clone())
                    {
                        warn!(?err, "could not paste from an X11 app");
                    }
                }
            }
        }
    }
}

impl DataDeviceHandler for Meridian {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl ClientDndGrabHandler for Meridian {
    fn started(
        &mut self,
        _source: Option<smithay::reexports::wayland_server::protocol::wl_data_source::WlDataSource>,
        _icon: Option<WlSurface>,
        _seat: Seat<Self>,
    ) {
        self.dragging_data = true;
    }

    fn dropped(&mut self, _target: Option<WlSurface>, _validated: bool, _seat: Seat<Self>) {
        self.dragging_data = false;
        self.cursor_override = None;
        self.queue_redraw();
    }
}
/// Drags the compositor runs itself: files dragged out of Nexus.
impl ServerDndGrabHandler for Meridian {
    fn send(&mut self, mime_type: String, fd: std::os::fd::OwnedFd, _seat: Seat<Self>) {
        self.send_file_drag(&mime_type, fd);
    }

    fn dropped(&mut self, _seat: Seat<Self>) {
        self.file_drag_ended();
    }

    fn cancelled(&mut self, _seat: Seat<Self>) {
        self.file_drag_ended();
        self.file_drag = None;
    }

    fn finished(&mut self, _seat: Seat<Self>) {
        self.file_drag = None;
    }
}

delegate_data_device!(Meridian);

impl PrimarySelectionHandler for Meridian {
    fn primary_selection_state(&self) -> &PrimarySelectionState {
        &self.primary_selection_state
    }
}

delegate_primary_selection!(Meridian);

// ------------------------------------------------------------ screens

impl OutputHandler for Meridian {}
delegate_output!(Meridian);
delegate_viewporter!(Meridian);
delegate_presentation!(Meridian);

// ------------------------------------------------------------ GPU buffers

impl DmabufHandler for Meridian {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf_state
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        dmabuf: Dmabuf,
        notifier: ImportNotifier,
    ) {
        if crate::backend::import_dmabuf(self, &dmabuf) {
            let _ = notifier.successful::<Meridian>();
        } else {
            notifier.failed();
        }
    }
}

delegate_dmabuf!(Meridian);

// ------------------------------------------------------------ screen lock

impl SessionLockHandler for Meridian {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.session_lock_state
    }

    /// The lock program asks to lock. Cover every screen first; the lock is
    /// confirmed once a covered frame has been shown (see `backend`).
    fn lock(&mut self, confirmation: SessionLocker) {
        self.cover_screen(Some(confirmation));
    }

    fn unlock(&mut self) {
        info!("unlocked");
        self.audit.send(meridian_audit::Event::Unlocked);
        self.lock = LockState::Unlocked;
        // The lock screen's last pointer shape must not linger.
        self.cursor_status = CursorImageStatus::default_named();
        self.last_activity = Instant::now();
        self.update_keyboard_focus();
        self.queue_redraw();
    }

    fn new_surface(&mut self, surface: LockSurface, output: wl_output::WlOutput) {
        let Some(output) = Output::from_resource(&output) else {
            return;
        };
        let Some(geo) = self.space.output_geometry(&output) else {
            return;
        };
        surface.with_pending_state(|state| {
            state.size = Some((geo.size.w as u32, geo.size.h as u32).into());
        });
        surface.send_configure();
        match &mut self.lock {
            LockState::Locked { surfaces, .. } => {
                surfaces.insert(output.name(), surface);
            }
            // Surfaces can arrive before the lock is confirmed; they are
            // moved into `Locked` when it is.
            LockState::Locking(_) => {
                self.pending_lock_surfaces.insert(output.name(), surface);
            }
            LockState::Unlocked => {}
        }
        self.update_keyboard_focus();
        self.queue_redraw();
    }
}

delegate_session_lock!(Meridian);

/// Where the pointer is, as a meridian-wm point.
pub fn wm_point(p: smithay::utils::Point<f64, smithay::utils::Logical>) -> meridian_wm::Point {
    meridian_wm::Point::new(p.x.floor() as i32, p.y.floor() as i32)
}
