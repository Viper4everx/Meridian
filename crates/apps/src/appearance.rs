//! Appearance Studio (blueprint 7.2, Milestone 10, decisions D32 and D33):
//! themes, colours (with a colour wheel), transparency, fonts, top bar
//! designs and icon packs. See docs/architecture/milestone-10.md.
//!
//! Choices are saved through the settings service, which applies IT's
//! locks, records each change on organization computers and tells the
//! desktop to redraw. When IT protects this app it opens to
//! "Administrator access needed"; the settings service itself refuses
//! changes until an administrator unlocks it.

use std::collections::HashMap;

use iced::widget::{
    button, column, container, image, mouse_area, pick_list, row, scrollable, slider, text,
    text_input,
    Column, Row, Space,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Point, Subscription, Task, Theme,
};
use meridian_config::appearance::{self, Appearance, FONTS, THEMES};
use meridian_config::settings::{Layers, SettingsDirs};
use meridian_shell::apps::App as CatalogueApp;
use meridian_shell::icon_packs::{self, Report};
use meridian_shell::style::Look;
use meridian_shell::symbols::{self, Symbol};

const SETTINGS_NAME: &str = "org.meridian.Settings";
const SETTINGS_PATH: &str = "/org/meridian/Settings";
const SETTINGS_IFACE: &str = "org.meridian.Settings1";
const CONTENT_W: f32 = 900.0;
const SIDEBAR_W: f32 = 190.0;

/// The pages in the side list (your request: one page at a time, D83).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Theme,
    Wallpaper,
    Colors,
    TopBar,
    FontAndTransparency,
    Icons,
}

impl Page {
    const ALL: [Page; 6] = [
        Page::Theme,
        Page::Wallpaper,
        Page::Colors,
        Page::TopBar,
        Page::FontAndTransparency,
        Page::Icons,
    ];

    fn title(self) -> &'static str {
        match self {
            Page::Theme => "Theme",
            Page::Wallpaper => "Wallpaper",
            Page::Colors => "Colors",
            Page::TopBar => "Top bar",
            Page::FontAndTransparency => "Font & transparency",
            Page::Icons => "Icons",
        }
    }

    /// The small picture next to the name, like Settings' (your request).
    fn symbol(self) -> Symbol {
        match self {
            Page::Theme => Symbol::Layers,
            Page::Wallpaper => Symbol::Picture,
            Page::Colors => Symbol::Pencil,
            Page::TopBar => Symbol::Screen,
            Page::FontAndTransparency => Symbol::Document,
            Page::Icons => Symbol::Apps,
        }
    }
}
const WHEEL_PX: u32 = 180;

// ------------------------------------------------------------ colours

/// Hue (0..360), saturation and value (0..1) to a colour.
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let to = |u: f32| ((u + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (to(r), to(g), to(b))
}

/// A colour to hue, saturation and value.
pub fn rgb_to_hsv((r, g, b): (u8, u8, u8)) -> (f32, f32, f32) {
    let (r, g, b) = (
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

/// The point on a wheel `size` pixels across: hue by angle, saturation by
/// distance from the centre. None outside the wheel.
pub fn wheel_pick(x: f32, y: f32, size: f32) -> Option<(f32, f32)> {
    let r = size / 2.0;
    let (dx, dy) = (x - r, y - r);
    let dist = (dx * dx + dy * dy).sqrt();
    if dist > r {
        return None;
    }
    let hue = dy.atan2(dx).to_degrees().rem_euclid(360.0);
    Some((hue, (dist / r).min(1.0)))
}

/// Where a hue and saturation sit on the wheel (the marker).
pub fn wheel_spot(h: f32, s: f32, size: f32) -> (f32, f32) {
    let r = size / 2.0;
    let a = h.to_radians();
    (r + a.cos() * s * r, r + a.sin() * s * r)
}

/// The wheel's picture at brightness `v`, as RGBA.
pub fn wheel_pixels(size: u32, v: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            match wheel_pick(x as f32 + 0.5, y as f32 + 0.5, size as f32) {
                Some((h, s)) => {
                    let (r, g, b) = hsv_to_rgb(h, s, v);
                    out.extend_from_slice(&[r, g, b, 255]);
                }
                None => out.extend_from_slice(&[0, 0, 0, 0]),
            }
        }
    }
    out
}

/// "#a1b2c3" or "A1B2C3" to a colour.
pub fn parse_hex(text: &str) -> Option<(u8, u8, u8)> {
    let t = text.trim().trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).ok();
    Some((v(0)?, v(2)?, v(4)?))
}

fn hex((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn iced(c: meridian_config::Color) -> Color {
    Color::from_rgb8(c.r, c.g, c.b)
}

// ------------------------------------------------------------ the window

/// Settings kept in the `switcher` section (the window switcher's colours,
/// moved here from Settings → Keyboard in Milestone 14, D42).
const SWITCHER_KEYS: [(&str, &str); 2] = [
    ("button_color", "Button color"),
    ("border_and_icon_color", "Border and icon color"),
];

fn section_of(key: &str) -> &'static str {
    if SWITCHER_KEYS.iter().any(|(k, _)| *k == key) {
        "switcher"
    } else {
        "appearance"
    }
}

/// The colour settings, with the name shown.
const COLOR_KEYS: [(&str, &str); 4] = [
    ("accent", "Accent color"),
    ("title_bar", "Title bar color"),
    ("window_highlight", "Window highlight color"),
    ("text_color", "Text color"),
];

#[derive(Debug, Clone, PartialEq)]
enum Access {
    Checking,
    Open,
    Locked(Option<String>),
    Unlocked,
    Hidden,
    /// A User in an organization (Milestone 19): the look is shown, but
    /// only an Admin changes it.
    ViewOnly,
}

#[derive(Debug, Clone)]
struct Editor {
    key: &'static str,
    h: f32,
    s: f32,
    v: f32,
    hex: String,
    wheel: image::Handle,
    /// Where the pointer is over the wheel, and whether the button is down.
    pointer: Point,
    dragging: bool,
}

impl Editor {
    fn new(key: &'static str, rgb: (u8, u8, u8)) -> Self {
        let (h, s, v) = rgb_to_hsv(rgb);
        Editor {
            key,
            h,
            s,
            v,
            hex: hex(rgb),
            wheel: image::Handle::from_rgba(WHEEL_PX, WHEEL_PX, wheel_pixels(WHEEL_PX, v)),
            pointer: Point::ORIGIN,
            dragging: false,
        }
    }

    fn rgb(&self) -> (u8, u8, u8) {
        hsv_to_rgb(self.h, self.s, self.v)
    }

    /// Takes the colour under the pointer.
    fn pick(&mut self) {
        if let Some((h, s)) = wheel_pick(self.pointer.x, self.pointer.y, WHEEL_PX as f32) {
            self.h = h;
            self.s = s;
            self.hex = hex(self.rgb());
        }
    }
}

struct App {
    look: Look,
    rtl: bool,
    /// Whether this window is in front (the dividing line follows the
    /// window outline's colour).
    focused: bool,
    access: Access,
    /// The page shown (D83).
    page: Page,
    organization: bool,
    appearance: Appearance,
    layers: Layers,
    apps: Vec<CatalogueApp>,
    editing: Option<Editor>,
    transparency: f32,
    /// The top bar slider while it is dragged (saved when let go).
    bar_transparency: f32,
    pack_folder: String,
    pack_name: String,
    report: Option<Result<Report, String>>,
    note: Option<(String, bool)>,
    previews: HashMap<String, Vec<image::Handle>>,
    /// Wallpaper previews, by setting value.
    walls: HashMap<String, image::Handle>,
    /// The "use my own picture" box.
    own_picture: String,
    /// Every font on the computer people can choose (D80), once found.
    fonts: Vec<String>,
}

#[derive(Debug, Clone)]
enum Message {
    Access(String),
    Unlock,
    Unlocked(Result<(), String>),
    Lock,
    Set(&'static str, String),
    /// A page in the side list.
    Page(Page),
    /// The fonts on the computer were found.
    Fonts(Vec<String>),
    /// A font chosen in the font list (by the name shown).
    Font(String),
    /// A theme card (also sets Light or Dark, Milestone 14).
    Theme(&'static str),
    /// A top bar design and, for islands, its shape.
    SetBar(&'static str, &'static str),
    Reset(&'static str),
    Saved(Result<(), String>),
    Changed,
    /// The window came to the front (true) or went behind (false).
    Focus(bool),
    Edit(&'static str),
    WheelAt(Point),
    WheelDown,
    WheelUp,
    Brightness(f32),
    Hex(String),
    UseColor,
    CancelEdit,
    Transparency(f32),
    TransparencyDone,
    BarTransparency(f32),
    BarTransparencyDone,
    PackFolder(String),
    PackName(String),
    MakePack,
    PackMade(Result<Report, String>),
    DeletePack(String),
    OwnPicture(String),
    UseOwnPicture,
    /// Nexus's Open window (Milestone 11): `true` for a picture, `false` for
    /// an icon-pack folder.
    Browse(bool),
    Browsed(bool, Option<String>),
    Nothing,
}

async fn settings_call<B>(method: &'static str, body: B) -> Result<(), String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    let conn = zbus::Connection::session()
        .await
        .map_err(|e| e.to_string())?;
    conn.call_method(
        Some(SETTINGS_NAME),
        SETTINGS_PATH,
        Some(SETTINGS_IFACE),
        method,
        &body,
    )
    .await
    .map(|_| ())
    .map_err(|e| match e {
        zbus::Error::MethodError(_, Some(detail), _) => detail,
        other => other.to_string(),
    })
}

async fn system_call<B>(method: &'static str, body: B) -> Result<zbus::Message, String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync,
{
    let conn = zbus::Connection::system()
        .await
        .map_err(|e| e.to_string())?;
    conn.call_method(
        Some(meridian_audit::client::BUS_NAME),
        meridian_audit::client::AUDIT_PATH,
        Some(meridian_audit::client::AUDIT_INTERFACE),
        method,
        &body,
    )
    .await
    .map_err(|e| match e {
        zbus::Error::MethodError(_, Some(detail), _) => detail,
        other => other.to_string(),
    })
}

/// "open", "locked", "unlocked", "hidden" (personal computers: open), or
/// "view-only" for a User in an organization (Milestone 19).
async fn check_access() -> String {
    let answer: String = match system_call("AppearanceAccess", ()).await {
        Ok(reply) => reply.body().deserialize().unwrap_or_else(|_| "open".into()),
        Err(_) => "open".into(),
    };
    if answer == "hidden" {
        return answer;
    }
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    if purpose.is_organization() {
        let role = tokio::task::spawn_blocking(|| {
            meridian_shell::home_source::work_status().and_then(|s| s.role)
        })
        .await
        .ok()
        .flatten();
        if role.as_deref() == Some("user") {
            return "view-only".into();
        }
    }
    answer
}

impl App {
    /// The window switcher's button and border colours now.
    fn switcher_colors(&self) -> ((u8, u8, u8), (u8, u8, u8)) {
        let accent = self.appearance.colors.accent;
        let or = |key: &str, default: &str| {
            let v = self.value(key);
            if v.is_empty() {
                default.to_string()
            } else {
                v
            }
        };
        meridian_shell::switcher_colors::resolve_colors(
            &or("button_color", "accent"),
            &or("border_and_icon_color", "auto"),
            (accent.r, accent.g, accent.b),
        )
    }

    fn reload(&mut self) {
        self.look = Look::load();
        self.appearance = Appearance::load(true);
        let (purpose, _) =
            meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
        self.organization = purpose.is_organization();
        self.layers = Layers::load(&SettingsDirs::installed(true), purpose);
        self.transparency = ((1.0 - self.appearance.panel_opacity) * 100.0) as f32;
        self.bar_transparency = f32::from(self.appearance.top_bar_transparency);
        self.previews.clear();
    }

    fn value(&self, key: &str) -> String {
        self.layers
            .get(section_of(key), key)
            .map(|e| match e.value {
                toml::Value::String(s) => s,
                other => other.to_string(),
            })
            .unwrap_or_default()
    }

    /// IT fixed this setting.
    fn managed(&self, key: &str) -> bool {
        self.layers
            .get(section_of(key), key)
            .is_some_and(|e| e.locked)
    }

    /// Changes are possible now.
    fn can_change(&self) -> bool {
        matches!(self.access, Access::Open | Access::Unlocked)
    }

    /// The wallpaper: everyone in an organization chooses their own (your
    /// answer), so a User can change it too.
    fn can_change_wallpaper(&self) -> bool {
        self.can_change() || self.access == Access::ViewOnly
    }

    fn preview(&mut self, pack: &str) -> Vec<image::Handle> {
        if let Some(p) = self.previews.get(pack) {
            return p.clone();
        }
        let tiles: Vec<image::Handle> = self
            .apps
            .iter()
            .take(6)
            .map(|a| image::Handle::from_rgba(28, 28, icon_packs::tile_rgba(pack, a, 28)))
            .collect();
        self.previews.insert(pack.to_string(), tiles.clone());
        tiles
    }
}

fn save(key: &'static str, value: String) -> Task<Message> {
    // Settings take TOML values: text is quoted.
    let toml = format!("\"{}\"", value.replace(['\\', '"'], ""));
    let section = section_of(key);
    Task::perform(
        async move { settings_call("Set", (section, key, toml.as_str())).await },
        Message::Saved,
    )
}

fn update(a: &mut App, message: Message) -> Task<Message> {
    match message {
        Message::Access(answer) => {
            a.access = match answer.as_str() {
                "locked" => Access::Locked(None),
                "unlocked" => Access::Unlocked,
                "hidden" => Access::Hidden,
                "view-only" => Access::ViewOnly,
                _ => Access::Open,
            };
        }
        Message::Unlock => {
            return Task::perform(
                async {
                    system_call("AuthorizeApp", ("appearance_studio",))
                        .await
                        .map(|_| ())
                },
                Message::Unlocked,
            );
        }
        Message::Unlocked(Ok(())) => return Task::perform(check_access(), Message::Access),
        Message::Unlocked(Err(e)) => {
            a.access = Access::Locked(Some(if e.contains("turned") {
                e
            } else {
                "The administrator password was not given.".into()
            }));
        }
        Message::Lock => {
            a.editing = None;
            return Task::perform(
                async {
                    let _ = system_call("LockAppearance", ()).await;
                    check_access().await
                },
                Message::Access,
            );
        }
        Message::Fonts(fonts) => a.fonts = fonts,
        Message::Page(page) => {
            a.page = page;
            a.editing = None;
        }
        Message::Font(shown) => {
            // The four built-in fonts keep their short setting names.
            let value = FONTS
                .iter()
                .find(|(_, name, family)| *name == shown || *family == shown)
                .map_or(shown, |(key, _, _)| (*key).to_string());
            return update(a, Message::Set("font", value));
        }
        Message::Set(key, value) => {
            if a.can_change() || (key == "wallpaper" && a.can_change_wallpaper()) {
                return save(key, value);
            }
        }
        Message::SetBar(design, shape) => {
            if a.can_change() {
                let mut tasks = vec![save("top_bar", design.to_string())];
                if !shape.is_empty() {
                    tasks.push(save("island_shape", shape.to_string()));
                }
                return Task::batch(tasks);
            }
        }
        Message::Reset(key) => {
            if a.can_change() {
                return Task::perform(
                    async move { settings_call("Reset", (section_of(key), key)).await },
                    Message::Saved,
                );
            }
        }
        Message::Saved(Ok(())) => {
            a.note = None;
            a.reload();
            let look = a.appearance.clone();
            let apps = a.apps.clone();
            // Other apps' colour files, in the background.
            return Task::perform(
                async move {
                    let _ = tokio::task::spawn_blocking(move || {
                        meridian_shell::app_themes::apply(&look, &apps)
                    })
                    .await;
                },
                |()| Message::Nothing,
            );
        }
        Message::Saved(Err(e)) => {
            a.note = Some((e, false));
            if a.organization {
                return Task::perform(check_access(), Message::Access);
            }
        }
        Message::Changed => a.reload(),
        Message::Focus(f) => a.focused = f,
        Message::Edit(key) => {
            let (button, border) = a.switcher_colors();
            let current = match key {
                "accent" => a.appearance.colors.accent,
                "title_bar" => a.appearance.colors.title_bar,
                "window_highlight" => a.appearance.colors.highlight,
                "text_color" => a.appearance.colors.text,
                _ => a.appearance.colors.surface,
            };
            let rgb = match key {
                "button_color" => button,
                "border_and_icon_color" => border,
                _ => (current.r, current.g, current.b),
            };
            a.editing = Some(Editor::new(key, rgb));
        }
        Message::Theme(key) => {
            if !a.can_change() {
                return Task::none();
            }
            // The card is the theme, all day (Light, Dark and Auto are
            // gone from here, your request).
            let mut tasks = vec![save("theme", key.to_string())];
            tasks.extend(manual_mode(a));
            // A theme brings its own font, top bar and see-through (D88):
            // earlier choices of these go back to the theme's.
            for setting in ["font", "top_bar", "top_bar_transparency", "transparency"] {
                if !a.managed(setting) && a.value(setting) != "auto" {
                    tasks.push(save(setting, "auto".to_string()));
                }
            }
            // Your themes come with their own wallpaper (D53): switch to it,
            // unless the person chose a picture of their own.
            let current = a.value("wallpaper");
            let built_in = current.is_empty()
                || current == "grey"
                || appearance::WALLPAPERS.iter().any(|(k, _)| *k == current);
            if built_in
                && !a.managed("wallpaper")
                && appearance::WALLPAPERS.iter().any(|(k, _)| *k == key)
            {
                tasks.push(save("wallpaper", key.to_string()));
            }
            return Task::batch(tasks);
        }
        Message::WheelAt(p) => {
            if let Some(e) = a.editing.as_mut() {
                e.pointer = p;
                if e.dragging {
                    e.pick();
                }
            }
        }
        Message::WheelDown => {
            if let Some(e) = a.editing.as_mut() {
                e.dragging = true;
                e.pick();
            }
        }
        Message::WheelUp => {
            if let Some(e) = a.editing.as_mut() {
                e.dragging = false;
            }
        }
        Message::Brightness(v) => {
            if let Some(e) = a.editing.as_mut() {
                e.v = v;
                e.hex = hex(e.rgb());
                e.wheel = image::Handle::from_rgba(WHEEL_PX, WHEEL_PX, wheel_pixels(WHEEL_PX, v));
            }
        }
        Message::Hex(t) => {
            if let Some(e) = a.editing.as_mut() {
                if let Some(rgb) = parse_hex(&t) {
                    let (h, s, v) = rgb_to_hsv(rgb);
                    if (v - e.v).abs() > f32::EPSILON {
                        e.wheel =
                            image::Handle::from_rgba(WHEEL_PX, WHEEL_PX, wheel_pixels(WHEEL_PX, v));
                    }
                    (e.h, e.s, e.v) = (h, s, v);
                }
                e.hex = t;
            }
        }
        Message::UseColor => {
            if let Some(e) = a.editing.take() {
                let value = hex(e.rgb());
                if e.key == "custom_background" {
                    let mut tasks = vec![
                        save("custom_background", value),
                        save("theme", "custom".into()),
                    ];
                    tasks.extend(manual_mode(a));
                    return Task::batch(tasks);
                }
                return save(e.key, value);
            }
        }
        Message::CancelEdit => a.editing = None,
        Message::Transparency(v) => a.transparency = v,
        Message::TransparencyDone => {
            return save("transparency", format!("{}", a.transparency.round() as u8));
        }
        Message::BarTransparency(v) => a.bar_transparency = v,
        Message::BarTransparencyDone => {
            return save(
                "top_bar_transparency",
                format!("{}", a.bar_transparency.round() as u8),
            );
        }
        Message::PackFolder(t) => a.pack_folder = t,
        Message::PackName(t) => a.pack_name = t,
        Message::MakePack => {
            if !a.can_change() {
                return Task::none();
            }
            let folder = std::path::PathBuf::from(a.pack_folder.trim());
            let name = a.pack_name.trim().to_string();
            let apps = a.apps.clone();
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || icon_packs::import(&folder, &name, &apps))
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                },
                Message::PackMade,
            );
        }
        Message::PackMade(result) => {
            let use_it = result.is_ok().then(|| a.pack_name.trim().to_string());
            a.report = Some(result);
            a.previews.clear();
            if let Some(name) = use_it {
                return save("icon_pack", format!("custom:{name}"));
            }
        }
        Message::DeletePack(name) => {
            if !a.can_change() {
                return Task::none();
            }
            let in_use = a.appearance.icon_pack == format!("custom:{name}");
            if let Err(e) = icon_packs::delete(&name) {
                a.note = Some((e, false));
            }
            a.previews.clear();
            if in_use {
                return save("icon_pack", "standard".into());
            }
        }
        Message::OwnPicture(t) => a.own_picture = t,
        Message::Browse(picture) => {
            let mut args = vec!["--choose".to_string(), "open".to_string()];
            if picture {
                args.extend(["--title".into(), "Choose a picture".into()]);
            } else {
                args.extend([
                    "--folders".into(),
                    "--title".into(),
                    "Choose the folder of icons".into(),
                ]);
            }
            return Task::perform(
                async move {
                    let out = tokio::process::Command::new("meridian-nexus")
                        .args(args)
                        .output()
                        .await
                        .ok()?;
                    out.status.success().then(|| {
                        String::from_utf8_lossy(&out.stdout)
                            .lines()
                            .next()
                            .unwrap_or_default()
                            .to_string()
                    })
                },
                move |chosen| Message::Browsed(picture, chosen),
            );
        }
        Message::Browsed(picture, chosen) => {
            if let Some(path) = chosen.filter(|p| p.starts_with('/')) {
                if picture {
                    a.own_picture = path;
                    return update(a, Message::UseOwnPicture);
                }
                a.pack_folder = path;
            }
        }
        Message::UseOwnPicture => {
            let path = a.own_picture.trim().to_string();
            match check_picture(&path) {
                Ok(()) => return save("wallpaper", path),
                Err(e) => a.note = Some((e, false)),
            }
        }
        Message::Nothing => {}
    }
    Task::none()
}

/// A person's own wallpaper: a PNG or JPEG file, given by its full path,
/// that can be read.
fn check_picture(path: &str) -> Result<(), String> {
    use meridian_config::appearance::Wallpaper;
    if !matches!(Wallpaper::parse(path), Wallpaper::Own(_)) {
        return Err("Give the full path of a PNG or JPEG picture.".into());
    }
    ::image::image_dimensions(path)
        .map(|_| ())
        .map_err(|_| "That picture could not be read.".to_string())
}

/// A small preview of a picture file, as an image the window can show.
fn preview_of(path: &std::path::Path) -> Option<image::Handle> {
    let picture = ::image::open(path).ok()?;
    let small = picture.resize_to_fill(160, 90, ::image::imageops::FilterType::Triangle);
    let rgba = small.to_rgba8();
    Some(image::Handle::from_rgba(160, 90, rgba.into_raw()))
}

// ------------------------------------------------------------ drawing

fn bold() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    }
}

fn heading<'a>(look: Look, label: &'a str) -> Element<'a, Message> {
    container(text(label).size(15).font(bold()).color(look.text))
        .padding(iced::Padding::from([18, 0]).bottom(8))
        .into()
}

fn card<'a>(look: Look, content: Element<'a, Message>) -> Element<'a, Message> {
    container(content)
        .padding(14)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            border: Border {
                color: look.line,
                width: 1.0,
                radius: look.radius.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A choice: highlighted with the accent when chosen.
fn choice<'a>(
    look: Look,
    content: Element<'a, Message>,
    chosen: bool,
    press: Option<Message>,
) -> Element<'a, Message> {
    button(content)
        .padding(6)
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hover.then_some(Background::Color(Color {
                    a: 0.06,
                    ..look.ink
                })),
                text_color: look.text,
                border: Border {
                    color: if chosen {
                        look.accent
                    } else {
                        Color::TRANSPARENT
                    },
                    width: 2.0,
                    radius: (look.radius + 2.0).into(),
                },
                ..button::Style::default()
            }
        })
        .on_press_maybe(press)
        .into()
}

fn small_button<'a>(look: Look, label: &'a str, press: Option<Message>) -> Element<'a, Message> {
    button(text(label).size(13))
        .padding(iced::Padding::from([6, 12]))
        .style(look.secondary())
        .on_press_maybe(press)
        .into()
}

fn swatch<'a>(c: Color, w: f32, h: f32) -> Element<'a, Message> {
    container(Space::new())
        .width(w)
        .height(h)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(c)),
            border: Border {
                color: Color {
                    a: 0.25,
                    ..Color::BLACK
                },
                width: 1.0,
                radius: 4.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A theme card: a little window in the theme's colours.
fn theme_card<'a>(a: &App, key: &'static str, name: &'static str) -> Element<'a, Message> {
    let look = a.look;
    let tokens = meridian_config::Tokens::installed_or_built_in();
    let colors = if key == "custom" {
        let bg = appearance::color_setting(Some(&a.value("custom_background")))
            .unwrap_or(tokens.dark.surface);
        appearance::custom_colors(&tokens, bg)
    } else {
        appearance::resolve(&tokens, |k| (k == "theme").then(|| key.to_string())).colors
    };
    let alpha = if key == "custom" {
        1.0
    } else {
        tokens.palette(key).panel_opacity.unwrap_or(1.0).max(0.8) as f32
    };
    let surface = Color {
        a: alpha,
        ..iced(colors.surface)
    };
    let mini = container(column![
        container(Space::new())
            .height(10)
            .width(Length::Fill)
            .style(move |_: &Theme| {
                container::Style {
                    background: Some(Background::Color(iced(colors.title_bar))),
                    ..container::Style::default()
                }
            }),
        container(
            column![
                text("Aa").size(13).font(bold()).color(iced(colors.text)),
                text("Text").size(9).color(iced(colors.text_2)),
                swatch(iced(colors.accent), 30.0, 8.0),
            ]
            .spacing(3)
        )
        .padding(6),
    ])
    .width(112)
    .height(70)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(surface)),
        border: Border {
            color: iced(colors.accent),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..container::Style::default()
    });
    // The wallpaper grey behind, so see-through themes show it.
    let backdrop = container(mini)
        .padding(6)
        .style(|_: &Theme| container::Style {
            background: Some(Background::Color(Color::from_rgb8(0x5A, 0x5E, 0x65))),
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let content = column![backdrop, text(name).size(13).color(look.text)]
        .spacing(6)
        .align_x(Alignment::Center);
    let press = if !a.can_change() || a.managed("theme") {
        None
    } else if key == "custom" {
        Some(Message::Edit("custom_background"))
    } else {
        Some(Message::Theme(key))
    };
    choice(look, content.into(), a.appearance.theme == key, press)
}

fn wheel_editor(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let Some(e) = a.editing.as_ref() else {
        return Space::new().into();
    };
    let (x, y) = wheel_spot(e.h, e.s, WHEEL_PX as f32);
    let marker = container(Space::new())
        .width(12)
        .height(12)
        .style(|_: &Theme| container::Style {
            border: Border {
                color: Color::WHITE,
                width: 2.0,
                radius: 6.0.into(),
            },
            ..container::Style::default()
        });
    let wheel = mouse_area(iced::widget::stack![
        image(e.wheel.clone())
            .width(WHEEL_PX as f32)
            .height(WHEEL_PX as f32),
        iced::widget::pin(marker).position(Point::new(x - 6.0, y - 6.0)),
    ])
    .on_move(Message::WheelAt)
    .on_press(Message::WheelDown)
    .on_release(Message::WheelUp)
    .on_exit(Message::WheelUp)
    .interaction(iced::mouse::Interaction::Crosshair);
    let (r, g, b) = e.rgb();
    let title = COLOR_KEYS
        .iter()
        .chain(SWITCHER_KEYS.iter())
        .find(|(k, _)| *k == e.key)
        .map(|(_, n)| *n)
        .unwrap_or("Custom theme color");
    let readable = if e.key == "text_color" {
        let surface = a.appearance.colors.surface;
        let ratio = meridian_config::Color::new(r, g, b).contrast(surface);
        (ratio < 4.5).then(|| format!("Hard to read on this theme (contrast {ratio:.1}:1)"))
    } else {
        None
    };
    let mut side = column![
        text(title).size(14).font(bold()).color(look.text),
        text("Click or drag on the wheel to choose; the slider sets the brightness.")
            .size(12)
            .color(look.text_2),
        swatch(Color::from_rgb8(r, g, b), 120.0, 36.0),
        row![
            text("Brightness").size(12).color(look.text_2),
            slider(0.05..=1.0, e.v, Message::Brightness)
                .step(0.01_f32)
                .width(160),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text_input("#8F86FF", &e.hex)
            .on_input(Message::Hex)
            .width(120)
            .size(13),
    ]
    .spacing(10);
    if let Some(w) = readable {
        side = side.push(text(w).size(12).color(look.amber));
    }
    side = side.push(
        row![
            button(text("Use this color").size(13))
                .padding(iced::Padding::from([6, 12]))
                .style(look.primary())
                .on_press(Message::UseColor),
            small_button(look, "Cancel", Some(Message::CancelEdit)),
        ]
        .spacing(8),
    );
    card(look, row![wheel, side].spacing(20).into())
}

fn colors_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let mut col = Column::new().spacing(10);
    for (key, label) in COLOR_KEYS {
        let raw = a.value(key);
        let auto = raw == "auto" || raw.is_empty();
        let current = match key {
            "accent" => a.appearance.colors.accent,
            "title_bar" => a.appearance.colors.title_bar,
            "window_highlight" => a.appearance.colors.highlight,
            _ => a.appearance.colors.text,
        };
        let managed = a.managed(key);
        let state = if managed {
            "Managed".to_string()
        } else if auto {
            "Automatic".to_string()
        } else {
            current.hex()
        };
        let can = a.can_change() && !managed;
        let mut parts: Vec<Element<'_, Message>> = vec![
            text(label)
                .size(14)
                .color(look.text)
                .width(Length::Fill)
                .into(),
            text(state).size(12).color(look.text_2).into(),
            button(swatch(iced(current), 44.0, 22.0))
                .padding(0)
                .style(|_, _| button::Style::default())
                .on_press_maybe(can.then_some(Message::Edit(key)))
                .into(),
            small_button(
                look,
                "Reset",
                (can && !auto).then_some(Message::Reset(key)),
            ),
        ];
        if a.rtl {
            parts.reverse();
        }
        col = col.push(
            Row::with_children(parts)
                .spacing(12)
                .align_y(Alignment::Center),
        );
    }
    if appearance::text_contrast(&a.appearance.colors) < 4.5 {
        col = col.push(
            text("The text color is hard to read on this theme.")
                .size(12)
                .color(look.amber),
        );
    }
    card(look, col.into())
}

/// Choosing a card makes it the theme all day: an earlier Light, Dark or
/// Auto choice (D42, no longer shown, your request) is set back to plain.
fn manual_mode(a: &App) -> Option<Task<Message>> {
    let mode = a.value("mode");
    (!a.managed("mode") && !mode.is_empty() && mode != "manual")
        .then(|| save("mode", "manual".into()))
}

/// The window switcher's colours (moved here from Settings → Keyboard,
/// D42): full colour pickers, each with Reset.
fn switcher_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let (button_rgb, border_rgb) = a.switcher_colors();
    let mut col = Column::new().spacing(10);
    for (key, label) in SWITCHER_KEYS {
        let raw = a.value(key);
        let (auto_word, current) = if key == "button_color" {
            ("accent", button_rgb)
        } else {
            ("auto", border_rgb)
        };
        let auto = raw.is_empty() || raw.eq_ignore_ascii_case(auto_word);
        let managed = a.managed(key);
        let state = if managed {
            "Managed".to_string()
        } else if auto && key == "button_color" {
            "Accent color".to_string()
        } else if auto {
            "Automatic".to_string()
        } else {
            hex(current)
        };
        let can = a.can_change() && !managed;
        let c = Color::from_rgb8(current.0, current.1, current.2);
        let mut parts: Vec<Element<'_, Message>> = vec![
            text(label)
                .size(14)
                .color(look.text)
                .width(Length::Fill)
                .into(),
            text(state).size(12).color(look.text_2).into(),
            button(swatch(c, 44.0, 22.0))
                .padding(0)
                .style(|_, _| button::Style::default())
                .on_press_maybe(can.then_some(Message::Edit(key)))
                .into(),
            small_button(look, "Reset", (can && !auto).then_some(Message::Reset(key))),
        ];
        if a.rtl {
            parts.reverse();
        }
        col = col.push(
            Row::with_children(parts)
                .spacing(12)
                .align_y(Alignment::Center),
        );
    }
    col = col.push(
        text(
            "Automatic picks dark or white icons to suit the button. The style (Icons or \
             List) is in Settings → Keyboard.",
        )
        .size(12)
        .color(look.text_2),
    );
    card(look, col.into())
}

fn transparency_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let can = a.can_change() && !a.managed("transparency");
    let percent = a.transparency.round() as u8;
    let slider: Element<'_, Message> = if can {
        slider(
            0.0..=f32::from(appearance::MAX_TRANSPARENCY),
            a.transparency,
            Message::Transparency,
        )
        .step(1.0_f32)
        .on_release(Message::TransparencyDone)
        .into()
    } else {
        text("Managed").size(12).color(look.text_2).into()
    };
    let auto = a.value("transparency") == "auto";
    card(
        look,
        column![
            row![
                text("Window transparency")
                    .size(14)
                    .color(look.text)
                    .width(Length::Fill),
                text(if auto {
                    format!("{percent}% (the theme's own)")
                } else {
                    format!("{percent}%")
                })
                .size(12)
                .color(look.text_2),
                small_button(
                    look,
                    "Use the theme's own",
                    (can && !auto).then_some(Message::Reset("transparency"))
                ),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            slider,
            slider_legend(look, can, appearance::MAX_TRANSPARENCY),
            text("Menus, panels and Meridian's own windows. Other apps stay solid.")
                .size(12)
                .color(look.text_2),
            Space::new().height(6),
            bar_transparency(a),
        ]
        .spacing(10)
        .into(),
    )
}

/// The marks under a transparency slider (your request): solid at the
/// start, see-through at the end, so it's clear which way is which.
fn slider_legend<'a>(look: Look, shown: bool, max: u8) -> Element<'a, Message> {
    if !shown {
        return Space::new().into();
    }
    use iced::alignment::Horizontal;
    // Three equal parts, so the middle mark sits under the slider's middle.
    let mark = |s: String, at: Horizontal| {
        text(s)
            .size(11)
            .color(look.text_2)
            .width(Length::Fill)
            .align_x(at)
    };
    row![
        mark("0% Solid".to_string(), Horizontal::Left),
        mark(format!("{}%", max / 2), Horizontal::Center),
        mark(format!("{max}% See-through"), Horizontal::Right),
    ]
    .into()
}

/// The name shown for a font family: the built-in fonts' own names
/// ("Inter", not "Inter Variable").
fn shown_font_name(family: &str) -> String {
    FONTS
        .iter()
        .find(|(_, _, f)| *f == family)
        .map_or(family, |(_, name, _)| *name)
        .to_string()
}

/// Every font on the computer people can choose (your request, D80):
/// ordinary text fonts that have Latin letters, not monospaced, emoji or
/// symbol fonts. Sorted by name.
fn installed_fonts() -> Vec<String> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let mut chosen = std::collections::BTreeSet::new();
    let mut refused = std::collections::HashSet::new();
    for face in db.faces() {
        let Some((family, _)) = face.families.first() else {
            continue;
        };
        if face.monospaced || chosen.contains(family) || refused.contains(family) {
            continue;
        }
        // Emoji and symbol fonts, and the Chinese, Japanese and Korean
        // fonts (their Latin letters are another font's).
        let odd = ["Emoji", "Symbol", "Math", "Music", "Icons", "Dingbats", "CJK", "D050000L"]
            .iter()
            .any(|w| family.contains(w));
        let latin = !odd
            && appearance::font_family_name(family).is_some()
            && db
                .with_face_data(face.id, |data, index| {
                    ttf_parser::Face::parse(data, index).ok().map(|f| {
                        "AaBbZz09éß".chars().all(|c| f.glyph_index(c).is_some())
                    })
                })
                .flatten()
                .unwrap_or(false);
        if latin {
            chosen.insert(family.clone());
        } else {
            refused.insert(family.clone());
        }
    }
    let mut names: Vec<String> = chosen.iter().map(|f| shown_font_name(f)).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

fn fonts_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let can = a.can_change() && !a.managed("font");
    let current = shown_font_name(a.appearance.font_family);
    let mut options = a.fonts.clone();
    if !options.contains(&current) {
        options.push(current.clone());
    }
    let chooser: Element<'_, Message> = if can {
        pick_list(options, Some(current.clone()), Message::Font)
            .text_size(14)
            .padding(8)
            .width(300)
            .into()
    } else {
        text(format!("{current} (managed)"))
            .size(14)
            .color(look.text_2)
            .into()
    };
    let family = Font::with_name(a.appearance.font_family);
    card(
        look,
        column![
            row![
                text("Used everywhere in Meridian and in other apps")
                    .size(14)
                    .color(look.text)
                    .width(Length::Fill),
                chooser,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            text("Aa  The quick brown fox jumps over the lazy dog")
                .size(20)
                .font(family)
                .color(look.text),
            text("Fonts you add to the computer appear in this list too.")
                .size(12)
                .color(look.text_2),
        ]
        .spacing(10)
        .into(),
    )
}

/// A small drawing of a top bar design: `design` is full, floating or
/// islands, `shape` the islands' shape, `edges` the glowing outline colours
/// (two, alternating) when that is on.
fn bar_preview<'a>(
    design: &str,
    shape: &str,
    edges: Option<(Color, Color)>,
    look: Look,
) -> Element<'a, Message> {
    let dark = Color::from_rgba8(0x0A, 0x0B, 0x10, 0.75);
    let block = |w: Length, r: f32, edge: Option<Color>| -> Element<'a, Message> {
        container(Space::new())
            .width(w)
            .height(14)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(dark)),
                border: Border {
                    radius: r.into(),
                    color: edge.unwrap_or(Color::TRANSPARENT),
                    width: if edge.is_some() { 1.0 } else { 0.0 },
                },
                ..container::Style::default()
            })
            .into()
    };
    let island = |w: u32, i: usize| -> Element<'a, Message> {
        let edge = edges.map(|(a, b)| if i.is_multiple_of(2) { a } else { b });
        match shape {
            "parallelogram" => image(parallelogram(w, 14, dark, edge, i == 0, i == 3))
                .width(w as f32)
                .height(14)
                .into(),
            "rectangle" => block(Length::Fixed(w as f32), 1.0, edge),
            _ => block(Length::Fixed(w as f32), 7.0, edge),
        }
    };
    let bar: Element<'a, Message> = match design {
        "floating" => container(block(Length::Fill, 6.0, None)).padding(4).into(),
        "islands" => container(
            row![
                island(32, 0),
                Space::new().width(Length::Fill),
                island(28, 1),
                island(32, 2),
                island(26, 3),
            ]
            .spacing(2),
        )
        .padding(4)
        .into(),
        _ => block(Length::Fill, 0.0, None),
    };
    container(column![bar, Space::new().height(Length::Fill)])
        .width(150)
        .height(56)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color::from_rgb8(0x5A, 0x5E, 0x65))),
            border: Border {
                color: look.line,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A small parallelogram picture (for the previews), `w` by `h` pixels,
/// leaning right as steeply as the bar's, filled with `fill` and edged with
/// `edge` if given. `upright_left` / `upright_right`: that side is straight
/// (the bar's outer ends).
fn parallelogram(
    w: u32,
    h: u32,
    fill: Color,
    edge: Option<Color>,
    upright_left: bool,
    upright_right: bool,
) -> image::Handle {
    let skew = h as f32 * 0.75;
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (mut inside, mut line) = (0u32, 0u32);
            for sy in 0..4 {
                for sx in 0..4 {
                    let fx = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let fy = y as f32 + (sy as f32 + 0.5) / 4.0;
                    let shift = skew * (1.0 - fy / h as f32);
                    let l = if upright_left { 0.0 } else { shift };
                    let r = if upright_right {
                        w as f32
                    } else {
                        w as f32 - skew + shift
                    };
                    if fx < l || fx > r {
                        continue;
                    }
                    inside += 1;
                    let near = fx - l < 1.0 || r - fx < 1.0 || fy < 1.0 || fy > h as f32 - 1.0;
                    if edge.is_some() && near {
                        line += 1;
                    }
                }
            }
            let fill_a = fill.a * (inside - line) as f32 / 16.0;
            let line_a = line as f32 / 16.0;
            let e = edge.unwrap_or(fill);
            let a = fill_a + line_a;
            let mix = |f: f32, g: f32| {
                if a > 0.0 {
                    ((f * fill_a + g * line_a) / a * 255.0).round() as u8
                } else {
                    0
                }
            };
            px.extend_from_slice(&[
                mix(fill.r, e.r),
                mix(fill.g, e.g),
                mix(fill.b, e.b),
                (a.min(1.0) * 255.0).round() as u8,
            ]);
        }
    }
    image::Handle::from_rgba(w, h, px)
}

fn wallpaper_section(a: &App) -> Element<'_, Message> {
    use meridian_config::appearance::{Wallpaper, WALLPAPERS};
    let look = a.look;
    let can = a.can_change_wallpaper() && !a.managed("wallpaper");
    let current = a.appearance.wallpaper.setting();
    let card_for = |key: String, name: String| -> Element<'_, Message> {
        let picture: Element<'_, Message> = match a.walls.get(&key) {
            Some(h) => image(h.clone()).width(160).height(90).into(),
            // The grey, or a picture not drawn yet.
            None => container(Space::new())
                .width(160)
                .height(90)
                .style(|_: &Theme| container::Style {
                    background: Some(Background::Color(Color::from_rgb8(0x5A, 0x5E, 0x65))),
                    ..container::Style::default()
                })
                .into(),
        };
        choice(
            look,
            column![picture, text(name).size(13).color(look.text)]
                .spacing(6)
                .into(),
            current == key,
            can.then(|| Message::Set("wallpaper", key.clone())),
        )
    };
    let mut row_ = Row::new().spacing(8);
    for (key, name) in WALLPAPERS {
        row_ = row_.push(card_for(key.to_string(), name.to_string()));
    }
    if let Wallpaper::Own(p) = &a.appearance.wallpaper {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        row_ = row_.push(card_for(current.clone(), name));
    }
    let own = row![
        text_input("/home/you/Pictures/photo.jpg", &a.own_picture)
            .on_input(Message::OwnPicture)
            .size(13),
        small_button(look, "Choose…", can.then_some(Message::Browse(true))),
        button(text("Use my own picture").size(13))
            .padding(iced::Padding::from([6, 12]))
            .style(look.primary())
            .on_press_maybe(
                (can && !a.own_picture.trim().is_empty()).then_some(Message::UseOwnPicture)
            ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let mut col = column![row_.wrap(), own].spacing(12);
    if a.managed("wallpaper") {
        col = col.push(
            text("Managed by your organization")
                .size(12)
                .color(look.text_2),
        );
    }
    card(look, col.into())
}

/// What one page shows (D83).
fn page_body(a: &App) -> Element<'_, Message> {
    let look = a.look;
    match a.page {
        Page::Theme => {
            let mut themes = Row::new().spacing(8);
            for (key, name) in THEMES {
                themes = themes.push(theme_card(a, key, name));
            }
            card(look, themes.wrap().into())
        }
        Page::Wallpaper => wallpaper_section(a),
        Page::Colors => {
            let switcher_editing = a
                .editing
                .as_ref()
                .is_some_and(|e| section_of(e.key) == "switcher");
            let mut col = Column::new().push(colors_section(a));
            if a.editing.is_some() && !switcher_editing {
                col = col.push(Space::new().height(10)).push(wheel_editor(a));
            }
            col = col
                .push(heading(look, "Window switcher"))
                .push(switcher_section(a));
            if switcher_editing {
                col = col.push(Space::new().height(10)).push(wheel_editor(a));
            }
            col.into()
        }
        Page::TopBar => bar_section(a),
        Page::FontAndTransparency => column![
            fonts_section(a),
            heading(look, "Transparency"),
            transparency_section(a),
            heading(look, "Blur"),
            blur_section(a),
        ]
        .into(),
        Page::Icons => packs_section(a),
    }
}

/// The side list of pages, like Settings' (D83).
fn side_list(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let mut col = Column::new().spacing(2);
    for page in Page::ALL {
        let chosen = page == a.page;
        let mut items: Vec<Element<'_, Message>> = vec![
            image(symbols::handle(
                page.symbol(),
                16,
                meridian_shell::style::rgb(if chosen { look.on_accent } else { look.text_2 }),
            ))
            .width(16)
            .height(16)
            .into(),
            text(page.title()).size(14).into(),
        ];
        if a.rtl {
            items.reverse();
        }
        col = col.push(
            button(
                Row::with_children(items)
                    .spacing(10)
                    .align_y(Alignment::Center),
            )
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |_, status| {
                    let hover =
                        matches!(status, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: if chosen {
                            Some(Background::Color(look.accent))
                        } else if hover {
                            Some(Background::Color(look.surface_2))
                        } else {
                            None
                        },
                        text_color: if chosen { look.on_accent } else { look.text },
                        border: Border {
                            radius: 6.0.into(),
                            ..Border::default()
                        },
                        ..button::Style::default()
                    }
                })
                .on_press(Message::Page(page)),
        );
    }
    container(col)
        .width(SIDEBAR_W)
        .height(Length::Fill)
        .padding(12)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            ..container::Style::default()
        })
        .into()
}

fn bar_section(a: &App) -> Element<'_, Message> {
    use meridian_config::appearance::{IslandShape, TopBarStyle};
    let look = a.look;
    let can = a.can_change() && !a.managed("top_bar") && !a.managed("island_shape");
    let current_shape = match a.appearance.island_shape {
        IslandShape::Rounded => "rounded",
        IslandShape::Rectangle => "rectangle",
        IslandShape::Parallelogram => "parallelogram",
    };
    let current = match a.appearance.top_bar {
        TopBarStyle::Full => ("full", ""),
        TopBarStyle::Floating => ("floating", ""),
        TopBarStyle::Islands => ("islands", current_shape),
    };
    let islands = current.0 == "islands";
    let c = a.appearance.colors;
    let edges = a
        .appearance
        .island_outline
        .then(|| (iced(c.accent), iced(c.accent_2)));
    // Every design as its own picture (your answer after D34).
    let mut designs = Row::new().spacing(10);
    for (design, shape, name) in [
        ("full", "", "Full width"),
        ("floating", "", "Floating"),
        ("islands", "rounded", "Rounded islands"),
        ("islands", "rectangle", "Rectangle islands"),
        ("islands", "parallelogram", "Parallelogram islands"),
    ] {
        designs = designs.push(choice(
            look,
            column![
                bar_preview(design, shape, edges, look),
                text(name).size(13).color(look.text)
            ]
            .spacing(6)
            .into(),
            current == (design, shape),
            can.then_some(Message::SetBar(design, shape)),
        ));
    }
    let mut col = column![designs.wrap()].spacing(14);

    // Glowing edges on islands (your answer after D34).
    if islands {
        let can_edge = a.can_change() && !a.managed("island_outline");
        let on = a.appearance.island_outline;
        let mut row_edge = Row::new().spacing(10).align_y(Alignment::Center);
        row_edge = row_edge.push(
            column![
                text("Glowing outline").size(14).color(look.text),
                text("Islands get coloured edges in the theme's accent colours.")
                    .size(12)
                    .color(look.text_2),
            ]
            .spacing(2)
            .width(Length::Fill),
        );
        for (key, name) in [("on", "On"), ("off", "Off")] {
            row_edge = row_edge.push(choice(
                look,
                text(name).size(13).color(look.text).into(),
                on == (key == "on"),
                can_edge.then(|| Message::Set("island_outline", key.to_string())),
            ));
        }
        col = col.push(row_edge);
    }

    card(look, col.into())
}

/// Blur behind see-through windows and the top bar (stage 3 of D88): on
/// or off. Only some themes have blur; the others say so.
fn blur_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let can = a.can_change() && !a.managed("blur");
    let on = a.appearance.blur;
    let has = a.appearance.style.blur;
    let note = if has {
        "The desktop shows softly blurred behind see-through windows and the top bar. Turning it off can make an older computer faster."
    } else {
        "This theme has no blur. Obsidian Glow, Smoked Bento, Riced, Cyberpunk and Prism Glass do."
    };
    let mut row_blur = Row::new().spacing(10).align_y(Alignment::Center);
    row_blur = row_blur.push(
        column![
            text("Blur").size(14).color(look.text),
            text(note).size(12).color(look.text_2),
        ]
        .spacing(2)
        .width(Length::Fill),
    );
    for (key, name) in [("on", "On"), ("off", "Off")] {
        row_blur = row_blur.push(choice(
            look,
            text(name).size(13).color(look.text).into(),
            on == (key == "on"),
            can.then(|| Message::Set("blur", key.to_string())),
        ));
    }
    card(look, row_blur.into())
}

/// How see-through the top bar is (your request after D34), shown with the
/// window transparency (D83).
fn bar_transparency(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let can_see = a.can_change() && !a.managed("top_bar_transparency");
    let auto = a.value("top_bar_transparency") == "auto";
    let percent = a.bar_transparency.round() as u8;
    let bar_slider: Element<'_, Message> = if can_see {
        slider(
            0.0..=f32::from(appearance::MAX_BAR_TRANSPARENCY),
            a.bar_transparency,
            Message::BarTransparency,
        )
        .step(1.0_f32)
        .on_release(Message::BarTransparencyDone)
        .into()
    } else {
        text("Managed").size(12).color(look.text_2).into()
    };
    column![
            row![
                text("Top bar transparency")
                    .size(14)
                    .color(look.text)
                    .width(Length::Fill),
                text(if auto {
                    format!("{percent}% (standard)")
                } else if percent == 0 {
                    "0% (solid)".to_string()
                } else {
                    format!("{percent}%")
                })
                .size(12)
                .color(look.text_2),
                small_button(
                    look,
                    "Standard",
                    (can_see && !auto).then_some(Message::Reset("top_bar_transparency"))
                ),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            bar_slider,
            slider_legend(look, can_see, appearance::MAX_BAR_TRANSPARENCY),
        ]
        .spacing(10)
        .into()
}

fn packs_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let can = a.can_change() && !a.managed("icon_pack");
    let mut list = Column::new().spacing(8);
    let mut packs: Vec<(String, String, bool)> = vec![
        ("standard".into(), "Standard tiles".into(), false),
        ("outline".into(), "Outline".into(), false),
        ("monochrome".into(), "Monochrome".into(), false),
    ];
    for name in icon_packs::list() {
        packs.push((format!("custom:{name}"), name, true));
    }
    for (key, name, custom) in packs {
        let tiles = a.previews.get(&key).cloned().unwrap_or_default();
        let mut strip = Row::new().spacing(6);
        for t in tiles {
            strip = strip.push(image(t).width(28).height(28));
        }
        let in_use = a.appearance.icon_pack == key;
        let mut parts: Vec<Element<'_, Message>> = vec![
            text(name.clone())
                .size(14)
                .color(look.text)
                .width(180)
                .into(),
            strip.width(Length::Fill).into(),
        ];
        if in_use {
            parts.push(text("In use").size(12).color(look.accent).into());
        } else {
            parts.push(small_button(
                look,
                "Use",
                can.then(|| Message::Set("icon_pack", key.clone())),
            ));
        }
        if custom {
            parts.push(small_button(
                look,
                "Delete",
                can.then(|| Message::DeletePack(name.clone())),
            ));
        }
        if a.rtl {
            parts.reverse();
        }
        list = list.push(
            Row::with_children(parts)
                .spacing(12)
                .align_y(Alignment::Center),
        );
    }
    // Upload your own.
    let ready = can && !a.pack_folder.trim().is_empty() && !a.pack_name.trim().is_empty();
    list = list.push(
        container(
            column![
                text("Upload your own")
                    .size(14)
                    .font(bold())
                    .color(look.text),
                text(
                    "A folder of PNG or SVG pictures named after the apps they replace, \
                      like brave.png or pdf-reader.svg. Apps without a picture keep the \
                      standard tile."
                )
                .size(12)
                .color(look.text_2),
                row![
                    text_input("Folder", &a.pack_folder)
                        .on_input(Message::PackFolder)
                        .size(13),
                    small_button(look, "Choose…", can.then_some(Message::Browse(false))),
                    text_input("Pack name", &a.pack_name)
                        .on_input(Message::PackName)
                        .size(13)
                        .width(180),
                    button(text("Make pack").size(13))
                        .padding(iced::Padding::from([6, 12]))
                        .style(look.primary())
                        .on_press_maybe(ready.then_some(Message::MakePack)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(8),
        )
        .padding(iced::Padding::ZERO.top(10)),
    );
    match &a.report {
        Some(Ok(report)) => {
            let mut r = Column::new().spacing(2);
            r = r.push(
                text(format!(
                    "{} matched, {} skipped",
                    report.matched.len(),
                    report.skipped.len()
                ))
                .size(13)
                .color(look.green),
            );
            for (file, app) in &report.matched {
                r = r.push(
                    text(format!("\u{2713} {file} \u{2192} {app}"))
                        .size(12)
                        .color(look.text_2),
                );
            }
            for (file, why) in &report.skipped {
                r = r.push(
                    text(format!("\u{2715} {file}: {why}"))
                        .size(12)
                        .color(look.amber),
                );
            }
            list = list.push(r);
        }
        Some(Err(e)) => list = list.push(text(e.clone()).size(12).color(look.red)),
        None => {}
    }
    // Apps from Flathub: the pack's tiles or their own icons (your answer).
    let can_own = a.can_change() && !a.managed("flathub_icons");
    let own = a.appearance.flathub_own_icons;
    let mut row_own = Row::new().spacing(10).align_y(Alignment::Center);
    row_own = row_own.push(
        column![
            text("Apps from Flathub").size(14).color(look.text),
            text("Show them with Amana's icons, or with the icons they come with.")
                .size(12)
                .color(look.text_2),
        ]
        .spacing(2)
        .width(Length::Fill),
    );
    for (key, name) in [("amana", "Amana icons"), ("own", "Default Icons")] {
        row_own = row_own.push(choice(
            look,
            text(name).size(13).color(look.text).into(),
            own == (key == "own"),
            can_own.then(|| Message::Set("flathub_icons", key.to_string())),
        ));
    }
    list = list.push(container(row_own).padding(iced::Padding::ZERO.top(10)));
    card(look, list.into())
}

fn locked_view(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let (title, body, unlock) = match &a.access {
        Access::Hidden => (
            "Appearance Studio is turned off",
            "Your organization has turned appearance changes off on this computer.".to_string(),
            false,
        ),
        Access::Locked(why) => (
            "Administrator access needed",
            why.clone().unwrap_or_else(|| {
                "Your organization requires the administrator password to change the \
                 appearance. Changes are recorded."
                    .into()
            }),
            true,
        ),
        _ => ("Checking…", String::new(), false),
    };
    let mut col = column![
        text(title).size(20).font(bold()).color(look.text),
        text(body).size(14).color(look.text_2),
    ]
    .spacing(10)
    .max_width(460)
    .align_x(Alignment::Center);
    if unlock {
        col = col.push(
            button(text("Unlock").size(14))
                .padding(iced::Padding::from([8, 18]))
                .style(look.primary())
                .on_press(Message::Unlock),
        );
    }
    container(col).center(Length::Fill).into()
}

/// The line between the side list and the page, in the window outline's
/// colour (your request, as in Nexus).
fn divider<'a>(a: &App) -> Element<'a, Message> {
    let colour = meridian_shell::style::outline(a.look, a.focused);
    container(Space::new())
        .width(2)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(colour)),
            ..container::Style::default()
        })
        .into()
}

fn view(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let body: Element<'_, Message> = match a.access {
        Access::Open | Access::Unlocked | Access::ViewOnly => {
            // No name heading: the title bar already says "Appearance
            // Studio" (your request). Only the Lock button, when unlocked.
            let mut page = Column::new().spacing(0);
            if a.access == Access::Unlocked {
                let mut top: Vec<Element<'_, Message>> = vec![
                    Space::new().width(Length::Fill).into(),
                    small_button(look, "Lock", Some(Message::Lock)),
                ];
                if a.rtl {
                    top.reverse();
                }
                page = page.push(Row::with_children(top).align_y(Alignment::Center));
            }
            if a.access == Access::ViewOnly {
                page = page.push(
                    text("Your organization's admin chooses the look. You choose your own wallpaper.")
                        .size(14)
                        .color(look.text_2),
                );
            }
            if let Some((n, good)) = &a.note {
                page = page.push(text(n.clone()).size(13).color(if *good {
                    look.green
                } else {
                    look.red
                }));
            }
            page = page
                .push(heading(look, a.page.title()))
                .push(page_body(a))
                .push(Space::new().height(24));
            let content: Element<'_, Message> = scrollable(
                container(page.max_width(CONTENT_W))
                    .center_x(Length::Fill)
                    .padding(20),
            )
            .height(Length::Fill)
            .into();
            let mut parts = vec![side_list(a), divider(a), content];
            if a.rtl {
                parts.reverse();
            }
            Row::with_children(parts).height(Length::Fill).into()
        }
        _ => locked_view(a),
    };
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.dark)),
            text_color: Some(look.text),
            ..container::Style::default()
        })
        .into()
}

fn subscription(_: &App) -> Subscription<Message> {
    let focus = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Window(iced::window::Event::Focused) => Some(Message::Focus(true)),
        iced::Event::Window(iced::window::Event::Unfocused) => Some(Message::Focus(false)),
        _ => None,
    });
    Subscription::batch([
        Subscription::run(meridian_shell::style::appearance_changes).map(|()| Message::Changed),
        focus,
    ])
}

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let look = Look::load();
    iced::application(
        move || {
            let apps = meridian_shell::apps::load();
            let home = std::env::var("HOME").unwrap_or_default();
            let (purpose, _) =
                meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
            let mut app = App {
                look,
                rtl: meridian_shell::style::is_rtl(),
                focused: true,
                access: Access::Checking,
                organization: purpose.is_organization(),
                appearance: Appearance::load(true),
                layers: Layers::load(&SettingsDirs::installed(true), purpose),
                apps,
                editing: None,
                page: Page::Theme,
                transparency: 0.0,
                bar_transparency: 0.0,
                pack_folder: format!("{home}/Pictures"),
                pack_name: String::new(),
                report: None,
                note: None,
                previews: HashMap::new(),
                walls: HashMap::new(),
                own_picture: String::new(),
                fonts: Vec::new(),
            };
            app.reload();
            let fonts = Task::perform(
                async { tokio::task::spawn_blocking(installed_fonts).await.unwrap_or_default() },
                Message::Fonts,
            );
            (
                app,
                Task::batch([Task::perform(check_access(), Message::Access), fonts]),
            )
        },
        update_with_previews,
        view,
    )
    .title(|_: &App| "Appearance Studio".to_string())
    .theme(|a: &App| a.look.theme())
    .style(|_: &App, t: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: t.palette().text,
    })
    .default_font(look.font)
    .subscription(subscription)
    .window(iced::window::Settings {
        // See-through themes, with blur behind (D88).
        transparent: true,
        size: iced::Size::new(860.0, 760.0),
        // Never smaller than its content needs.
        min_size: Some(iced::Size::new(640.0, 480.0)),
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: "meridian-appearance".into(),
            ..Default::default()
        },
        ..iced::window::Settings::default()
    })
    .run()
}

/// [`update`], then makes sure every pack's preview tiles are drawn (the
/// view can only read them).
fn update_with_previews(a: &mut App, message: Message) -> Task<Message> {
    let task = update(a, message);
    let mut keys = vec![
        "standard".to_string(),
        "outline".into(),
        "monochrome".into(),
    ];
    keys.extend(
        icon_packs::list()
            .into_iter()
            .map(|n| format!("custom:{n}")),
    );
    for k in keys {
        a.preview(&k);
    }
    // Wallpaper previews: Meridian's (drawn small by the image build) and
    // the person's own picture.
    use meridian_config::appearance::{Wallpaper, WALLPAPERS, WALLPAPER_DIR};
    for (key, _) in WALLPAPERS {
        if !a.walls.contains_key(key) {
            let path = std::path::PathBuf::from(format!("{WALLPAPER_DIR}/{key}-thumb.jpg"));
            if let Some(h) = preview_of(&path) {
                a.walls.insert(key.to_string(), h);
            }
        }
    }
    if let Wallpaper::Own(p) = &a.appearance.wallpaper {
        if let std::collections::hash_map::Entry::Vacant(slot) =
            a.walls.entry(a.appearance.wallpaper.setting())
        {
            if let Some(h) = preview_of(p) {
                slot.insert(h);
            }
        }
    }
    task
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_round_trip() {
        for rgb in [
            (0x8F, 0x86, 0xFF),
            (255, 0, 0),
            (0, 0, 0),
            (255, 255, 255),
            (18, 52, 86),
        ] {
            let (h, s, v) = rgb_to_hsv(rgb);
            assert_eq!(hsv_to_rgb(h, s, v), rgb);
        }
    }

    #[test]
    fn the_wheel_maps_angle_to_hue_and_distance_to_saturation() {
        // Right of centre: red, fully saturated at the edge.
        let (h, s) = wheel_pick(179.0, 90.0, 180.0).unwrap_or_default();
        assert!(h < 1.0 && s > 0.98);
        // The centre: no colour (white at full brightness).
        let (_, s) = wheel_pick(90.0, 90.0, 180.0).unwrap_or((0.0, 1.0));
        assert!(s < 0.01);
        // Outside the circle: nothing.
        assert!(wheel_pick(0.0, 0.0, 180.0).is_none());
        // The marker goes back where the pick came from.
        let (x, y) = wheel_spot(120.0, 0.5, 180.0);
        let (h, s) = wheel_pick(x, y, 180.0).unwrap_or_default();
        assert!((h - 120.0).abs() < 0.5 && (s - 0.5).abs() < 0.01);
        assert_eq!(wheel_pixels(20, 1.0).len(), 20 * 20 * 4);
    }

    #[test]
    fn hex_entry() {
        assert_eq!(parse_hex("#8f86ff"), Some((0x8F, 0x86, 0xFF)));
        assert_eq!(parse_hex(" 00AA55 "), Some((0, 0xAA, 0x55)));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("purple"), None);
    }
}
