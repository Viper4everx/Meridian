//! Older X11 apps (VLC 3, and apps people install), through XWayland: a
//! small X server that shows each X11 window as a Wayland surface. Your
//! answer to question B8; see docs/decisions.md D22.
//!
//! Ordinary X11 windows get the same treatment as native ones: a place in
//! the layout, Meridian's frame and title bar, focus, desktops. X11 pop-ups
//! (menus, tooltips: "override-redirect" windows) place themselves; they
//! are drawn on top of the windows, without a frame.

use std::process::Stdio;
use std::time::Duration;

use smithay::desktop::Window;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::LoopHandle;
use std::os::fd::OwnedFd;

use smithay::utils::{Logical, Rectangle};
use smithay::wayland::selection::data_device::{
    clear_data_device_selection, request_data_device_client_selection, set_data_device_selection,
};
use smithay::wayland::selection::SelectionTarget;
use smithay::wayland::xwayland_shell::{XWaylandShellHandler, XWaylandShellState};
use smithay::xwayland::xwm::{Reorder, ResizeEdge, WmWindowProperty, X11Window, XwmId};
use smithay::xwayland::{X11Surface, X11Wm, XWayland, XWaylandEvent, XwmHandler};
use tracing::{info, warn};

use crate::state::Meridian;

/// How long apps wait for XWayland at most.
const X_START_WAIT: Duration = Duration::from_secs(10);

/// Starts the apps that were asked for while XWayland was starting.
fn start_waiting_apps(state: &mut Meridian) {
    for (argv, desktop) in state.waiting_for_x.take().unwrap_or_default() {
        state.launch(&argv, desktop);
    }
}

/// Starts XWayland. When it is ready, apps started by Meridian get
/// `DISPLAY` so X11 apps find it.
pub fn start(handle: &LoopHandle<'static, Meridian>, state: &mut Meridian) {
    let spawned = XWayland::spawn(
        &state.display_handle,
        None,
        std::iter::empty::<(String, String)>(),
        true,
        Stdio::null(),
        Stdio::null(),
        |_| (),
    );
    let (xwayland, client) = match spawned {
        Ok(started) => started,
        Err(err) => return warn!("X11 apps will not open: XWayland did not start: {err}"),
    };
    // Apps asked for until XWayland is ready wait for it (at most
    // X_START_WAIT, in case it never gets there).
    state.waiting_for_x = Some(Vec::new());
    let _ = handle.insert_source(Timer::from_duration(X_START_WAIT), |_, _, state| {
        if state.waiting_for_x.is_some() {
            warn!("XWayland is slow to start; opening waiting apps anyway");
            start_waiting_apps(state);
        }
        TimeoutAction::Drop
    });
    let inserted = handle.insert_source(xwayland, move |event, _, state| match event {
        XWaylandEvent::Ready {
            x11_socket,
            display_number,
        } => match X11Wm::start_wm(state.loop_handle.clone(), x11_socket, client.clone()) {
            Ok(wm) => {
                info!(display = display_number, "X11 apps ready (XWayland)");
                state.xwm = Some(wm);
                state.x_display = Some(display_number);
                start_waiting_apps(state);
                // Programs started by systemd (not by Meridian) see it too.
                // On its own thread: systemctl waits for systemd, and
                // systemd may be waiting for this compositor to report
                // ready; waiting here would freeze both.
                std::thread::spawn(move || {
                    let _ = std::process::Command::new("systemctl")
                        .args([
                            "--user",
                            "--no-block",
                            "set-environment",
                            &format!("DISPLAY=:{display_number}"),
                        ])
                        .status();
                });
            }
            Err(err) => {
                warn!("X11 window manager did not start: {err}");
                start_waiting_apps(state);
            }
        },
        XWaylandEvent::Error => {
            warn!("XWayland stopped while starting");
            start_waiting_apps(state);
        }
    });
    if let Err(err) = inserted {
        warn!("X11 apps will not open: {err}");
    }
}

impl Meridian {
    /// The managed window showing this X11 window, if any.
    fn id_for_x11(&self, x11: &X11Surface) -> Option<meridian_wm::WindowId> {
        self.windows
            .iter()
            .find(|m| m.window.x11_surface() == Some(x11))
            .map(|m| m.id)
    }

    /// An X11 window closed or hid itself.
    fn x11_gone(&mut self, x11: &X11Surface) {
        self.x11_popups.retain(|p| p != x11);
        self.unmapped.retain(|w| w.x11_surface() != Some(x11));
        if let Some(id) = self.id_for_x11(x11) {
            self.close_managed(id);
        }
        self.queue_redraw();
    }
}

impl XWaylandShellHandler for Meridian {
    fn xwayland_shell_state(&mut self) -> &mut XWaylandShellState {
        &mut self.xwayland_shell_state
    }
}

impl XwmHandler for Meridian {
    /// An X11 app said which window a dialog belongs to (or changed it).
    fn property_notify(&mut self, _xwm: XwmId, _window: X11Surface, property: WmWindowProperty) {
        match property {
            WmWindowProperty::TransientFor => {
                self.update_parents();
                self.sync_space();
            }
            WmWindowProperty::Title => self.publish_windows(),
            _ => {}
        }
    }

    #[allow(clippy::expect_used)]
    fn xwm_state(&mut self, _xwm: XwmId) -> &mut X11Wm {
        // Smithay only calls this while the window manager runs, and it is
        // stored before it starts receiving events.
        self.xwm.as_mut().expect("X11 window manager is running")
    }

    fn new_window(&mut self, _xwm: XwmId, _window: X11Surface) {}

    fn new_override_redirect_window(&mut self, _xwm: XwmId, _window: X11Surface) {}

    fn map_window_request(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Err(err) = window.set_mapped(true) {
            return warn!("X11 window: {err}");
        }
        let window = Window::new_x11_window(window);
        if self.mode == crate::state::SessionMode::Desktop {
            self.map_new_window(window);
        }
    }

    fn mapped_override_redirect_window(&mut self, _xwm: XwmId, window: X11Surface) {
        if !self.x11_popups.contains(&window) {
            self.x11_popups.push(window);
        }
        self.queue_redraw();
    }

    fn unmapped_window(&mut self, _xwm: XwmId, window: X11Surface) {
        if !window.is_override_redirect() {
            let _ = window.set_mapped(false);
        }
        self.x11_gone(&window);
    }

    fn destroyed_window(&mut self, _xwm: XwmId, window: X11Surface) {
        self.x11_gone(&window);
    }

    fn configure_request(
        &mut self,
        _xwm: XwmId,
        window: X11Surface,
        _x: Option<i32>,
        _y: Option<i32>,
        w: Option<u32>,
        h: Option<u32>,
        _reorder: Option<Reorder>,
    ) {
        match self.id_for_x11(&window) {
            // Meridian decides where windows go; a floating window may
            // choose its own size, within the rules.
            Some(id) => {
                if let (Some(w), Some(h)) = (w, h) {
                    self.x11_wants_size(id, w as i32, h as i32);
                }
                self.apply(id);
            }
            // Not shown yet: grant the size, the place is chosen on mapping.
            None => {
                let mut geo = window.geometry();
                if let Some(w) = w {
                    geo.size.w = w as i32;
                }
                if let Some(h) = h {
                    geo.size.h = h as i32;
                }
                let _ = window.configure(geo);
            }
        }
    }

    fn configure_notify(
        &mut self,
        _xwm: XwmId,
        _window: X11Surface,
        _geometry: Rectangle<i32, Logical>,
        _above: Option<X11Window>,
    ) {
        self.queue_redraw();
    }

    fn maximize_request(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Some(id) = self.id_for_x11(&window) {
            let area = self.area_for(id);
            let _ = self.layout.maximize(id, area);
            self.apply(id);
            self.sync_space();
        }
    }

    fn fullscreen_request(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Some(id) = self.id_for_x11(&window) {
            self.set_full_screen(id, true);
        }
    }

    fn unfullscreen_request(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Some(id) = self.id_for_x11(&window) {
            self.set_full_screen(id, false);
        }
    }

    fn unmaximize_request(&mut self, _xwm: XwmId, window: X11Surface) {
        if let Some(id) = self.id_for_x11(&window) {
            let area = self.area_for(id);
            let _ = self.layout.restore(id, area);
            self.apply(id);
            self.sync_space();
        }
    }

    // ---- the clipboard, shared with Wayland apps

    fn allow_selection_access(&mut self, _xwm: XwmId, _selection: SelectionTarget) -> bool {
        true
    }

    /// An X11 app wants to paste what a Wayland app copied.
    fn send_selection(
        &mut self,
        _xwm: XwmId,
        selection: SelectionTarget,
        mime_type: String,
        fd: OwnedFd,
    ) {
        if selection == SelectionTarget::Clipboard {
            if let Err(err) = request_data_device_client_selection(&self.seat, mime_type, fd) {
                warn!(?err, "could not paste into an X11 app");
            }
        }
    }

    /// An X11 app copied something: Wayland apps can paste it.
    fn new_selection(&mut self, _xwm: XwmId, selection: SelectionTarget, mime_types: Vec<String>) {
        if selection == SelectionTarget::Clipboard {
            set_data_device_selection(
                &self.display_handle,
                &self.seat,
                mime_types,
                crate::clipboard::Offer::X11,
            );
        }
    }

    fn cleared_selection(&mut self, _xwm: XwmId, selection: SelectionTarget) {
        if selection == SelectionTarget::Clipboard {
            clear_data_device_selection(&self.display_handle, &self.seat);
        }
    }

    // Moving and resizing go through Meridian's own title bar and edges.
    fn resize_request(
        &mut self,
        _xwm: XwmId,
        _window: X11Surface,
        _button: u32,
        _edge: ResizeEdge,
    ) {
    }

    fn move_request(&mut self, _xwm: XwmId, _window: X11Surface, _button: u32) {}
}

smithay::delegate_xwayland_shell!(Meridian);
