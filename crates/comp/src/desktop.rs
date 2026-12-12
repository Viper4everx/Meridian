//! The desktop surface (Milestone 6): the right-click menu's actions, the
//! clipboard history, Send to desktop. The menus themselves are drawn by
//! `meridian-shell`; they ask for these actions over D-Bus
//! (desktops_bus.rs).

use std::sync::Arc;
use std::time::Duration;

use meridian_wm::WindowId;
use smithay::backend::input::KeyState;
use smithay::input::keyboard::{FilterResult, Keycode};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::utils::{Logical, Point as SPoint, SERIAL_COUNTER};
use smithay::wayland::selection::data_device::set_data_device_selection;
use tracing::{info, warn};

use crate::clipboard::{Offer, TEXT_TYPES};
use crate::desktops_bus::Update;
use crate::state::{Meridian, SessionMode};

/// Linux key numbers (evdev) plus 8, as keyboards report them.
const KEY_LEFTCTRL: u32 = 29 + 8;
const KEY_LEFTSHIFT: u32 = 42 + 8;
const KEY_X: u32 = 45 + 8;
const KEY_C: u32 = 46 + 8;
const KEY_V: u32 = 47 + 8;

/// Terminals: Ctrl+C stops a program there, so copying and pasting use
/// Ctrl+Shift+C / Ctrl+Shift+V (your answer, D74). Known terminal app ids.
const TERMINALS: [&str; 12] = [
    "foot",
    "footclient",
    "org.codeberg.dnkl.foot",
    "kitty",
    "alacritty",
    "org.wezfurlong.wezterm",
    "com.mitchellh.ghostty",
    "org.gnome.console",
    "org.gnome.terminal",
    "org.gnome.ptyxis",
    "org.kde.konsole",
    "xterm",
];

pub fn is_terminal(app: &str) -> bool {
    let app = app.to_ascii_lowercase();
    TERMINALS.contains(&app.as_str())
}

/// The keys for Cut / Copy / Paste in an app: (key, with Shift).
/// Terminals can't cut, so Cut copies there.
pub fn edit_keys(action: &str, terminal: bool) -> Option<(u32, bool)> {
    let key = match (action, terminal) {
        ("cut", false) => KEY_X,
        ("copy", _) | ("cut", true) => KEY_C,
        ("paste", _) => KEY_V,
        _ => return None,
    };
    Some((key, terminal))
}

/// How long to wait for a menu to close before giving the window back its
/// keyboard, so the key press reaches the window and not the menu.
const MENU_CLOSE_WAIT: Duration = Duration::from_millis(250);
/// Pause between giving a window the keyboard and pressing keys for it.
const FOCUS_SETTLE: Duration = Duration::from_millis(120);
/// How long the pressed keys are held.
const KEY_HOLD: Duration = Duration::from_millis(40);

impl Meridian {
    /// Starts one of the shell's menus at a point, closing any menu already
    /// open (only one at a time).
    fn open_menu(&mut self, args: &[&str]) {
        if let Some(menu) = self.menu.take() {
            if menu.is_alive() {
                menu.close();
            }
        }
        if self.lock.is_locked() || self.mode != SessionMode::Desktop {
            return;
        }
        // Remember the window Cut, Copy and Paste would act on.
        self.edit_target = self.layout.focused();
        self.publish_menu_state();
        self.menu = crate::spawn::spawn(self, "meridian-shell", args);
    }

    fn at(p: SPoint<f64, Logical>) -> (String, String) {
        (
            (p.x.round() as i32).to_string(),
            (p.y.round() as i32).to_string(),
        )
    }

    /// Right-click on the empty desktop.
    pub fn open_desktop_menu(&mut self, p: SPoint<f64, Logical>) {
        let (x, y) = Self::at(p);
        self.open_menu(&["desktop-menu", &x, &y]);
    }

    /// Ctrl+Alt+V: the clipboard history at the pointer.
    pub fn open_clipboard_menu(&mut self) {
        let (x, y) = Self::at(self.pointer_location);
        self.open_menu(&["clipboard", &x, &y]);
    }

    /// The Send to desktop button of window `id`, pressed at `p`.
    pub fn open_send_menu(&mut self, id: WindowId, p: SPoint<f64, Logical>) {
        let (x, y) = Self::at(p);
        let window = id.raw().to_string();
        self.open_menu(&["send-menu", &x, &y, &window]);
    }

    /// What the desktop menu shows: "Show windows" or "Show desktop", and
    /// whether Cut, Copy and Paste are possible.
    pub fn publish_menu_state(&mut self) {
        let shown = self.layout.desktop_shown();
        let has_windows = self.layout.focused().is_some();
        self.desktops_bus.publish_menu(shown, has_windows);
    }

    /// The history, for the clipboard menu.
    pub fn publish_clipboard(&mut self) {
        let items = self
            .clipboard
            .items()
            .map(|i| (i.text.clone(), i.source.clone()))
            .collect();
        self.desktops_bus.send(Update::Clipboard(items));
    }

    /// Cut, Copy or Paste for the window used before the menu opened: once
    /// the menu has closed, that window gets the keyboard back and Ctrl+X /
    /// Ctrl+C / Ctrl+V is pressed for it (Ctrl+Shift+C / V in a terminal).
    pub fn edit_last_window(&mut self, action: &str) {
        let Some(target) = self.edit_target else {
            return;
        };
        let terminal = self.managed(target).is_some_and(|m| is_terminal(&m.app));
        let Some((key, shift)) = edit_keys(action, terminal) else {
            return;
        };
        let timer = Timer::from_duration(MENU_CLOSE_WAIT);
        let inserted = self.loop_handle.insert_source(timer, move |_, _, state| {
            if state.layout.get(target).is_some() && !state.lock.is_locked() {
                let _ = state.layout.focus(target);
                state.sync_space();
                // Give the app a moment to notice it has the keyboard again
                // (Brave ignores keys that arrive together with the focus),
                // then press the keys.
                let press = Timer::from_duration(FOCUS_SETTLE);
                let _ = state.loop_handle.insert_source(press, move |_, _, state| {
                    if state.layout.focused() == Some(target) && !state.lock.is_locked() {
                        state.ctrl_key(key, shift, KeyState::Pressed);
                        let release = Timer::from_duration(KEY_HOLD);
                        let _ = state
                            .loop_handle
                            .insert_source(release, move |_, _, state| {
                                state.ctrl_key(key, shift, KeyState::Released);
                                TimeoutAction::Drop
                            });
                    }
                    TimeoutAction::Drop
                });
            }
            TimeoutAction::Drop
        });
        if let Err(err) = inserted {
            warn!("could not {action}: {err}");
        }
    }

    /// Presses (Ctrl, Shift if asked, then `key`) or releases them in the
    /// opposite order, for the focused window.
    fn ctrl_key(&mut self, key: u32, shift: bool, state: KeyState) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let mut order = vec![KEY_LEFTCTRL];
        if shift {
            order.push(KEY_LEFTSHIFT);
        }
        order.push(key);
        if state == KeyState::Released {
            order.reverse();
        }
        for code in order {
            let time = self.start_time.elapsed().as_millis() as u32;
            let serial = SERIAL_COUNTER.next_serial();
            keyboard.input::<(), _>(self, Keycode::new(code), state, serial, time, |_, _, _| {
                FilterResult::Forward
            });
        }
    }

    /// The window switcher's list for the current desktop and the counts
    /// per desktop, sent when they change.
    pub fn publish_windows(&mut self) {
        let focused = self.layout.focused().map(|id| self.main_window_of(id));
        let windows: Vec<crate::desktops_bus::WindowInfo> = self
            .layout
            .listed_on(self.layout.current_desktop())
            .into_iter()
            .filter_map(|id| {
                let record = self.layout.get(id)?;
                let m = self.managed(id)?;
                // The expanded Messages window is never listed (D40).
                if crate::deco::is_messages(&m.app) {
                    return None;
                }
                Some((
                    id.raw(),
                    window_title(&m.window),
                    m.app.clone(),
                    focused == Some(id),
                    record.minimized,
                    record.placement == meridian_wm::Placement::Maximized,
                ))
            })
            .collect();
        let counts = (1..=self.layout.desktop_count())
            .map(|d| {
                let n = self
                    .layout
                    .listed_on(d)
                    .into_iter()
                    .filter(|id| {
                        self.managed(*id)
                            .is_none_or(|m| !crate::deco::is_messages(&m.app))
                    })
                    .count();
                u8::try_from(n).unwrap_or(u8::MAX)
            })
            .collect();
        self.desktops_bus.publish_windows(windows, counts);
    }

    /// A dialog's main window (or the window itself).
    fn main_window_of(&self, mut id: WindowId) -> WindowId {
        for _ in 0..self.windows.len() {
            match self.layout.get(id).and_then(|r| r.parent) {
                Some(parent) => id = parent,
                None => break,
            }
        }
        id
    }

    /// Switcher: bring a window to the front (restoring it if minimized).
    pub fn activate_window(&mut self, window: u64) {
        if self.layout.focus(WindowId::from_raw(window)).is_ok() {
            self.sync_space();
        }
    }

    /// Switcher: Maximize / Restore size.
    pub fn toggle_maximize_window(&mut self, window: u64) {
        let id = WindowId::from_raw(window);
        let area = self.area_for(id);
        if self.layout.toggle_maximize(id, area).is_ok() {
            self.apply(id);
            self.sync_space();
        }
    }

    /// Switcher: scrolling over the button.
    pub fn cycle_windows(&mut self, step: i32) {
        if self.layout.cycle(step).is_some() {
            self.sync_space();
        }
    }

    pub fn toggle_show_desktop(&mut self) {
        if self.layout.desktop_shown() {
            self.layout.show_windows();
        } else {
            self.layout.show_desktop();
        }
        self.sync_space();
    }

    /// Three-finger swipe down: every window is minimized (the desktop
    /// shows). Swiping up brings them back, arranged.
    pub fn minimize_all(&mut self) {
        if !self.layout.desktop_shown() {
            self.layout.show_desktop();
            self.sync_space();
        }
    }

    /// Three-finger swipe up: the windows arranged into tiles (windows
    /// minimized by a swipe down come back first).
    pub fn swipe_up(&mut self) {
        if self.layout.desktop_shown() {
            self.layout.show_windows();
        }
        self.arrange_windows();
    }

    pub fn arrange_windows(&mut self) {
        let area = self.area_at(self.pointer_location);
        let ids: Vec<WindowId> = self.layout.visible().map(|r| r.id).collect();
        self.layout.arrange(area);
        for id in ids {
            self.apply(id);
        }
        self.sync_space();
    }

    /// Send to desktop: the window moves, and that desktop's pill pulses.
    pub fn send_window(&mut self, window: u64, desktop: u8) {
        let id = WindowId::from_raw(window);
        if self.managed(id).is_none() {
            return;
        }
        if self.layout.get(id).is_some_and(|r| r.desktop == desktop) {
            return;
        }
        if self.layout.send_to_desktop(id, desktop).is_ok() {
            info!(desktop, "window sent to another desktop");
            self.desktops_bus.send(Update::WindowArrived { desktop });
            self.sync_space();
        }
    }

    /// Copies text from Meridian itself (Search's answers, D96): it goes
    /// to the top of the history and is offered as the clipboard.
    pub fn copy_text(&mut self, text: String) {
        if self.clipboard.add(text, "Search".into()) {
            self.recopy(0);
        }
    }

    /// Copies a history item again: Meridian offers it as the clipboard.
    pub fn recopy(&mut self, index: usize) {
        let Some(item) = self.clipboard.promote(index) else {
            return;
        };
        let text: Arc<str> = Arc::from(item.text.as_str());
        let types: Vec<String> = TEXT_TYPES.iter().map(|t| (*t).to_string()).collect();
        set_data_device_selection(
            &self.display_handle,
            &self.seat,
            types.clone(),
            Offer::Text(text),
        );
        // X11 apps can paste it too.
        if let Some(xwm) = self.xwm.as_mut() {
            let _ = xwm.new_selection(
                smithay::wayland::selection::SelectionTarget::Clipboard,
                Some(types),
            );
        }
        self.publish_clipboard();
    }
}

/// A window's title (Wayland and X11 apps alike).
pub fn window_title(window: &smithay::desktop::Window) -> String {
    if let Some(x11) = window.x11_surface() {
        return x11.title();
    }
    window
        .toplevel()
        .map(|t| {
            smithay::wayland::compositor::with_states(t.wl_surface(), |states| {
                states
                    .data_map
                    .get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()
                    .and_then(|d| d.lock().ok().and_then(|d| d.title.clone()))
                    .unwrap_or_default()
            })
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminals_get_ctrl_shift() {
        assert!(is_terminal("foot"));
        assert!(is_terminal("org.gnome.Console"));
        assert!(!is_terminal("brave-browser"));
        assert_eq!(edit_keys("copy", false), Some((KEY_C, false)));
        assert_eq!(edit_keys("paste", true), Some((KEY_V, true)));
        // Terminals can't cut: Cut copies.
        assert_eq!(edit_keys("cut", true), Some((KEY_C, true)));
        assert_eq!(edit_keys("cut", false), Some((KEY_X, false)));
        assert_eq!(edit_keys("other", false), None);
    }
}
