//! The floating window switcher (blueprint 4.7, Milestone 7): a round button
//! that is always on screen and shows the current desktop's windows.
//!
//! One layer surface that changes shape:
//!
//! * **closed**: 76 × 76 px around the button, so it never blocks clicks on
//!   windows;
//! * **label**: a little wider, for "Title, 3 of 6" while scrolling;
//! * **full screen** (transparent) while the switcher is open or the button
//!   is held, so the panel, menus and dragging can go anywhere.
//!
//! The rules (placement, navigation, colours) live in `switcher_logic.rs`.
//! See docs/architecture/milestone-7.md.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use futures_util::StreamExt;
use iced::widget::{button, container, image, mouse_area, pin, row, stack, text, Column, Space};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Point, Size, Subscription, Task,
    Theme,
};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings};
use iced_layershell::to_layer_message;

use crate::apps::{self, App};
use crate::desktop_menu::one_line;
use crate::style::Look;
use crate::switcher_logic::{
    self as logic, cycle_label, desktop_label, Key, Level, MenuItem, Nav, Outcome, Pt, Rgb, Spot,
    Sz, BUTTON, SURFACE, TILE,
};
use crate::symbols::{self, Symbol};

// Each part lives in its own file (named after it).
mod dbus;
mod spot;
mod drawing;
mod shapes;
mod update;
mod views;

use dbus::*;
use spot::*;
use drawing::*;
use shapes::*;
use update::*;
use views::*;

const BUS_NAME: &str = "org.meridian.Compositor";
const PATH: &str = "/org/meridian/Desktops";
const INTERFACE: &str = "org.meridian.Desktops1";

const PANEL_W: f32 = 340.0;
const TITLE_H: f32 = 30.0;
const ROW_H: f32 = 34.0;
const MENU_W: f32 = 210.0;
const MENU_ROW_H: f32 = 32.0;
const DESK_W: f32 = 220.0;
const LIST_TILE: u32 = 22;
const LABEL_H: f32 = 32.0;
/// How long the scroll label stays.
const LABEL_TIME: Duration = Duration::from_millis(1500);
/// How long "Nothing open on this desktop" stays (longer: on a slow
/// computer drawing the panel takes part of that time).
const NOTHING_TIME: Duration = Duration::from_millis(2500);
/// How far the pointer must move before a press becomes a drag.
const DRAG_START: f32 = 5.0;

/// (id, title, app, focused, minimized, maximized), from the compositor.
type WindowInfo = (u64, String, String, bool, bool, bool);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    List,
    Icons,
}

#[derive(Debug, Clone, PartialEq)]
enum Shape {
    /// Only the button (also at start, before the screen size is known).
    Closed,
    /// The button and the scroll label beside it.
    Label(String),
    /// The whole screen.
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Pointer {
    Idle,
    /// The button is held; `grab` is the pointer's offset from its centre.
    Pressed {
        start: Pt,
        grab: Pt,
        was_open: bool,
    },
    Dragging {
        grab: Pt,
    },
}

struct Switcher {
    look: Look,
    rtl: bool,
    accent: Rgb,
    screen: Sz,
    /// The screen size is known (the surface has been full screen once).
    measured: bool,
    /// The surface has really become full screen (the compositor answered).
    /// Until then pointer positions are still measured from the small
    /// surface's corner and must not be mistaken for a drag.
    full_ready: bool,
    /// While the mouse button is held, the compositor keeps measuring the
    /// pointer from where the surface's corner was when the press began
    /// (a held button keeps its surface). This is that corner.
    press_origin: Pt,
    spot: Spot,
    shape: Shape,
    open: bool,
    pointer: Pointer,
    /// The pointer, in the surface's own coordinates.
    cursor: Pt,
    style: Style,
    button_rgb: Rgb,
    icon_rgb: Rgb,
    button_image: Option<image::Handle>,
    windows: Vec<WindowInfo>,
    counts: Vec<u8>,
    current_desktop: u8,
    nav: Nav,
    /// "Nothing open on this desktop" is showing.
    nothing: bool,
    /// Counts label and fold-away timers, so an old timer does nothing.
    timer: u64,
    /// Scroll on a touchpad comes in small steps; they add up here.
    scroll: f32,
    apps: Vec<App>,
    tiles: RefCell<HashMap<(String, u32), image::Handle>>,
    symbols: RefCell<HashMap<(Symbol, bool), image::Handle>>,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    /// Appearance Studio changed the look.
    Restyle,
    Resized(Size),
    Desktop(u8),
    Windows(Vec<WindowInfo>, Vec<u8>),
    /// Super+M.
    OpenByKeyboard,
    /// The next/previous window shortcut (+1 or -1).
    CycleBy(i32),
    ButtonPressed,
    Moved(Point),
    Released,
    Scrolled(iced::mouse::ScrollDelta),
    Key(Key),
    /// The keyboard or pointer is on row `n` of the list.
    Hover(usize),
    Activate(usize),
    /// Right-click on a window: its menu.
    OpenMenu(usize),
    MenuHover(usize),
    MenuPick(MenuItem),
    DeskHover(usize),
    DeskPick(usize),
    Background,
    Timer(u64),
    Nothing,
}

fn subscription(_: &Switcher) -> Subscription<Message> {
    let keys = iced::event::listen_with(|event, _status, _window| {
        use iced::keyboard::{key::Named, Event, Key as K};
        use iced::mouse::{Button, Event as Mouse};
        match event {
            iced::Event::Keyboard(Event::KeyPressed {
                key: K::Named(named),
                ..
            }) => {
                // Right is "forward" here; update() swaps it for
                // right-to-left languages.
                let key = match named {
                    Named::ArrowUp => Key::Up,
                    Named::ArrowDown => Key::Down,
                    Named::ArrowRight => Key::Forward,
                    Named::ArrowLeft => Key::Back,
                    Named::Enter => Key::Enter,
                    Named::Escape => Key::Escape,
                    _ => return None,
                };
                Some(Message::Key(key))
            }
            iced::Event::Mouse(Mouse::CursorMoved { position }) => Some(Message::Moved(position)),
            iced::Event::Mouse(Mouse::ButtonReleased(Button::Left)) => Some(Message::Released),
            // The first size comes with "opened", later ones with "resized".
            iced::Event::Window(
                iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
            ) => Some(Message::Resized(size)),
            _ => None,
        }
    });
    Subscription::batch([
        keys,
        Subscription::run(compositor_events),
        Subscription::run(crate::style::appearance_changes).map(|()| Message::Restyle),
    ])
}

/// This copy's screen (D96): Super+M and the next-window keys only work
/// the switcher on the screen with the pointer.
static MY_SCREEN: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// Is a keyboard request for `screen` meant for this copy? Yes if it is
/// ours, or if either side doesn't know its screen.
fn for_me(screen: &str) -> bool {
    match MY_SCREEN.get() {
        Some(Some(mine)) => screen.is_empty() || mine == screen,
        _ => true,
    }
}

/// The window switcher, on `screen` (D96) or, without one, where the
/// compositor puts it.
pub fn run(screen: Option<String>) -> anyhow::Result<()> {
    let start_mode = crate::screens::start_mode(screen.as_deref());
    let _ = MY_SCREEN.set(screen);
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    let accent = rgb_of(look.accent);
    let (style, button_rgb, icon_rgb, ring_rgb) = read_settings(accent, &look);
    let spot = load_spot();
    iced_layershell::application(
        move || {
            (
                Switcher {
                    look,
                    rtl,
                    accent,
                    screen: Sz::new(1280.0, 800.0),
                    measured: false,
                    full_ready: false,
                    press_origin: Pt::new(0.0, 0.0),
                    spot,
                    shape: Shape::Full,
                    open: false,
                    pointer: Pointer::Idle,
                    cursor: Pt::new(0.0, 0.0),
                    style,
                    button_rgb,
                    icon_rgb,
                    button_image: Some(button_picture(button_rgb, icon_rgb, ring_rgb, look.orb)),
                    windows: Vec::new(),
                    counts: Vec::new(),
                    current_desktop: 1,
                    nav: Nav::opened(None, 0),
                    nothing: false,
                    timer: 0,
                    scroll: 0.0,
                    apps: apps::load_all(),
                    tiles: RefCell::new(HashMap::new()),
                    symbols: RefCell::new(HashMap::new()),
                },
                Task::none(),
            )
        },
        || "meridian-switcher".to_owned(),
        update,
        view,
    )
    .style(|_: &Switcher, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Switcher| Theme::Dark)
    .subscription(subscription)
    .settings(Settings {
        layer_settings: LayerShellSettings {
            // Starts full screen for a moment to learn the screen's size,
            // then shrinks to the button.
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Top,
            exclusive_zone: -1,
            size: None,
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode,
            ..LayerShellSettings::default()
        },
        default_font: crate::style::font(),
        ..Settings::default()
    })
    .run()
    .map_err(|e| anyhow::anyhow!("switcher: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, aliases: &[&str]) -> App {
        App {
            id: id.into(),
            name: name.into(),
            aliases: aliases.iter().map(|a| (*a).to_string()).collect(),
            category: apps::Category::System,
            tile: apps::Tile {
                symbol: meridian_icons::AppSymbol::Fallback,
                rgb: (1, 2, 3),
                dark_symbol: false,
            },
            tile_key: String::new(),
            exec: Vec::new(),
            own_icon: None,
        }
    }

    #[test]
    fn windows_find_their_app() {
        let apps = vec![
            app("brave-browser.desktop", "Brave", &["brave-browser-stable"]),
            app("vlc.desktop", "VLC", &["VLC media player", "vlc"]),
            app("foot.desktop", "Terminal", &["Foot", "foot"]),
        ];
        // Wayland app ids and X11 classes.
        assert_eq!(
            app_for(&apps, "brave-browser").map(|a| a.name.as_str()),
            Some("Brave")
        );
        assert_eq!(app_for(&apps, "vlc").map(|a| a.name.as_str()), Some("VLC"));
        assert_eq!(
            app_for(&apps, "foot").map(|a| a.name.as_str()),
            Some("Terminal")
        );
        assert_eq!(
            app_for(&apps, "Foot").map(|a| a.name.as_str()),
            Some("Terminal")
        );
        assert!(app_for(&apps, "unknown-app").is_none());
        // Qt's reverse-domain ids.
        let pdf = vec![app("qpdfview.desktop", "PDF Reader", &["qpdfview"])];
        assert_eq!(
            app_for(&pdf, "qpdfview.local.qpdfview").map(|a| a.name.as_str()),
            Some("PDF Reader")
        );
        assert_eq!(
            app_for(&pdf, "local.qpdfview").map(|a| a.name.as_str()),
            Some("PDF Reader")
        );
        assert!(app_for(&apps, "").is_none());
    }
}
