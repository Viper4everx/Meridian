//! Keyboard, mouse and touchpad.
//!
//! System shortcuts are checked before the app with focus sees a key, so they
//! work even while typing in a text field (blueprint 7.1). Everything else
//! goes to the app under the pointer or with keyboard focus.

use std::time::Instant;

use smithay::backend::input::{
    AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, GestureBeginEvent,
    GestureEndEvent, GestureSwipeUpdateEvent as _, InputBackend, InputEvent, KeyState,
    KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
};
use smithay::input::keyboard::{FilterResult, Keysym, ModifiersState};
use smithay::input::pointer::{
    AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
    GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent,
    GestureSwipeUpdateEvent, GrabStartData, MotionEvent,
};
use smithay::utils::{Logical, Point as SPoint, SERIAL_COUNTER};
use tracing::info;

use meridian_wm::{Action, KeyCombo, Mods, Side, SuperEvent, SwipeResult};

use crate::cursor::Shape;
use crate::deco::{Button, Hit};
use crate::grabs::{resize_shape, MoveGrab, ResizeGrab};
use crate::handlers::wm_point;
use smithay::wayland::session_lock::SessionLocker;

use crate::state::{LockState, Meridian, PressedButton, SessionMode};

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

/// An app surface and where it starts on screen.
type SurfaceAt = (
    smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    SPoint<f64, Logical>,
);
/// Two clicks on a title bar within this time maximize or restore.
const DOUBLE_CLICK_MS: u32 = 400;

/// What a key press turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyAction {
    /// Eaten by Meridian, nothing to do (for example the Super key itself).
    Swallow,
    SuperTap,
    Shortcut(Action),
    /// Ctrl+Alt+F1 to F12: switch to a text console.
    SwitchVt(i32),
}

impl Meridian {
    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        match event {
            InputEvent::Keyboard { event } => self.on_key::<I>(event),
            InputEvent::PointerMotion { event } => {
                let delta = event.delta();
                let pos = self.clamp_to_outputs(self.pointer_location + delta);
                self.pointer_moved(pos, event.time_msec());
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let Some(output) = self.space.outputs().next().cloned() else {
                    return;
                };
                let Some(geo) = self.space.output_geometry(&output) else {
                    return;
                };
                let pos = event.position_transformed(geo.size) + geo.loc.to_f64();
                self.pointer_moved(pos, event.time_msec());
            }
            InputEvent::PointerButton { event } => {
                self.on_button(event.button_code(), event.state(), event.time_msec());
            }
            InputEvent::PointerAxis { event } => self.on_axis::<I>(&event),
            InputEvent::GestureSwipeBegin { event } => {
                self.superkey.other_input();
                if !self.swipe.begin(event.fingers()) {
                    if let Some(p) = self.seat.get_pointer() {
                        p.gesture_swipe_begin(
                            self,
                            &GestureSwipeBeginEvent {
                                serial: SERIAL_COUNTER.next_serial(),
                                time: event.time_msec(),
                                fingers: event.fingers(),
                            },
                        );
                    }
                }
            }
            InputEvent::GestureSwipeUpdate { event } => {
                if self.swipe.is_active() {
                    let d = event.delta();
                    self.swipe.update(d.x, d.y);
                } else if let Some(p) = self.seat.get_pointer() {
                    p.gesture_swipe_update(
                        self,
                        &GestureSwipeUpdateEvent {
                            time: event.time_msec(),
                            delta: event.delta(),
                        },
                    );
                }
            }
            InputEvent::GestureSwipeEnd { event } => {
                if self.swipe.is_active() {
                    match self.swipe.end(event.cancelled()) {
                        SwipeResult::Next => self.run_action(Action::NextDesktop),
                        SwipeResult::Previous => self.run_action(Action::PreviousDesktop),
                        SwipeResult::Up => self.swipe_up(),
                        SwipeResult::Down => self.minimize_all(),
                        SwipeResult::None => {}
                    }
                } else if let Some(p) = self.seat.get_pointer() {
                    p.gesture_swipe_end(
                        self,
                        &GestureSwipeEndEvent {
                            serial: SERIAL_COUNTER.next_serial(),
                            time: event.time_msec(),
                            cancelled: event.cancelled(),
                        },
                    );
                }
            }
            InputEvent::GesturePinchBegin { event } => {
                if let Some(p) = self.seat.get_pointer() {
                    p.gesture_pinch_begin(
                        self,
                        &GesturePinchBeginEvent {
                            serial: SERIAL_COUNTER.next_serial(),
                            time: event.time_msec(),
                            fingers: event.fingers(),
                        },
                    );
                }
            }
            InputEvent::GesturePinchUpdate { event } => {
                use smithay::backend::input::GesturePinchUpdateEvent as _;
                if let Some(p) = self.seat.get_pointer() {
                    p.gesture_pinch_update(
                        self,
                        &GesturePinchUpdateEvent {
                            time: event.time_msec(),
                            delta: event.delta(),
                            scale: event.scale(),
                            rotation: event.rotation(),
                        },
                    );
                }
            }
            InputEvent::GesturePinchEnd { event } => {
                if let Some(p) = self.seat.get_pointer() {
                    p.gesture_pinch_end(
                        self,
                        &GesturePinchEndEvent {
                            serial: SERIAL_COUNTER.next_serial(),
                            time: event.time_msec(),
                            cancelled: event.cancelled(),
                        },
                    );
                }
            }
            InputEvent::GestureHoldBegin { event } => {
                if let Some(p) = self.seat.get_pointer() {
                    p.gesture_hold_begin(
                        self,
                        &GestureHoldBeginEvent {
                            serial: SERIAL_COUNTER.next_serial(),
                            time: event.time_msec(),
                            fingers: event.fingers(),
                        },
                    );
                }
            }
            InputEvent::GestureHoldEnd { event } => {
                if let Some(p) = self.seat.get_pointer() {
                    p.gesture_hold_end(
                        self,
                        &GestureHoldEndEvent {
                            serial: SERIAL_COUNTER.next_serial(),
                            time: event.time_msec(),
                            cancelled: event.cancelled(),
                        },
                    );
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ keyboard

    fn on_key<I: InputBackend>(&mut self, event: I::KeyboardKeyEvent) {
        self.note_activity();
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let code = event.key_code();
        let key_state = event.state();
        let time = event.time_msec();
        let serial = SERIAL_COUNTER.next_serial();
        let action = keyboard.input::<KeyAction, _>(
            self,
            code,
            key_state,
            serial,
            time,
            |state, mods, handle| {
                let sym = handle.modified_sym();
                let latin = handle.raw_latin_sym_or_raw_current_sym().unwrap_or(sym);
                state.filter_key(code.raw(), key_state, mods, sym, latin, time)
            },
        );
        if let Some(action) = action {
            self.run_key_action(action);
        }
    }

    fn filter_key(
        &mut self,
        code: u32,
        key_state: KeyState,
        mods: &ModifiersState,
        sym: Keysym,
        latin: Keysym,
        time: u32,
    ) -> FilterResult<KeyAction> {
        let pressed = key_state == KeyState::Pressed;

        // Text consoles stay reachable in every situation.
        let raw = sym.raw();
        if (Keysym::XF86_Switch_VT_1.raw()..=Keysym::XF86_Switch_VT_12.raw()).contains(&raw) {
            if pressed {
                let vt = (raw - Keysym::XF86_Switch_VT_1.raw() + 1) as i32;
                return FilterResult::Intercept(KeyAction::SwitchVt(vt));
            }
            return FilterResult::Intercept(KeyAction::Swallow);
        }

        // No shortcuts on the sign-in or lock screen.
        if self.mode == SessionMode::Greeter || self.lock.is_locked() {
            self.superkey.reset();
            return FilterResult::Forward;
        }

        // The release of a key whose press was a shortcut.
        if !pressed && self.swallowed_keys.remove(&code) {
            return FilterResult::Intercept(KeyAction::Swallow);
        }

        // The Super key on its own.
        if sym == Keysym::Super_L || sym == Keysym::Super_R {
            if pressed {
                self.superkey.press(time);
                return FilterResult::Intercept(KeyAction::Swallow);
            }
            return match self.superkey.release(time) {
                SuperEvent::Tap => FilterResult::Intercept(KeyAction::SuperTap),
                SuperEvent::None => FilterResult::Intercept(KeyAction::Swallow),
            };
        }

        if !pressed {
            return FilterResult::Forward;
        }
        self.superkey.other_input();

        // The Shortcuts app is recording: the keys go to it.
        if self
            .shortcuts_paused_until
            .is_some_and(|until| std::time::Instant::now() < until)
        {
            return FilterResult::Forward;
        }

        let combo = KeyCombo {
            mods: Mods {
                ctrl: mods.ctrl,
                alt: mods.alt,
                shift: mods.shift,
                logo: mods.logo,
            },
            key: key_name(latin),
        };
        match self.shortcuts.lookup(&combo) {
            Some(action) if action.available() => {
                self.swallowed_keys.insert(code);
                FilterResult::Intercept(KeyAction::Shortcut(action))
            }
            _ => FilterResult::Forward,
        }
    }

    fn run_key_action(&mut self, action: KeyAction) {
        match action {
            KeyAction::Swallow => {}
            KeyAction::SuperTap => self.open_all_apps(),
            KeyAction::Shortcut(action) => self.run_action(action),
            KeyAction::SwitchVt(vt) => crate::backend::switch_vt(self, vt),
        }
    }

    pub fn run_action(&mut self, action: Action) {
        let focused = self.layout.focused();
        match action {
            Action::NextDesktop | Action::PreviousDesktop => {
                let current = self.layout.current_desktop();
                let target = if action == Action::NextDesktop {
                    (current + 1).min(self.layout.desktop_count())
                } else {
                    current.saturating_sub(1).max(1)
                };
                self.switch_to_desktop(target);
            }
            Action::Lock => self.start_lock(),
            Action::SnapLeft | Action::SnapRight => {
                if let Some(id) = focused {
                    let side = if action == Action::SnapLeft {
                        Side::Left
                    } else {
                        Side::Right
                    };
                    let area = self.area_for(id);
                    if self.layout.snap(id, side, area).is_ok() {
                        self.apply(id);
                        self.sync_space();
                    }
                }
            }
            Action::Maximize => {
                if let Some(id) = focused {
                    let area = self.area_for(id);
                    let _ = self.layout.maximize(id, area);
                    self.apply(id);
                    self.sync_space();
                }
            }
            Action::Restore => {
                if let Some(id) = focused {
                    let area = self.area_for(id);
                    let _ = self.layout.restore(id, area);
                    self.apply(id);
                    self.sync_space();
                }
            }
            Action::CloseWindow => {
                if let Some(id) = focused {
                    self.close_window(id);
                }
            }
            Action::Clipboard => self.open_clipboard_menu(),
            Action::AllApps => self.open_all_apps(),
            // The screenshot tool (Milestone 9): works over full-screen
            // apps too, since the compositor takes the picture.
            Action::Screenshot => {
                if !self.lock.is_locked() && self.mode == SessionMode::Desktop {
                    let _ = crate::spawn::spawn(self, "meridian-shell", &["screenshot"]);
                }
            }
            // Universal search (Milestone 9). Starting it again while it is
            // open closes it; the program itself sees to that.
            Action::Search => {
                if !self.lock.is_locked() && self.mode == SessionMode::Desktop {
                    self.ask_panels("search");
                }
            }
            // The Messages drop-down (Milestone 12); pressed again while
            // open, it closes (the program sees to that). 0: no click, so
            // it opens at the right, under the Messages icon's side.
            // Turned off in Appearance Studio (D67): the shortcut does
            // nothing.
            Action::Messages => {
                if !self.lock.is_locked()
                    && self.mode == SessionMode::Desktop
                    && meridian_config::appearance::Appearance::load(true).messages
                {
                    self.ask_panels("messages 0");
                }
            }
            Action::Open(n) => {
                if let Some(opener) = self.shortcuts.opener(n).cloned() {
                    crate::shortcuts::open(self, &opener);
                }
            }
            // The switcher (meridian-shell switcher) is always running; it
            // opens when told.
            Action::WindowSwitcher => {
                let screen = self.pointer_screen();
                self.desktops_bus
                    .send(crate::desktops_bus::Update::OpenSwitcher(screen));
            }
            // The switcher does the same as when scrolling over its button,
            // label included.
            Action::NextWindow | Action::PreviousWindow => {
                if !self.lock.is_locked() && self.mode == SessionMode::Desktop {
                    let step = if action == Action::NextWindow { 1 } else { -1 };
                    let screen = self.pointer_screen();
                    self.desktops_bus
                        .send(crate::desktops_bus::Update::CycleByKeyboard(step, screen));
                }
            }
        }
    }

    /// Blueprint 4.4: tapping Super opens the All apps drawer; tapping it
    /// again closes it. The drawer keeps running between uses (D89): the
    /// compositor starts it hidden and sends it SIGUSR1 to show or hide, so
    /// it opens at once instead of starting from scratch each time.
    pub fn open_all_apps(&mut self) {
        if let Some(drawer) = self.drawer.as_ref() {
            if drawer.is_alive() {
                if self.lock.is_locked() || self.mode != SessionMode::Desktop {
                    drawer.signal("USR2");
                } else {
                    info!("showing or hiding the All apps drawer");
                    drawer.signal("USR1");
                }
                return;
            }
        }
        if self.lock.is_locked() || self.mode != SessionMode::Desktop {
            return;
        }
        info!("starting the All apps drawer");
        self.drawer = crate::spawn::spawn(self, "meridian-shell", &["drawer", "--show"]);
    }

    /// Starts the drawer hidden at the start of the session, so even its
    /// first opening is quick (D89).
    pub fn prestart_drawer(&mut self) {
        if self.drawer.is_none() {
            self.drawer = crate::spawn::spawn(self, "meridian-shell", &["drawer"]);
        }
    }

    /// Starts the helper that keeps Search and the top bar's panels ready,
    /// hidden, at the start of the session (D92).
    pub fn prestart_panels(&mut self) {
        if !self.panels.as_ref().is_some_and(crate::spawn::Running::is_alive) {
            self.panels = crate::spawn::spawn(self, "meridian-shell", &["panels"]);
        }
    }

    /// Asks the panels helper to open (or close) something, through its
    /// socket (see meridian-shell's panels.rs). If it isn't running, the
    /// same request starts it.
    pub fn ask_panels(&mut self, request: &str) {
        use std::io::Write;
        let sent = std::env::var_os("XDG_RUNTIME_DIR")
            .map(|d| std::path::PathBuf::from(d).join("meridian-panels.sock"))
            .and_then(|path| std::os::unix::net::UnixStream::connect(path).ok())
            .is_some_and(|mut s| s.write_all(format!("{request}\n").as_bytes()).is_ok());
        if sent {
            return;
        }
        let words: Vec<&str> = request.split_whitespace().collect();
        let args = if words.first() == Some(&"search") {
            words
        } else {
            [&["panel"], &words[..]].concat()
        };
        self.panels = crate::spawn::spawn(self, "meridian-shell", &args);
    }

    /// After a language change: the drawer and the panels helper keep
    /// running between uses, so they start again to follow it (the top bar
    /// and the switcher are started again by language.rs).
    pub fn restart_residents(&mut self) {
        if let Some(drawer) = self.drawer.take() {
            drawer.close();
        }
        if let Some(panels) = self.panels.take() {
            panels.close();
        }
        self.prestart_drawer();
        self.prestart_panels();
    }

    /// The drawer on the screen, if it is showing: its place, in points.
    pub fn drawer_area(&self) -> Option<smithay::utils::Rectangle<i32, smithay::utils::Logical>> {
        for output in self.space.outputs() {
            let Some(origin) = self.space.output_geometry(output) else {
                continue;
            };
            let map = smithay::desktop::layer_map_for_output(output);
            let geo = map
                .layers()
                .find(|l| l.namespace() == "meridian-drawer")
                .and_then(|l| map.layer_geometry(l));
            drop(map);
            if let Some(geo) = geo {
                return Some(smithay::utils::Rectangle::new(origin.loc + geo.loc, geo.size));
            }
        }
        None
    }

    /// Starts an app for the drawer: on the current desktop (`desktop` 0) or
    /// on the one given, where its first window will open.
    pub fn launch(&mut self, argv: &[String], desktop: u8) {
        if let Some(waiting) = self.waiting_for_x.as_mut() {
            waiting.push((argv.to_vec(), desktop));
            return;
        }
        let Some((program, args)) = argv.split_first() else {
            return;
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let started = crate::spawn::spawn(self, program, &args);
        if let Some(app) = started {
            if (1..=self.layout.desktop_count()).contains(&desktop)
                && desktop != self.layout.current_desktop()
            {
                self.target_desktop.add(app.pid, desktop, Instant::now());
            }
        }
    }

    /// Asks a window's app to close it (native and X11 apps alike).
    pub fn close_window(&mut self, id: meridian_wm::WindowId) {
        let Some(m) = self.managed(id) else { return };
        if let Some(t) = m.window.toplevel() {
            t.send_close();
        } else if let Some(x11) = m.window.x11_surface() {
            let _ = x11.close();
        }
    }

    /// Starts the lock screen program, which then asks to lock.
    pub fn start_lock(&mut self) {
        if self.live_session {
            // The live demo user has no password anyone knows; locking would
            // shut people out of the demonstration.
            info!("lock skipped: live session");
            return;
        }
        if self.lock.is_locked() {
            return;
        }
        let recently = self
            .lock_program_started
            .is_some_and(|t| t.elapsed().as_secs() < 5);
        if !recently {
            self.lock_program_started = Some(Instant::now());
            // The drawer hides first: it stays running, hidden (D89).
            if let Some(drawer) = self.drawer.as_ref() {
                drawer.signal("USR2");
            }
            let _ = crate::spawn::spawn(self, "meridian-greeter", &["lock"]);
        }
    }

    /// Covers every screen at once and starts the lock screen program,
    /// without waiting for the program (used before sleep and when the lid
    /// closes). The program's password field appears when it is ready.
    pub fn lock_now(&mut self) {
        if self.mode != SessionMode::Desktop || self.live_session {
            return;
        }
        let was_locked = self.lock.is_locked();
        self.start_lock();
        if !was_locked {
            self.cover_screen(None);
        }
    }

    /// Locks before sleep; `reply` is answered once a covered picture has
    /// been shown, which lets the computer go to sleep.
    pub fn lock_for_sleep(&mut self, reply: tokio::sync::oneshot::Sender<()>) {
        self.lock_now();
        match &self.lock {
            // Nothing to hide (sign-in screen, live session) or already
            // covered.
            LockState::Unlocked | LockState::Locked { .. } => {
                let _ = reply.send(());
            }
            LockState::Locking(_) => self.sleep_gate.wait(reply),
        }
    }

    /// Hides everything behind the lock cover from the next frame on. The
    /// lock becomes `Locked` once that frame has been shown (render.rs).
    pub fn cover_screen(&mut self, locker: Option<SessionLocker>) {
        info!("locking the screen");
        if !self.lock.is_locked() {
            self.audit.send(meridian_audit::Event::Locked);
        }
        self.superkey.reset();
        if let Some(pointer) = self.seat.get_pointer() {
            // End any drag in progress.
            let serial = SERIAL_COUNTER.next_serial();
            pointer.unset_grab(self, serial, 0);
        }
        self.lock = LockState::Locking(locker);
        self.update_keyboard_focus();
        self.queue_redraw();
    }

    /// Shows desktop `to` (numbered from 1), recording the switch.
    pub fn switch_to_desktop(&mut self, to: u8) {
        let before = self.layout.current_desktop();
        if self.lock.is_locked() || self.layout.switch_desktop(to).is_err() || to == before {
            return;
        }
        self.sync_space();
        self.update_keyboard_focus();
        self.audit
            .send(meridian_audit::Event::DesktopSwitched { to });
    }

    pub fn note_activity(&mut self) {
        self.last_activity = Instant::now();
        self.slept = false;
        if self.screen_dark {
            self.screen_dark = false;
            self.queue_redraw();
        }
    }

    // ------------------------------------------------------------ pointer

    fn clamp_to_outputs(&self, p: SPoint<f64, Logical>) -> SPoint<f64, Logical> {
        if self.space.output_under(p).next().is_some() {
            return p;
        }
        // Outside every screen: move to the nearest point of the nearest one.
        self.space
            .outputs()
            .filter_map(|o| self.space.output_geometry(o))
            .map(|g| {
                let x =
                    p.x.clamp(f64::from(g.loc.x), f64::from(g.loc.x + g.size.w) - 1.0);
                let y =
                    p.y.clamp(f64::from(g.loc.y), f64::from(g.loc.y + g.size.h) - 1.0);
                SPoint::from((x, y))
            })
            .min_by(|a, b| {
                let da = (a.x - p.x).hypot(a.y - p.y);
                let db = (b.x - p.x).hypot(b.y - p.y);
                da.total_cmp(&db)
            })
            .unwrap_or(p)
    }

    /// What is under the pointer: an app surface (to send events to) and/or
    /// a part of a Meridian window frame.
    fn pointer_target(
        &self,
        p: SPoint<f64, Logical>,
    ) -> (Option<SurfaceAt>, Option<(meridian_wm::WindowId, Hit)>) {
        if self.lock.is_locked() {
            return (self.surface_under(p), None);
        }
        if let Some(upper) = self.upper_layer_under(p) {
            return (Some(upper), None);
        }
        match self.frame_hit(p) {
            Some((id, Hit::Client)) => (self.surface_under(p), Some((id, Hit::Client))),
            Some(hit) => (None, Some(hit)),
            None => (self.surface_under(p), None),
        }
    }

    pub fn pointer_moved(&mut self, pos: SPoint<f64, Logical>, time: u32) {
        self.note_activity();
        self.pointer_location = pos;
        self.update_bar_reveal();
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let (under, hit) = self.pointer_target(pos);

        if !pointer.is_grabbed() {
            let old_hover = self.hover;
            self.hover = hit.filter(|(_, h)| !matches!(h, Hit::Client));
            self.cursor_override = match self.hover {
                Some((_, Hit::Resize(edges))) => Some(resize_shape(edges)),
                Some((_, Hit::TitleBar | Hit::Button(_))) => Some(Shape::Arrow),
                _ => None,
            };
            if old_hover != self.hover {
                self.queue_redraw();
            }
        } else if self.dragging_data {
            // Dragging a file or text: nothing on the desktop accepts a drop
            // (blueprint 4.5b), and the pointer says so.
            self.cursor_override = (under.is_none() && hit.is_none()).then_some(Shape::NotAllowed);
            self.queue_redraw();
        }

        pointer.motion(
            self,
            under,
            &MotionEvent {
                location: pos,
                serial: SERIAL_COUNTER.next_serial(),
                time,
            },
        );
        pointer.frame(self);
        // The pointer itself moved: draw it in its new place.
        self.queue_redraw();
    }

    fn on_button(&mut self, button: u32, state: ButtonState, time: u32) {
        self.note_activity();
        self.superkey.other_input();
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let serial = SERIAL_COUNTER.next_serial();
        let pos = self.pointer_location;

        // A click beside the open drawer closes it, as the dimmed screen
        // did when the drawer covered it (D89). The click goes no further.
        if state == ButtonState::Pressed && !pointer.is_grabbed() {
            if let Some(area) = self.drawer_area() {
                if !area.to_f64().contains(pos) {
                    if let Some(drawer) = self.drawer.as_ref() {
                        drawer.signal("USR2");
                    }
                    self.swallow_release = Some(button);
                    return;
                }
            }
        }
        // A click on the film's corner picture opens the media panel again
        // (D105, step 7). The click goes no further.
        if state == ButtonState::Pressed && !pointer.is_grabbed() {
            if let Some(area) = self.pip_area() {
                if area.to_f64().contains(pos) {
                    self.pip_clicked();
                    self.swallow_release = Some(button);
                    return;
                }
            }
        }
        if state == ButtonState::Released && self.swallow_release == Some(button) {
            self.swallow_release = None;
            return;
        }
        if state == ButtonState::Pressed && !pointer.is_grabbed() && !self.lock.is_locked() {
            let (surface, hit) = self.pointer_target(pos);
            // Right-click on the empty desktop: the desktop menu.
            if button == BTN_RIGHT && surface.is_none() && hit.is_none() {
                self.open_desktop_menu(pos);
            }
            if let Some((id, hit)) = hit {
                if self.layout.focused() != Some(id) {
                    let _ = self.layout.focus(id);
                    self.sync_space();
                }
                if button == BTN_LEFT {
                    match hit {
                        Hit::TitleBar => {
                            let here = wm_point(pos);
                            let double = self.last_title_click.is_some_and(|(last_id, t, at)| {
                                last_id == id
                                    && time.wrapping_sub(t) <= DOUBLE_CLICK_MS
                                    && (at.x - here.x).abs() < 6
                                    && (at.y - here.y).abs() < 6
                            });
                            if double {
                                self.last_title_click = None;
                                let area = self.area_for(id);
                                let _ = self.layout.toggle_maximize(id, area);
                                self.apply(id);
                                self.sync_space();
                            } else {
                                self.last_title_click = Some((id, time, here));
                                let start = GrabStartData {
                                    focus: None,
                                    button,
                                    location: pos,
                                };
                                let grab = MoveGrab::new(self, start, id);
                                pointer.set_grab(
                                    self,
                                    grab,
                                    serial,
                                    smithay::input::pointer::Focus::Clear,
                                );
                            }
                        }
                        Hit::Resize(edges) => {
                            let start = GrabStartData {
                                focus: None,
                                button,
                                location: pos,
                            };
                            if let Some(grab) = ResizeGrab::new(self, start, id, edges) {
                                pointer.set_grab(
                                    self,
                                    grab,
                                    serial,
                                    smithay::input::pointer::Focus::Clear,
                                );
                            }
                        }
                        Hit::Button(b) => {
                            self.pressed_button = Some(PressedButton { id, button: b });
                            self.queue_redraw();
                        }
                        Hit::Client => {}
                    }
                }
            }
        }

        if state == ButtonState::Released {
            if let Some(pressed) = self.pressed_button.take() {
                // Buttons act on release, and only if still over the same
                // button, so a press can be cancelled by moving away.
                if self.frame_hit(pos) == Some((pressed.id, Hit::Button(pressed.button))) {
                    self.title_button(pressed.id, pressed.button);
                    // The window may have changed size under the pointer;
                    // update what is highlighted.
                    self.hover = self
                        .frame_hit(pos)
                        .filter(|(_, h)| !matches!(h, Hit::Client));
                }
                self.queue_redraw();
            }
        }

        pointer.button(
            self,
            &ButtonEvent {
                button,
                state,
                serial,
                time,
            },
        );
        pointer.frame(self);
    }

    fn title_button(&mut self, id: meridian_wm::WindowId, button: Button) {
        match button {
            Button::Close => self.close_window(id),
            Button::Maximize => {
                let area = self.area_for(id);
                let _ = self.layout.toggle_maximize(id, area);
                self.apply(id);
                self.sync_space();
            }
            // The expanded Messages window never sits minimized in the
            // switcher: it closes and the drop-down opens instead (D40).
            Button::Minimize
                if self
                    .managed(id)
                    .is_some_and(|m| crate::deco::is_messages(&m.app)) =>
            {
                self.close_window(id);
                self.ask_panels("messages 0");
            }
            Button::Minimize => {
                let _ = self.layout.minimize(id);
                self.sync_space();
            }
            Button::SendTo => {
                // The menu opens under the button.
                let style = self.managed(id).map(|m| self.style_of(m));
                let at = self.layout.get(id).map(|r| r.frame).map(|f| {
                    let (sx, th) = match style {
                        Some(s) => (
                            crate::deco::send_to_x(
                                f.w,
                                s.border(),
                                s.button_inset,
                                s.minimize_only,
                                s.rtl,
                                s.layout,
                            ),
                            s.title_h(),
                        ),
                        None => (
                            (f.w - crate::deco::BUTTON_W) / 2,
                            self.window_layout.title_h,
                        ),
                    };
                    SPoint::<f64, Logical>::from((
                        f64::from(f.x + sx + crate::deco::BUTTON_W / 2 - 90),
                        f64::from(f.y + th),
                    ))
                });
                if let Some(at) = at {
                    self.open_send_menu(id, at);
                }
            }
        }
    }

    fn on_axis<I: InputBackend>(&mut self, event: &I::PointerAxisEvent) {
        self.note_activity();
        self.superkey.other_input();
        let source = event.source();
        let amount = |axis| {
            event
                .amount(axis)
                .unwrap_or_else(|| event.amount_v120(axis).unwrap_or(0.0) * 15.0 / 120.0)
        };
        let mut frame = AxisFrame::new(event.time_msec()).source(source);
        for axis in [Axis::Horizontal, Axis::Vertical] {
            let value = amount(axis);
            if value != 0.0 {
                frame = frame.value(axis, value);
                if let Some(discrete) = event.amount_v120(axis) {
                    frame = frame.v120(axis, discrete as i32);
                }
            }
            if source == AxisSource::Finger && event.amount(axis) == Some(0.0) {
                frame = frame.stop(axis);
            }
        }
        if let Some(pointer) = self.seat.get_pointer() {
            pointer.axis(self, frame);
            pointer.frame(self);
        }
    }

    /// A top or overlay panel under the pointer (they sit above windows).
    /// Blueprint 4.9: over a full-screen app, the top bar comes back when
    /// the pointer reaches the top edge, and goes again once the pointer
    /// leaves the bar.
    pub fn update_bar_reveal(&mut self) {
        let p = self.pointer_location;
        let revealed = if self.layout.full_screen_in_front().is_none() {
            false
        } else {
            let screen = self.screen_at(p);
            let from_top = p.y - f64::from(screen.y);
            // The bar's height: where the usable area starts.
            let bar = f64::from(self.area_at(p).y - screen.y).max(1.0);
            from_top < 1.0 || (self.bar_revealed && from_top < bar)
        };
        if revealed != self.bar_revealed {
            self.bar_revealed = revealed;
            self.queue_redraw();
        }
    }

    pub fn upper_layer_under(&self, p: SPoint<f64, Logical>) -> Option<SurfaceAt> {
        use smithay::desktop::{layer_map_for_output, WindowSurfaceType};
        let output = self.output_at(p)?;
        let output_geo = self.space.output_geometry(&output)?;
        let layers = layer_map_for_output(&output);
        let local = p - output_geo.loc.to_f64();
        for &kind in self.layers_above_windows() {
            if let Some(layer) = layers.layer_under(kind, local) {
                let geo = layers.layer_geometry(layer)?;
                if let Some((surface, loc)) =
                    layer.surface_under(local - geo.loc.to_f64(), WindowSurfaceType::ALL)
                {
                    return Some((surface, (loc + geo.loc + output_geo.loc).to_f64()));
                }
            }
        }
        None
    }
}

/// The lowercase name of a key, as used in shortcut tables ("right", "l").
fn key_name(sym: Keysym) -> String {
    smithay::input::keyboard::xkb::keysym_get_name(sym).to_ascii_lowercase()
}

#[cfg(test)]
mod layout_tests {
    //! Blueprint 7.1: defaults must not clash with AltGr characters on common
    //! international layouts. Each default's key must be on the first level
    //! (no AltGr, no Shift) of US, French AZERTY and German QWERTZ, read
    //! from the real layout files.
    use smithay::input::keyboard::xkb;

    fn first_level_keys(layout: &str) -> Vec<String> {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(
            &context,
            "",
            "pc105",
            layout,
            "",
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .unwrap_or_else(|| panic!("layout {layout} missing (xkb-data)"));
        let mut names = Vec::new();
        for code in keymap.min_keycode().raw()..=keymap.max_keycode().raw() {
            let code = xkb::Keycode::new(code);
            for sym in keymap.key_get_syms_by_level(code, 0, 0) {
                names.push(super::key_name(*sym));
            }
        }
        names
    }

    #[test]
    fn the_check_can_fail() {
        // "[" needs AltGr on French and German keyboards, not on US ones.
        assert!(first_level_keys("us").contains(&"bracketleft".to_string()));
        assert!(!first_level_keys("fr").contains(&"bracketleft".to_string()));
        assert!(!first_level_keys("de").contains(&"bracketleft".to_string()));
    }

    #[test]
    fn defaults_need_no_altgr_on_us_french_and_german_keyboards() {
        for layout in ["us", "fr", "de"] {
            let keys = first_level_keys(layout);
            for c in meridian_wm::shortcuts::CATALOGUE {
                let combo: meridian_wm::KeyCombo =
                    c.default.parse().unwrap_or_else(|e| panic!("{e}"));
                assert!(
                    keys.contains(&combo.key),
                    "{} ({}) needs AltGr or is missing on the {layout} layout",
                    c.name,
                    c.default
                );
            }
        }
    }
}
