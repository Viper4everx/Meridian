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

// ------------------------------------------------------------------ D-Bus

async fn call<B>(method: &'static str, body: B)
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    crate::desktops::call(method, body).await;
}

async fn fetch(conn: &zbus::Connection) -> zbus::Result<(Vec<WindowInfo>, Vec<u8>)> {
    let windows: Vec<WindowInfo> = conn
        .call_method(Some(BUS_NAME), PATH, Some(INTERFACE), "Windows", &())
        .await?
        .body()
        .deserialize()?;
    let counts: Vec<u8> = conn
        .call_method(Some(BUS_NAME), PATH, Some(INTERFACE), "WindowCounts", &())
        .await?
        .body()
        .deserialize()?;
    Ok((windows, counts))
}

async fn follow(send: &mut impl FnMut(Message)) -> zbus::Result<()> {
    let conn = zbus::Connection::session().await?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(INTERFACE)?
        .path(PATH)?
        .build();
    // Listen first, so nothing between reading and listening is missed.
    let mut signals = zbus::MessageStream::for_match_rule(rule, &conn, Some(32)).await?;
    let (windows, counts) = fetch(&conn).await?;
    send(Message::Windows(windows, counts));
    send(Message::Desktop(crate::desktops::current().await));
    while let Some(message) = signals.next().await {
        let message = message?;
        let header = message.header();
        match header.member().map(|m| m.as_str()) {
            Some("WindowsChanged") => {
                let (windows, counts) = fetch(&conn).await?;
                send(Message::Windows(windows, counts));
            }
            Some("Changed") => {
                let (current, _count): (u8, u8) = message.body().deserialize()?;
                send(Message::Desktop(current));
            }
            Some("OpenSwitcher") => {
                let screen: String = message.body().deserialize().unwrap_or_default();
                if for_me(&screen) {
                    send(Message::OpenByKeyboard);
                }
            }
            Some("CycleByKeyboard") => {
                let (step, screen): (i32, String) = message.body().deserialize()?;
                if for_me(&screen) {
                    send(Message::CycleBy(step));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn compositor_events() -> impl futures_util::Stream<Item = Message> {
    iced::stream::channel(64, async |mut output| loop {
        let mut send = |message| {
            let _ = output.try_send(message);
        };
        if let Err(err) = follow(&mut send).await {
            tracing::warn!("switcher: {err}; retrying");
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    })
}

// --------------------------------------------------------- remembering

fn spot_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(base.join("meridian/switcher.toml"))
}

/// The remembered place, or the default (middle of the right edge).
fn load_spot() -> Spot {
    let Some(text) = spot_file().and_then(|p| std::fs::read_to_string(p).ok()) else {
        return Spot::default();
    };
    let value = |key: &str| {
        text.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == key).then(|| v.trim().parse::<f32>().ok())?
        })
    };
    match (value("x"), value("y")) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Spot {
            x: x.clamp(0.0, 1.0),
            y: y.clamp(0.0, 1.0),
        },
        _ => Spot::default(),
    }
}

fn save_spot(spot: Spot) {
    let Some(path) = spot_file() else { return };
    let text = format!(
        "# Where the window switcher's button is (fractions of the free space).\nx = {:.4}\ny = {:.4}\n",
        spot.x, spot.y
    );
    let result = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, text));
    if let Err(err) = result {
        tracing::warn!("could not remember the switcher's place: {err}");
    }
}

/// Style and colours from the settings (defaults, IT policy, the person's).
/// The list or icons style, and the button's face, symbol and ring
/// colours: the person's choice in Settings, or else the theme's own
/// (D95, from your theme pictures), or else the accent.
fn read_settings(accent: Rgb, look: &Look) -> (Style, Rgb, Rgb, Rgb) {
    use meridian_config::settings::{Layers, SettingsDirs};
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    let layers = Layers::load(&SettingsDirs::installed(true), purpose);
    let text = |key: &str, default: &str| {
        layers
            .get("switcher", key)
            .and_then(|e| e.value.as_str().map(str::to_string))
            .unwrap_or_else(|| default.to_string())
    };
    let style = if text("style", "list").eq_ignore_ascii_case("icons") {
        Style::Icons
    } else {
        Style::List
    };
    // "accent" and "auto" (the defaults) mean: the theme's own colours.
    let chosen = !text("button_color", "accent").eq_ignore_ascii_case("accent")
        || !text("border_and_icon_color", "auto").eq_ignore_ascii_case("auto");
    if let (Some((face, ring, icon)), false) = (look.orb_colors, chosen) {
        return (style, rgb_of(face), rgb_of(icon), rgb_of(ring));
    }
    let (button, icon) = logic::resolve_colors(
        &text("button_color", "accent"),
        &text("border_and_icon_color", "auto"),
        accent,
    );
    (style, button, icon, icon)
}

// ------------------------------------------------------------- drawing

fn rgb_of(c: Color) -> Rgb {
    let to = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    (to(c.r), to(c.g), to(c.b))
}

/// The button's outline (D88): a circle, or the theme's own shape,
/// centred on (cx, cy) and `r` from the centre to its edge.
fn orb_path(
    pb: &mut tiny_skia::PathBuilder,
    cx: f32,
    cy: f32,
    r: f32,
    shape: crate::style::OrbShape,
) {
    use crate::style::OrbShape;
    let polygon = |pb: &mut tiny_skia::PathBuilder, sides: u32, turn: f32, radius: f32| {
        for i in 0..sides {
            let a = turn + i as f32 * std::f32::consts::TAU / sides as f32;
            let (x, y) = (cx + radius * a.cos(), cy + radius * a.sin());
            if i == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        pb.close();
    };
    match shape {
        OrbShape::Circle => pb.push_circle(cx, cy, r),
        OrbShape::Square(radius) => {
            // A box with rounded corners, the circle's size.
            let s = r * 0.9;
            let k = radius.min(s);
            pb.move_to(cx - s + k, cy - s);
            pb.line_to(cx + s - k, cy - s);
            pb.quad_to(cx + s, cy - s, cx + s, cy - s + k);
            pb.line_to(cx + s, cy + s - k);
            pb.quad_to(cx + s, cy + s, cx + s - k, cy + s);
            pb.line_to(cx - s + k, cy + s);
            pb.quad_to(cx - s, cy + s, cx - s, cy + s - k);
            pb.line_to(cx - s, cy - s + k);
            pb.quad_to(cx - s, cy - s, cx - s + k, cy - s);
            pb.close();
        }
        // Pointy top, like a hexagonal badge (Futuristic).
        OrbShape::Hexagon => polygon(pb, 6, -std::f32::consts::FRAC_PI_2, r),
        // Flat top, a stop-sign shape (Army Green).
        OrbShape::Octagon => polygon(pb, 8, std::f32::consts::PI / 8.0, r),
        // A square on its point (Mecha Cockpit's targeting badge).
        OrbShape::Diamond => polygon(pb, 4, -std::f32::consts::FRAC_PI_2, r * 1.08),
    }
}

/// The button as a picture: soft shadow and glow, the face (round, or
/// the theme's shape), a thin rim and the two-windows symbol (D95, as in
/// your theme pictures), `SURFACE` pixels square.
fn button_picture(
    face: Rgb,
    icon: Rgb,
    ring: Rgb,
    shape: crate::style::OrbShape,
) -> image::Handle {
    use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};
    let size = SURFACE as u32;
    let Some(mut pixmap) = Pixmap::new(size, size) else {
        return image::Handle::from_rgba(1, 1, vec![0; 4]);
    };
    let c = SURFACE / 2.0;
    let r = BUTTON / 2.0;
    let disc = |pixmap: &mut Pixmap, cx: f32, cy: f32, radius: f32, rgb: Rgb, alpha: f32| {
        let mut pb = PathBuilder::new();
        orb_path(&mut pb, cx, cy, radius, shape);
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color_rgba8(rgb.0, rgb.1, rgb.2, (alpha * 255.0).round() as u8);
            paint.anti_alias = true;
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    };
    // Shadow (a little below) and glow (the face's own colour), built from
    // faint rings that fade outwards.
    for i in 0..10 {
        let grow = 10.0 - i as f32;
        disc(&mut pixmap, c, c + 2.5, r + grow, (0, 0, 0), 0.035);
        disc(&mut pixmap, c, c, r + grow * 0.8, ring, 0.025);
    }
    disc(&mut pixmap, c, c, r, face, 1.0);
    // The rim.
    let mut pb = PathBuilder::new();
    orb_path(&mut pb, c, c, r - 0.75, shape);
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(ring.0, ring.1, ring.2, 230);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: 1.5,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
    if let Some(symbol) = meridian_icons::render_pixmap(Symbol::Copy, 20, icon) {
        let at = (c - 10.0).round() as i32;
        pixmap.draw_pixmap(
            at,
            at,
            symbol.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    let pixels: Vec<u8> = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    image::Handle::from_rgba(size, size, pixels)
}

impl Switcher {
    fn symbol(&self, symbol: Symbol, enabled: bool) -> Element<'_, Message> {
        let look = self.look;
        let handle = self
            .symbols
            .borrow_mut()
            .entry((symbol, enabled))
            .or_insert_with(|| {
                let c = if enabled { look.text } else { look.text_2 };
                symbols::handle(symbol, 18, rgb_of(c))
            })
            .clone();
        image(handle).width(18).height(18).into()
    }

    /// A window's app tile: the app's own tile if Meridian knows the app,
    /// else a grey fallback tile.
    fn tile(&self, app: &str, px: u32) -> image::Handle {
        self.tiles
            .borrow_mut()
            .entry((app.to_string(), px))
            .or_insert_with(|| match app_for(&self.apps, app) {
                Some(a) => symbols::app_tile(a, px),
                None => symbols::tile(
                    meridian_icons::AppSymbol::Fallback,
                    (0x6B, 0x72, 0x80),
                    false,
                    px,
                ),
            })
            .clone()
    }

    fn button_center(&self) -> Pt {
        match self.pointer {
            Pointer::Dragging { grab } if self.shape == Shape::Full => {
                let half = SURFACE / 2.0;
                Pt::new(
                    (self.cursor.x - grab.x).clamp(half, self.screen.w - half),
                    (self.cursor.y - grab.y).clamp(logic::TOP + half, self.screen.h - half),
                )
            }
            _ => self.spot.center(self.screen),
        }
    }

    fn focused_row(&self) -> Option<usize> {
        self.windows.iter().position(|w| w.3)
    }

    fn other_desktops(&self) -> Vec<u8> {
        let count = u8::try_from(self.counts.len()).unwrap_or(1).max(1);
        (1..=count).filter(|d| *d != self.current_desktop).collect()
    }

    fn panel_size(&self) -> Sz {
        let rows = self.windows.len().max(1) as f32;
        Sz::new(PANEL_W, TITLE_H + rows * ROW_H + 10.0)
    }

    fn menu_items(&self) -> Vec<MenuItem> {
        logic::MENU
            .iter()
            .copied()
            .filter(|i| *i != MenuItem::MoveTo || !self.other_desktops().is_empty())
            .collect()
    }

    fn label_width(text: &str) -> f32 {
        (text.chars().count() as f32 * 7.2 + 28.0).clamp(80.0, 380.0)
    }

    /// Where the label goes: left of the button when it sits on the right
    /// half of the screen.
    fn label_on_left(&self) -> bool {
        self.spot.center(self.screen).x > self.screen.w / 2.0
    }
}

/// The app a window belongs to, by the window's app id (Wayland) or class
/// (X11): the desktop entry's name, or the program's name.
fn app_for<'a>(apps: &'a [App], app: &str) -> Option<&'a App> {
    let app = app.to_lowercase();
    if app.is_empty() {
        return None;
    }
    // Qt apps often use a reverse-domain id ("local.qpdfview"): its last
    // part is the program's name.
    let last = app.rsplit('.').next().unwrap_or(&app).to_string();
    let matches = |name: &str| {
        let name = name.to_lowercase();
        name == app || name == last
    };
    apps.iter()
        .find(|a| {
            a.id.trim_end_matches(".desktop").to_lowercase() == app
                || a.aliases.iter().any(|alias| alias.to_lowercase() == app)
                || a.name.to_lowercase() == app
        })
        .or_else(|| {
            apps.iter().find(|a| {
                matches(a.id.trim_end_matches(".desktop")) || a.aliases.iter().any(|x| matches(x))
            })
        })
}

// ------------------------------------------------------- surface shapes

fn reshape(m: &mut Switcher, shape: Shape) -> Task<Message> {
    if shape != m.shape {
        m.full_ready = false;
    }
    m.shape = shape.clone();
    let at = m.spot.to_px(m.screen);
    let keyboard = if m.open {
        KeyboardInteractivity::Exclusive
    } else {
        KeyboardInteractivity::None
    };
    let (anchor, size, margin) = match shape {
        Shape::Full => (
            Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            (0, 0),
            (0, 0, 0, 0),
        ),
        Shape::Closed => (
            Anchor::Top | Anchor::Left,
            (SURFACE as u32, SURFACE as u32),
            (at.y as i32, 0, 0, at.x as i32),
        ),
        Shape::Label(ref label) => {
            let extra = 8.0 + Switcher::label_width(label);
            let x = if m.label_on_left() {
                at.x - extra
            } else {
                at.x
            };
            (
                Anchor::Top | Anchor::Left,
                ((SURFACE + extra) as u32, SURFACE as u32),
                (at.y as i32, 0, 0, x.max(0.0) as i32),
            )
        }
    };
    Task::batch([
        Task::done(Message::KeyboardInteractivityChange(keyboard)),
        Task::done(Message::AnchorSizeChange(anchor, size)),
        Task::done(Message::MarginChange(margin)),
    ])
}

fn open(m: &mut Switcher, by_keyboard: bool) -> Task<Message> {
    // With no windows open the button does nothing (your request of
    // 2026-11-18); a press may have grown the surface, so shrink it back.
    if m.windows.is_empty() {
        return if m.shape == Shape::Closed {
            Task::none()
        } else {
            close(m)
        };
    }
    let (style, button, icon, ring) = read_settings(m.accent, &m.look);
    m.style = style;
    if (button, icon) != (m.button_rgb, m.icon_rgb) {
        m.button_rgb = button;
        m.icon_rgb = icon;
        m.button_image = Some(button_picture(button, icon, ring, m.look.orb));
    }
    m.apps = apps::load_all();
    m.tiles.borrow_mut().clear();
    m.open = true;
    m.nav = if by_keyboard {
        Nav::opened(m.focused_row(), m.windows.len())
    } else {
        Nav::opened(None, m.windows.len())
    };
    if !by_keyboard {
        // Pointer: start on the current window.
        m.nav.row = m.focused_row().unwrap_or(0);
    }
    m.timer += 1;
    reshape(m, Shape::Full)
}

fn close(m: &mut Switcher) -> Task<Message> {
    m.open = false;
    m.nothing = false;
    m.nav.level = Level::List;
    m.timer += 1;
    reshape(m, Shape::Closed)
}

fn fold_later(m: &Switcher) -> Task<Message> {
    let token = m.timer;
    let wait = if m.nothing { NOTHING_TIME } else { LABEL_TIME };
    Task::perform(tokio::time::sleep(wait), move |()| Message::Timer(token))
}

fn act_on(m: &mut Switcher, outcome: Outcome) -> Task<Message> {
    let id = |row: usize| m.windows.get(row).map(|w| w.0);
    match outcome {
        Outcome::Nothing => Task::none(),
        Outcome::Close => close(m),
        Outcome::Activate(row) => {
            let Some(id) = id(row) else {
                return Task::none();
            };
            Task::batch([
                Task::perform(call("Activate", (id,)), |()| Message::Nothing),
                close(m),
            ])
        }
        Outcome::Action(item, row) => {
            let Some(id) = id(row) else {
                return Task::none();
            };
            m.nav.level = Level::List;
            match item {
                MenuItem::Maximize => Task::batch([
                    Task::perform(call("ToggleMaximize", (id,)), |()| Message::Nothing),
                    // Maximizing brings the window to the front: the list
                    // has done its job.
                    Task::perform(call("Activate", (id,)), |()| Message::Nothing),
                    close(m),
                ]),
                // The switcher stays open and updates (blueprint).
                MenuItem::Close => Task::perform(call("CloseWindow", (id,)), |()| Message::Nothing),
                MenuItem::MoveTo => Task::none(),
            }
        }
        Outcome::MoveTo(row, index) => {
            let (Some(id), Some(desktop)) = (id(row), m.other_desktops().get(index).copied())
            else {
                return Task::none();
            };
            m.nav.level = Level::List;
            Task::perform(call("SendWindow", (id, desktop)), |()| Message::Nothing)
        }
    }
}

// ------------------------------------------------------------ updating

/// Brings the next (`step` 1) or previous (-1) window forward and shows the
/// "Title, 3 of 6" label: scrolling over the button, or the next/previous
/// window shortcut.
fn cycle(m: &mut Switcher, step: i32) -> Task<Message> {
    let len = m.windows.len();
    let next = match m.focused_row() {
        Some(f) => (f as i32 + step).rem_euclid(len as i32) as usize,
        None if step > 0 => 0,
        None => len - 1,
    };
    let title = m.windows.get(next).map_or("", |w| w.1.as_str());
    let label = cycle_label(title, next as u32 + 1, len as u32);
    m.timer += 1;
    Task::batch([
        Task::perform(call("Cycle", (step,)), |()| Message::Nothing),
        reshape(m, Shape::Label(label)),
        fold_later(m),
    ])
}

fn update(m: &mut Switcher, message: Message) -> Task<Message> {
    match message {
        Message::Restyle => {
            m.look = Look::load();
            m.accent = rgb_of(m.look.accent);
            let (style, button, icon, ring) = read_settings(m.accent, &m.look);
            m.style = style;
            m.button_rgb = button;
            m.icon_rgb = icon;
            m.button_image = Some(button_picture(button, icon, ring, m.look.orb));
            m.tiles.borrow_mut().clear();
            return Task::none();
        }
        Message::Resized(size) => {
            if m.shape == Shape::Full && size.width > SURFACE * 2.0 {
                m.full_ready = true;
                let first = !m.measured;
                m.screen = Sz::new(size.width, size.height);
                m.measured = true;
                if first && !m.open && m.pointer == Pointer::Idle {
                    // Started full screen only to learn the screen size.
                    return reshape(m, Shape::Closed);
                }
            }
        }
        Message::Desktop(d) => {
            if d != m.current_desktop {
                m.current_desktop = d;
                if m.open {
                    return close(m);
                }
            }
        }
        Message::Windows(windows, counts) => {
            m.windows = windows;
            m.counts = counts;
            if m.open {
                m.nav.list_changed(m.windows.len());
                if m.windows.is_empty() && !m.nothing {
                    // The last window went: say so, then fold away.
                    m.nothing = true;
                    m.timer += 1;
                    return fold_later(m);
                }
            }
        }
        Message::OpenByKeyboard => {
            if m.open {
                return close(m);
            }
            return open(m, true);
        }
        Message::ButtonPressed => {
            let center = m.spot.center(m.screen);
            // In the small surface the pointer is relative to its corner.
            let origin = match &m.shape {
                Shape::Full => Pt::new(0.0, 0.0),
                Shape::Label(_) if m.label_on_left() => {
                    let at = m.spot.to_px(m.screen);
                    let extra = 8.0
                        + Switcher::label_width(match &m.shape {
                            Shape::Label(l) => l,
                            _ => "",
                        });
                    Pt::new(at.x - extra, at.y)
                }
                _ => m.spot.to_px(m.screen),
            };
            let at = Pt::new(origin.x + m.cursor.x, origin.y + m.cursor.y);
            m.press_origin = origin;
            m.cursor = at;
            // The pointer is on the button, so it is never further than the
            // button's radius from its centre. If it seems to be, its place
            // was not known yet (no movement before the press): grab the
            // centre.
            let grab = Pt::new(at.x - center.x, at.y - center.y);
            let grab = if grab.x.hypot(grab.y) <= BUTTON / 2.0 + 2.0 {
                grab
            } else {
                Pt::new(0.0, 0.0)
            };
            let at = Pt::new(center.x + grab.x, center.y + grab.y);
            m.cursor = at;
            m.pointer = Pointer::Pressed {
                start: at,
                grab,
                was_open: m.open,
            };
            m.timer += 1;
            // The surface keeps its size for now: a plain click must not
            // change it, or the release can be lost while it changes. It
            // grows only once a drag really starts (below).
        }
        Message::Moved(p) => {
            if m.pointer == Pointer::Idle {
                if m.shape == Shape::Full && !m.full_ready {
                    // Still the small surface's coordinates: ignore.
                    return Task::none();
                }
                m.cursor = Pt::new(p.x, p.y);
            } else {
                // A held button: measured from the corner at the press.
                m.cursor = Pt::new(m.press_origin.x + p.x, m.press_origin.y + p.y);
            }
            if let Pointer::Pressed { start, grab, .. } = m.pointer {
                let moved = (m.cursor.x - start.x)
                    .abs()
                    .max((m.cursor.y - start.y).abs());
                if moved > DRAG_START {
                    m.pointer = Pointer::Dragging { grab };
                    m.open = false;
                    m.nothing = false;
                    // Room to drag anywhere.
                    return reshape(m, Shape::Full);
                }
            }
        }
        Message::Released => match m.pointer {
            Pointer::Dragging { .. } => {
                let center = m.button_center();
                let half = SURFACE / 2.0;
                m.spot = Spot::from_px(Pt::new(center.x - half, center.y - half), m.screen);
                save_spot(m.spot);
                m.pointer = Pointer::Idle;
                return close(m);
            }
            Pointer::Pressed { was_open, .. } => {
                m.pointer = Pointer::Idle;
                return if was_open { close(m) } else { open(m, false) };
            }
            Pointer::Idle => {}
        },
        Message::Scrolled(delta) => {
            if m.open || m.windows.is_empty() {
                return Task::none();
            }
            let y = match delta {
                iced::mouse::ScrollDelta::Lines { y, .. } => y * 40.0,
                iced::mouse::ScrollDelta::Pixels { y, .. } => y,
            };
            m.scroll += y;
            if m.scroll.abs() < 40.0 {
                return Task::none();
            }
            // Down or towards you: the next window.
            let step: i32 = if m.scroll < 0.0 { 1 } else { -1 };
            m.scroll = 0.0;
            return cycle(m, step);
        }
        Message::CycleBy(step) => {
            if m.open || m.windows.is_empty() {
                return Task::none();
            }
            return cycle(m, step);
        }
        Message::Key(key) => {
            if !m.open {
                return Task::none();
            }
            let key = match key {
                Key::Forward if m.rtl => Key::Back,
                Key::Back if m.rtl => Key::Forward,
                other => other,
            };
            let others = m.other_desktops().len();
            let outcome = m.nav.press(key, m.windows.len(), others);
            return act_on(m, outcome);
        }
        Message::Hover(row) => {
            if m.nav.level == Level::List {
                m.nav.row = row;
            }
        }
        Message::Activate(row) => return act_on(m, Outcome::Activate(row)),
        Message::OpenMenu(row) => {
            m.nav.row = row;
            m.nav.level = Level::Menu;
            m.nav.menu_row = 0;
        }
        Message::MenuHover(i) => {
            m.nav.menu_row = i;
            let item = m.menu_items().get(i).copied();
            m.nav.level = if item == Some(MenuItem::MoveTo) {
                m.nav.desk_row = 0;
                Level::Desktops
            } else {
                Level::Menu
            };
        }
        Message::MenuPick(item) => {
            if item == MenuItem::MoveTo {
                m.nav.level = Level::Desktops;
                return Task::none();
            }
            let row = m.nav.row;
            return act_on(m, Outcome::Action(item, row));
        }
        Message::DeskHover(i) => m.nav.desk_row = i,
        Message::DeskPick(i) => {
            let row = m.nav.row;
            return act_on(m, Outcome::MoveTo(row, i));
        }
        Message::Background => {
            if m.open && m.nav.level != Level::List {
                // A click beside a menu closes the menu first.
                m.nav.level = Level::List;
                return Task::none();
            }
            if m.open {
                return close(m);
            }
        }
        Message::Timer(token) if token == m.timer => {
            if m.open && m.nothing {
                return close(m);
            }
            if matches!(m.shape, Shape::Label(_)) {
                return reshape(m, Shape::Closed);
            }
        }
        _ => {}
    }
    Task::none()
}

// -------------------------------------------------------------- views

fn panel<'a>(look: Look, content: Element<'a, Message>, width: f32) -> Element<'a, Message> {
    container(content)
        .width(width)
        .padding(5)
        .style(move |_: &Theme| container::Style {
            background: Some(look.depth()),
            border: Border {
                color: Color {
                    a: 0.45,
                    ..look.accent
                },
                width: 1.0,
                radius: look.radius.into(),
            },
            text_color: Some(look.text),
            ..container::Style::default()
        })
        .into()
}

/// A row in the shared menu style: highlighted rows get a stronger
/// background and the 2 px accent bar at their leading edge.
fn menu_row<'a>(
    look: Look,
    rtl: bool,
    on: bool,
    content: Element<'a, Message>,
    height: f32,
    press: Message,
) -> Element<'a, Message> {
    let bar = container(Space::new())
        .width(2)
        .height(18)
        .style(move |_: &Theme| container::Style {
            background: on.then_some(Background::Color(look.accent)),
            ..container::Style::default()
        });
    let content = container(content).width(Length::Fill).align_x(if rtl {
        Alignment::End
    } else {
        Alignment::Start
    });
    let inner = if rtl {
        row![content, bar]
    } else {
        row![bar, content]
    }
    .spacing(10)
    .align_y(Alignment::Center)
    .height(Length::Fill);
    button(inner)
        .width(Length::Fill)
        .height(height)
        .padding(iced::Padding::from([0, 6]))
        .style(move |_, _| button::Style {
            background: on.then_some(Background::Color(Color {
                a: 0.08,
                ..look.ink
            })),
            text_color: look.text,
            border: Border {
                radius: 5.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

fn title_line<'a>(look: Look, rtl: bool, label: String) -> Element<'a, Message> {
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };
    container(text(label).size(12).font(bold).color(look.text_2))
        .height(TITLE_H)
        .padding(iced::Padding::from([8, 12]))
        .width(Length::Fill)
        .align_x(if rtl {
            Alignment::End
        } else {
            Alignment::Start
        })
        .into()
}

fn nothing_line<'a>(look: Look) -> Element<'a, Message> {
    container(
        text("Nothing open on this desktop")
            .size(13)
            .color(look.text_2),
    )
    .padding(iced::Padding::from([8, 12]))
    .width(Length::Fill)
    .into()
}

fn list_panel(m: &Switcher) -> Element<'_, Message> {
    let look = m.look;
    let mut list = Column::new().push(title_line(
        look,
        m.rtl,
        format!("Open on desktop {}", m.current_desktop.max(1)),
    ));
    if m.nothing || m.windows.is_empty() {
        list = list.push(nothing_line(look));
    }
    for (i, w) in m.windows.iter().enumerate() {
        let on = i == m.nav.row;
        let tile: Element<'_, Message> = image(m.tile(&w.2, LIST_TILE))
            .width(LIST_TILE as f32)
            .height(LIST_TILE as f32)
            .opacity(if w.4 { 0.45_f32 } else { 1.0 })
            .into();
        let title_color = if w.4 { look.text_2 } else { look.text };
        let title: Element<'_, Message> = text(one_line(&w.1, 36))
            .size(13)
            .color(title_color)
            .wrapping(text::Wrapping::None)
            .into();
        let mut tail: Vec<Element<'_, Message>> = Vec::new();
        if w.4 {
            tail.push(text("minimized").size(11).color(look.text_2).into());
        }
        if w.3 {
            // The current window: a small accent dot.
            tail.push(text("●").size(9).color(look.accent).into());
        }
        let mut parts: Vec<Element<'_, Message>> =
            vec![tile, container(title).width(Length::Fill).clip(true).into()];
        parts.extend(tail);
        if m.rtl {
            parts.reverse();
        }
        let content = iced::widget::Row::with_children(parts)
            .spacing(10)
            .align_y(Alignment::Center)
            .into();
        list = list.push(
            mouse_area(menu_row(
                look,
                m.rtl,
                on,
                content,
                ROW_H,
                Message::Activate(i),
            ))
            .on_enter(Message::Hover(i))
            .on_right_press(Message::OpenMenu(i)),
        );
    }
    panel(look, list.into(), PANEL_W)
}

fn window_menu(m: &Switcher) -> Element<'_, Message> {
    let look = m.look;
    let maximized = m.windows.get(m.nav.row).is_some_and(|w| w.5);
    let mut list = Column::new();
    for (i, item) in m.menu_items().into_iter().enumerate() {
        let on = m.nav.level != Level::List && m.nav.menu_row == i;
        let (symbol, label) = match item {
            MenuItem::Maximize if maximized => (Symbol::Screen, "Restore size"),
            MenuItem::Maximize => (Symbol::Screen, "Maximize"),
            MenuItem::Close => (Symbol::Close, "Close window"),
            MenuItem::MoveTo => (Symbol::Arrange, "Move to desktop"),
        };
        let icon = m.symbol(symbol, true);
        let words: Element<'_, Message> = text(label).size(13).into();
        let mut parts: Vec<Element<'_, Message>> = vec![icon, words];
        if item == MenuItem::MoveTo {
            parts.push(Space::new().width(Length::Fill).into());
            parts.push(m.symbol(
                if m.rtl {
                    Symbol::ChevronLeft
                } else {
                    Symbol::Chevron
                },
                true,
            ));
        }
        if m.rtl {
            parts.reverse();
        }
        let content = iced::widget::Row::with_children(parts)
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into();
        list = list.push(
            mouse_area(menu_row(
                look,
                m.rtl,
                on,
                content,
                MENU_ROW_H,
                Message::MenuPick(item),
            ))
            .on_enter(Message::MenuHover(i)),
        );
    }
    panel(look, list.into(), MENU_W)
}

fn desktops_menu(m: &Switcher) -> Element<'_, Message> {
    let look = m.look;
    let mut list = Column::new();
    for (i, d) in m.other_desktops().into_iter().enumerate() {
        let count = m.counts.get(usize::from(d) - 1).copied().unwrap_or(0);
        let content = text(desktop_label(d, count)).size(13).into();
        list = list.push(
            mouse_area(menu_row(
                look,
                m.rtl,
                m.nav.desk_row == i,
                content,
                MENU_ROW_H,
                Message::DeskPick(i),
            ))
            .on_enter(Message::DeskHover(i)),
        );
    }
    panel(look, list.into(), DESK_W)
}

fn button_view(m: &Switcher) -> Element<'_, Message> {
    let picture: Element<'_, Message> = match &m.button_image {
        Some(handle) => image(handle.clone()).width(SURFACE).height(SURFACE).into(),
        None => Space::new().width(SURFACE).height(SURFACE).into(),
    };
    mouse_area(picture)
        .on_press(Message::ButtonPressed)
        .on_scroll(Message::Scrolled)
        .into()
}

fn label_view<'a>(look: Look, label: &str) -> Element<'a, Message> {
    container(
        text(label.to_string())
            .size(13)
            .color(look.text)
            .wrapping(text::Wrapping::None),
    )
    .height(LABEL_H)
    .width(Switcher::label_width(label))
    .padding(iced::Padding::from([7, 14]))
    .style(move |_: &Theme| container::Style {
        background: Some(look.depth()),
        border: Border {
            color: Color {
                a: 0.45,
                ..look.accent
            },
            width: 1.0,
            radius: (LABEL_H / 2.0).into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// Icons style: the tiles fanned out around the button.
fn icons_view(m: &Switcher, center: Pt) -> Vec<Element<'_, Message>> {
    let look = m.look;
    let mut out = Vec::new();
    if m.nothing || m.windows.is_empty() {
        let label = "Nothing open on this desktop";
        let w = Switcher::label_width(label);
        let x = if center.x > m.screen.w / 2.0 {
            center.x - BUTTON / 2.0 - 10.0 - w
        } else {
            center.x + BUTTON / 2.0 + 10.0
        };
        out.push(
            pin(label_view(look, label))
                .position(Point::new(x, center.y - LABEL_H / 2.0))
                .into(),
        );
        return out;
    }
    let spots = logic::fan(center, m.windows.len(), m.screen);
    for (i, (w, at)) in m.windows.iter().zip(spots.iter()).enumerate() {
        let selected = i == m.nav.row;
        let ring = if selected {
            look.accent
        } else if w.3 {
            Color::WHITE
        } else {
            Color::TRANSPARENT
        };
        let tile = image(m.tile(&w.2, TILE as u32))
            .width(TILE)
            .height(TILE)
            .opacity(if w.4 { 0.45_f32 } else { 1.0 });
        let framed = container(tile)
            .padding(3)
            .style(move |_: &Theme| container::Style {
                border: Border {
                    color: ring,
                    width: 2.0,
                    radius: 12.0.into(),
                },
                ..container::Style::default()
            });
        let item = mouse_area(
            button(framed)
                .padding(0)
                .style(|_, _| button::Style::default())
                .on_press(Message::Activate(i)),
        )
        .on_enter(Message::Hover(i))
        .on_right_press(Message::OpenMenu(i));
        out.push(
            pin(item)
                .position(Point::new(at.x - TILE / 2.0 - 5.0, at.y - TILE / 2.0 - 5.0))
                .into(),
        );
    }
    // The highlighted tile's title beside it.
    if let (Some(w), Some(at)) = (m.windows.get(m.nav.row), spots.get(m.nav.row)) {
        let label = one_line(&w.1, 44);
        let label = if w.4 {
            format!("{label} (minimized)")
        } else {
            label
        };
        let width = Switcher::label_width(&label);
        // On the tile's outer side, away from the button: the other tiles
        // are beside it on the arc, never further out.
        let x = if at.x < center.x {
            at.x - TILE / 2.0 - 10.0 - width
        } else {
            at.x + TILE / 2.0 + 10.0
        };
        let x = x.clamp(8.0, m.screen.w - width - 8.0);
        let y = (at.y - LABEL_H / 2.0).clamp(logic::TOP + 8.0, m.screen.h - LABEL_H - 8.0);
        out.push(
            pin(label_view(look, &label))
                .position(Point::new(x, y))
                .into(),
        );
    }
    out
}

fn view(m: &Switcher) -> Element<'_, Message> {
    match &m.shape {
        Shape::Closed => button_view(m),
        Shape::Label(label) => {
            let label = container(label_view(m.look, label))
                .height(SURFACE)
                .align_y(Alignment::Center);
            if m.label_on_left() {
                row![label, Space::new().width(8), button_view(m)].into()
            } else {
                row![button_view(m), Space::new().width(8), label].into()
            }
        }
        Shape::Full => full_view(m),
    }
}

fn full_view(m: &Switcher) -> Element<'_, Message> {
    let center = m.button_center();
    let half = SURFACE / 2.0;
    // A click anywhere else closes (blueprint: like the other menus).
    let mut layers = stack![mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
    )
    .on_press(Message::Background)];
    if m.measured && m.open {
        match m.style {
            Style::List => {
                let size = m.panel_size();
                let at = logic::panel_origin(center, size, m.screen);
                layers = layers.push(pin(list_panel(m)).position(Point::new(at.x, at.y)));
                if m.nav.level != Level::List && !m.windows.is_empty() {
                    let row_y = at.y + 5.0 + TITLE_H + m.nav.row as f32 * ROW_H;
                    add_menus(
                        m,
                        &mut layers,
                        Pt::new(at.x, row_y),
                        Sz::new(PANEL_W, ROW_H),
                        center,
                    );
                }
            }
            Style::Icons => {
                for item in icons_view(m, center) {
                    layers = layers.push(item);
                }
                if m.nav.level != Level::List && !m.windows.is_empty() {
                    let spots = logic::fan(center, m.windows.len(), m.screen);
                    if let Some(at) = spots.get(m.nav.row) {
                        let row = Pt::new(at.x - TILE / 2.0, at.y - TILE / 2.0);
                        add_menus(m, &mut layers, row, Sz::new(TILE, TILE), center);
                    }
                }
            }
        }
    }
    layers =
        layers.push(pin(button_view(m)).position(Point::new(center.x - half, center.y - half)));
    layers.into()
}

/// The window menu beside its row (away from the button), and the desktops
/// submenu beside the menu.
fn add_menus<'a>(
    m: &'a Switcher,
    layers: &mut iced::widget::Stack<'a, Message>,
    row: Pt,
    row_size: Sz,
    button: Pt,
) {
    let prefer_left = button.x > m.screen.w / 2.0;
    let items = m.menu_items().len() as f32;
    let menu = Sz::new(MENU_W, items * MENU_ROW_H + 10.0);
    let at = logic::menu_origin(row, row_size, menu, m.screen, prefer_left);
    let taken = std::mem::replace(layers, stack![]);
    let mut out = taken.push(pin(window_menu(m)).position(Point::new(at.x, at.y)));
    if m.nav.level == Level::Desktops {
        let desks = m.other_desktops().len() as f32;
        let sub = Sz::new(DESK_W, desks * MENU_ROW_H + 10.0);
        let move_row = Pt::new(at.x, at.y + 5.0 + (items - 1.0) * MENU_ROW_H);
        let sub_at = logic::menu_origin(
            move_row,
            Sz::new(MENU_W, MENU_ROW_H),
            sub,
            m.screen,
            prefer_left,
        );
        out = out.push(pin(desktops_menu(m)).position(Point::new(sub_at.x, sub_at.y)));
    }
    *layers = out;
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
