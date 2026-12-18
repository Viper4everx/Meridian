//! The look people choose in Appearance Studio (blueprint 7.2, Milestone 10,
//! decisions D32 and D33), resolved into the colours and styles every
//! Meridian program draws with.
//!
//! The settings live in section `appearance` (defaults in
//! `/etc/meridian/defaults/appearance.toml`, the person's choices, and IT's
//! policy on organization computers):
//!
//! | key               | values                                              |
//! | :---------------- | :-------------------------------------------------- |
//! | theme             | one of [`THEMES`] (D88), or custom                  |
//! | mode              | manual (the theme above), light, dark or auto       |
//! |                   | (Milestone 14): see [`effective_theme`]              |
//! | light_theme       | the theme Light and daytime Auto use                |
//! | dark_theme        | the theme Dark and night-time Auto use              |
//! | accent            | auto (the theme's) or a colour like "#8F86FF"       |
//! | title_bar         | auto (the theme's own) or a colour                  |
//! | window_highlight  | auto (the accent) or a colour                       |
//! | text_color        | auto (the theme's) or a colour                      |
//! | custom_background | the Custom theme's colour                           |
//! | transparency      | auto (the theme's) or 0 to 60 (percent see-through) |
//! | font              | auto (the theme's), dejavu, inter, noto, atkinson   |
//! | top_bar           | auto (the theme's), full, floating, islands        |
//! |                   | ("solid", from before, is                           |
//! |                   | full width with no see-through)                     |
//! | island_shape      | rounded, rectangle, parallelogram                   |
//! | island_outline    | on or off: glowing coloured edges on islands        |
//! | messages          | on or off: off hides the Messages icon on the top    |
//! |                   | bar and its shortcut does nothing (D67)             |
//! | top_bar_transparency | auto (the theme's) or 0 to 80: how see-through   |
//! |                   | the top bar is, in percent (your request after D34) |
//! | blur              | on or off: blur behind see-through windows and the  |
//! |                   | top bar, for themes that have it (D88)              |
//! | icon_pack         | standard, outline, monochrome, or custom:NAME       |
//! | flathub_icons     | amana (the pack's tiles) or own (the apps' own      |
//! |                   | icons) for apps installed from Flathub              |
//! | window_corners    | theme (the theme's own), round or square (D107)     |
//!
//! Anything unreadable or unknown falls back to the default, so a bad value
//! can never leave the screen unusable.

use crate::{Color, Tokens};

/// How round windows are when "Round" corners are chosen (D107), in
/// pixels, for themes that are less round than this.
pub const ROUND_CORNERS: u32 = 10;

/// The most see-through anything may be (percent).
pub const MAX_TRANSPARENCY: u8 = 60;
/// The most see-through the top bar may be (percent). Higher than for
/// menus: the bar only holds white symbols and the clock.
pub const MAX_BAR_TRANSPARENCY: u8 = 80;

/// Sensible bounds for window title bar height in pixels.
pub const MIN_TITLE_BAR_HEIGHT: i32 = 22;
pub const MAX_TITLE_BAR_HEIGHT: i32 = 40;

/// The themes, in the order Appearance Studio shows them (D88, from your
/// theme files). Grid Matte is [`Tokens::dark`].
pub const THEMES: [(&str, &str); 11] = [
    ("grid_matte", "Grid Matte"),
    ("smoked_bento", "Smoked Bento"),
    ("cyberpunk", "Cyberpunk"),
    ("riced", "Riced"),
    ("swiss_ink", "Story Book"),
    ("strawberry_ribbon", "Strawberry Ribbon"),
    ("industrial", "Industrial"),
    ("crt_terminal", "CRT Terminal"),
    ("cosmic", "Cosmic"),
    ("executive_pro", "Executive Pro"),
    ("custom", "Custom"),
];

/// Where the image build puts the wallpapers (decision D34).
pub const WALLPAPER_DIR: &str = "/usr/share/backgrounds/meridian";
/// The wallpapers drawn for Meridian: key, name shown. Plus "grey", the
/// plain grey of the blueprint, drawn by the compositor itself.
pub const WALLPAPERS: [(&str, &str); 17] = [
    ("tide", "Tide"),
    ("ridges", "Ridges"),
    ("aurora", "Aurora"),
    ("bloom", "Bloom"),
    ("ember", "Ember"),
    ("dusk", "Dusk"),
    ("mist", "Mist"),
    ("cipher", "Cipher"),
    ("jade", "Jade"),
    ("nebula", "Nebula"),
    ("slate", "Slate"),
    ("neon_night", "Neon Night"),
    ("roast", "Roast"),
    ("blush", "Blush"),
    ("skyline", "Skyline"),
    ("phosphor", "Phosphor"),
    ("foundry", "Foundry"),
];
/// The wallpaper when nothing is chosen.
pub const DEFAULT_WALLPAPER: &str = "tide";

/// What is on the desktop behind the windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wallpaper {
    /// The plain grey, lighter in the middle.
    Grey,
    /// One of Meridian's wallpapers, by key.
    Named(&'static str),
    /// The person's own picture.
    Own(std::path::PathBuf),
}

impl Wallpaper {
    /// Reads the setting. Unknown or unusable values give the default; the
    /// old grey picture's path (before Milestone 10) means grey.
    pub fn parse(value: &str) -> Self {
        let v = value.trim();
        if v == "grey" || v.ends_with("os-branding/wallpaper.png") {
            return Wallpaper::Grey;
        }
        if let Some((key, _)) = WALLPAPERS.iter().find(|(k, _)| *k == v) {
            return Wallpaper::Named(key);
        }
        let path = std::path::Path::new(v);
        let picture = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .is_some_and(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg"));
        if path.is_absolute() && picture {
            return Wallpaper::Own(path.to_path_buf());
        }
        Wallpaper::parse(DEFAULT_WALLPAPER)
    }

    /// The picture file for a screen of `width` × `height` pixels (the 4K
    /// copy for screens larger than 1080p). None: draw the grey.
    pub fn file_for(&self, width: i32, height: i32) -> Option<std::path::PathBuf> {
        match self {
            Wallpaper::Grey => None,
            Wallpaper::Own(p) => Some(p.clone()),
            Wallpaper::Named(key) => {
                let size = if width > 1920 || height > 1080 {
                    "3840x2160"
                } else {
                    "1920x1080"
                };
                Some(std::path::PathBuf::from(format!(
                    "{WALLPAPER_DIR}/{key}-{size}.jpg"
                )))
            }
        }
    }

    /// The setting's text for this choice.
    pub fn setting(&self) -> String {
        match self {
            Wallpaper::Grey => "grey".into(),
            Wallpaper::Named(k) => (*k).to_string(),
            Wallpaper::Own(p) => p.to_string_lossy().into_owned(),
        }
    }
}

/// A font family name as written in the `font` setting, if it is one: up
/// to 64 letters, digits, spaces and `- _ . ' & +` (it ends up in other
/// apps' settings files, so nothing else gets through).
pub fn font_family_name(value: &str) -> Option<&str> {
    let value = value.trim();
    let ok = (1..=64).contains(&value.chars().count())
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || " -_.'&+".contains(c));
    ok.then_some(value)
}

/// Keeps one copy of each font name for the whole run (drawing needs names
/// that last; only the few names people pick are kept).
pub fn intern(name: &str) -> &'static str {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static NAMES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let names = NAMES.get_or_init(|| Mutex::new(HashSet::new()));
    let Ok(mut names) = names.lock() else {
        return FONTS[0].2;
    };
    if let Some(found) = names.get(name) {
        return found;
    }
    let kept: &'static str = Box::leak(name.to_string().into_boxed_str());
    names.insert(kept);
    kept
}

/// The theme when nothing is chosen (D88).
pub const DEFAULT_THEME: &str = "grid_matte";

/// The fonts people may choose (D33): key, name shown, font family. The
/// first is the default: Inter since the visual pass (D29).
pub const FONTS: [(&str, &str, &str); 4] = [
    ("inter", "Inter", "Inter Variable"),
    ("dejavu", "DejaVu Sans", "DejaVu Sans"),
    ("noto", "Noto Sans", "Noto Sans"),
    ("atkinson", "Atkinson Hyperlegible", "Atkinson Hyperlegible"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopBarStyle {
    /// Across the whole top edge, see-through (today's).
    Full,
    /// The same bar with a gap all round and rounded corners.
    Floating,
    /// The desktop pills and the status icons in two separate islands.
    Islands,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandShape {
    Rounded,
    Rectangle,
    Parallelogram,
}

/// Every colour of one resolved look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    pub bar: Color,
    pub surface: Color,
    pub surface_2: Color,
    pub surface_3: Color,
    pub text: Color,
    pub text_2: Color,
    pub text_3: Color,
    pub accent: Color,
    pub green: Color,
    pub red: Color,
    pub amber: Color,
    /// Borders are this colour at `line_opacity` / `line_strong_opacity`.
    pub line: Color,
    pub line_opacity: f64,
    pub line_strong_opacity: f64,
    /// Title bars, and the text on them (dark or white by itself).
    pub title_bar: Color,
    pub title_text: Color,
    /// The focused window's outline.
    pub highlight: Color,
    /// Text on the accent colour (a selected button).
    pub on_accent: Color,
    /// The second accent (the Neon theme's purple); the accent otherwise.
    pub accent_2: Color,
}

/// Horizontal alignment for items inside a window title bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitlePos {
    Left,
    Center,
    Right,
}

impl TitlePos {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "left" => Self::Left,
            "center" => Self::Center,
            "right" => Self::Right,
            _ => Self::Left,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }
}

/// The whole resolved look.
#[derive(Debug, Clone, PartialEq)]
pub struct Appearance {
    pub theme: String,
    pub colors: Colors,
    pub light: bool,
    /// How solid menus, panels and Meridian's windows are (0.4 to 1.0).
    pub panel_opacity: f64,
    /// The font family to draw with.
    pub font_family: &'static str,
    pub font: &'static str,
    pub top_bar: TopBarStyle,
    pub island_shape: IslandShape,
    /// How see-through the top bar is, 0 to 80 percent.
    pub top_bar_transparency: u8,
    /// Islands drawn with glowing coloured edges (your request).
    pub island_outline: bool,
    /// Custom color for glowing island outlines (None = theme accents).
    pub island_outline_color: Option<Color>,
    /// Messaging is used: the top bar shows its icon (D67, your request).
    pub messages: bool,
    /// Put the clock in the center of the top bar and a compact media icon on the right.
    pub clock_centered: bool,
    /// Window title bar height in pixels (24, 28, or 36).
    pub title_bar_height: i32,
    /// Whether close/maximize/minimize sit on the left side of the title bar.
    pub window_buttons_left: bool,
    /// Where the Send to desktop button sits in the title bar.
    pub send_to_pos: TitlePos,
    /// Where the window title sits in the title bar.
    pub window_title_pos: TitlePos,
    /// Window switcher orb shape override (None = theme default).
    pub switcher_shape: Option<String>,
    pub icon_pack: String,
    /// Apps from Flathub show their own icons instead of the pack's tiles.
    pub flathub_own_icons: bool,
    pub wallpaper: Wallpaper,
    /// The theme's own desktop colours (centre, edges), used while the
    /// wallpaper is "auto" (D95: Strawberry Ribbon, Swiss Ink and Paper, as
    /// in your theme pictures). The wallpaper is then the plain colour.
    pub desktop: Option<(Color, Color)>,
    /// What the theme changes besides colours (D88): top bar, pills,
    /// corners, pattern, folder colours. Empty for Custom.
    pub style: crate::ThemeStyle,
    /// Blur behind see-through windows is on (D88; the theme decides if it
    /// has blur at all, `style.blur`).
    pub blur: bool,
}

/// A colour setting: `auto` or anything unreadable gives `None`.
pub fn color_setting(value: Option<&str>) -> Option<Color> {
    value.filter(|v| *v != "auto").and_then(|v| v.parse().ok())
}

fn mix(a: Color, b: Color, amount: f64) -> Color {
    let [r, g, b] = a.mix(b, amount);
    let c = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    Color::new(c(r), c(g), c(b))
}

/// Dark or white text, whichever reads better on `background`.
pub fn readable_on(background: Color) -> Color {
    let dark = Color::new(0x1B, 0x1C, 0x1F);
    let white = Color::new(0xFF, 0xFF, 0xFF);
    if dark.contrast(background) >= white.contrast(background) {
        dark
    } else {
        white
    }
}

/// Is this a light background (dark text reads better)?
pub fn is_light(background: Color) -> bool {
    readable_on(background) != Color::new(0xFF, 0xFF, 0xFF)
}

/// The Custom theme: everything follows from one background colour.
pub fn custom_colors(tokens: &Tokens, background: Color) -> Colors {
    let light = is_light(background);
    // Start from the matching built-in theme for text and status colours.
    let base = tokens.palette(if light { "riced" } else { "grid_matte" });
    let toward = if light {
        Color::new(0, 0, 0)
    } else {
        Color::new(0xFF, 0xFF, 0xFF)
    };
    let away = if light {
        Color::new(0xFF, 0xFF, 0xFF)
    } else {
        Color::new(0, 0, 0)
    };
    // Some colours (a mid grey) cannot carry readable text of any colour:
    // the background is moved a little lighter or darker until it can.
    let mut surface = background;
    for _ in 0..20 {
        if readable_on(surface).contrast(surface) >= 4.8 {
            break;
        }
        surface = mix(surface, away, 0.06);
    }
    let text = readable_on(surface);
    let mut c = from_palette(base);
    c.surface = surface;
    c.surface_2 = mix(surface, away, 0.25);
    c.surface_3 = mix(surface, toward, 0.10);
    c.bar = mix(surface, if light { toward } else { away }, 0.35);
    c.text = text;
    c.text_2 = mix(text, surface, 0.25);
    c.text_3 = mix(text, surface, 0.40);
    c.line = toward;
    c
}

fn from_palette(p: &crate::Palette) -> Colors {
    Colors {
        bar: p.bar,
        surface: p.surface,
        surface_2: p.surface_2,
        surface_3: p.surface_3,
        text: p.text,
        text_2: p.text_2,
        text_3: p.text_3,
        accent: p.accent,
        green: p.green,
        red: p.red,
        amber: p.amber,
        line: p.line.unwrap_or(Color::new(0xFF, 0xFF, 0xFF)),
        line_opacity: p.line_opacity,
        line_strong_opacity: p.line_strong_opacity,
        title_bar: p.title_bar.unwrap_or(p.surface_2),
        title_text: p.text,
        highlight: p.accent,
        on_accent: readable_on(p.accent),
        accent_2: p.accent_2.unwrap_or(p.accent),
    }
}

/// Auto's daytime: 7:00 until 19:00 (Milestone 14, my choice).
pub const DAY_STARTS: u32 = 7 * 60;
pub const NIGHT_STARTS: u32 = 19 * 60;

/// Whether `minutes` since midnight are daytime for Auto.
pub fn is_daytime(minutes: u32) -> bool {
    (DAY_STARTS..NIGHT_STARTS).contains(&minutes)
}

/// The theme in use: `mode` light or dark picks the light or dark theme,
/// auto picks by the time of day, anything else keeps `theme` (the card
/// chosen). Light/Dark/Auto were added in Milestone 14 (D42).
pub fn effective_theme(
    mode: &str,
    theme: &str,
    light_theme: &str,
    dark_theme: &str,
    minutes: u32,
) -> String {
    match mode {
        "light" => light_theme,
        "dark" => dark_theme,
        "auto" if is_daytime(minutes) => light_theme,
        "auto" => dark_theme,
        _ => theme,
    }
    .to_string()
}

/// Whether a theme is a light one (dark text), for sorting a chosen card
/// into Light or Dark.
pub fn theme_is_light(tokens: &Tokens, theme: &str, custom_background: Option<&str>) -> bool {
    if theme == "custom" {
        return is_light(color_setting(custom_background).unwrap_or(tokens.dark.surface));
    }
    is_light(tokens.palette(theme).surface)
}

/// Minutes since local midnight now (from `date`, which knows the time
/// zone). Noon if it can't be read.
pub fn local_minutes() -> u32 {
    std::process::Command::new("date")
        .arg("+%H %M")
        .output()
        .ok()
        .and_then(|o| {
            let t = String::from_utf8_lossy(&o.stdout).into_owned();
            let mut n = t.split_whitespace().map(|w| w.parse::<u32>().ok());
            Some(n.next()?? * 60 + n.next()??)
        })
        .unwrap_or(12 * 60)
}

/// Resolves the settings (`get(key)` answers the setting's text, or the
/// number as text) against the design tokens.
pub fn resolve(tokens: &Tokens, get: impl Fn(&str) -> Option<String>) -> Appearance {
    let theme = get("theme")
        .filter(|t| THEMES.iter().any(|(k, _)| k == t))
        .unwrap_or_else(|| DEFAULT_THEME.to_string());
    let mut colors = if theme == "custom" {
        let background =
            color_setting(get("custom_background").as_deref()).unwrap_or(tokens.dark.surface);
        custom_colors(tokens, background)
    } else {
        from_palette(tokens.palette(&theme))
    };
    let light = is_light(colors.surface);

    if let Some(accent) = color_setting(get("accent").as_deref()) {
        // A theme without a second accent follows the chosen one.
        if colors.accent_2 == colors.accent {
            colors.accent_2 = accent;
        }
        colors.accent = accent;
    }
    colors.on_accent = readable_on(colors.accent);
    if let Some(text) = color_setting(get("text_color").as_deref()) {
        colors.text = text;
        colors.text_2 = mix(text, colors.surface, 0.22);
        colors.text_3 = mix(text, colors.surface, 0.38);
    }
    if let Some(title) = color_setting(get("title_bar").as_deref()) {
        colors.title_bar = title;
    }
    colors.title_text = readable_on(colors.title_bar);
    let theme_highlight = (theme != "custom")
        .then(|| tokens.palette(&theme).style.highlight)
        .flatten();
    colors.highlight = color_setting(get("window_highlight").as_deref())
        .or(theme_highlight)
        .unwrap_or(colors.accent);

    let theme_opacity = if theme == "custom" {
        1.0
    } else {
        tokens.palette(&theme).panel_opacity.unwrap_or(1.0)
    };
    let panel_opacity = match get("transparency")
        .filter(|t| t != "auto")
        .and_then(|t| t.parse::<f64>().ok())
    {
        Some(percent) => 1.0 - percent.clamp(0.0, f64::from(MAX_TRANSPARENCY)) / 100.0,
        None => theme_opacity,
    };

    let mut style = if theme == "custom" {
        crate::ThemeStyle::default()
    } else {
        tokens.palette(&theme).style.clone()
    };
    if let Some(shape) =
        get("window_buttons_shape").filter(|s| matches!(s.as_str(), "circle" | "box"))
    {
        style.button_boxes = Some(shape);
    }
    // Window corners (D107): the theme's own, or always round or square.
    match get("window_corners").as_deref() {
        Some("round") => {
            style.corners = None;
            // Gently round even on themes whose corners are nearly square.
            style.radius = Some(style.radius.unwrap_or(0).max(ROUND_CORNERS));
        }
        Some("square") => {
            style.corners = None;
            style.radius = Some(0);
        }
        _ => {}
    }

    // "auto" (or nothing chosen): the theme's own font (D88).
    let font_key = get("font")
        .filter(|f| !f.is_empty() && f != "auto")
        .or_else(|| style.font.clone())
        .unwrap_or_default();
    let (font, font_family) = match FONTS.iter().find(|(k, _, _)| *k == font_key) {
        Some((k, _, family)) => (*k, *family),
        // Any other font on the computer, by its family name (your request,
        // D80): the setting holds the name itself.
        None => match font_family_name(&font_key) {
            Some(family) => {
                let family = intern(family);
                (family, family)
            }
            None => (FONTS[0].0, FONTS[0].2),
        },
    };

    // "auto" (or nothing chosen): the theme's own shape (D88).
    let shape = get("top_bar")
        .filter(|s| s != "auto")
        .or_else(|| style.top_bar_shape.clone());
    let top_bar = match shape.as_deref() {
        Some("floating") => TopBarStyle::Floating,
        Some("islands") => TopBarStyle::Islands,
        _ => TopBarStyle::Full,
    };
    let island_shape = match get("island_shape").as_deref() {
        Some("rectangle") => IslandShape::Rectangle,
        Some("parallelogram") => IslandShape::Parallelogram,
        _ => IslandShape::Rounded,
    };
    let bar_opacity = style
        .top_bar_opacity
        .unwrap_or(tokens.top_bar.background_opacity);
    let standard_bar = ((1.0 - bar_opacity) * 100.0).round() as u8;
    let top_bar_transparency = get("top_bar_transparency")
        .filter(|t| t != "auto")
        .and_then(|t| t.trim().parse::<f64>().ok())
        .filter(|t| t.is_finite())
        .map(|t| t.clamp(0.0, f64::from(MAX_BAR_TRANSPARENCY)).round() as u8)
        // "Solid" was its own design before the slider: it is full width
        // with no see-through (your answer).
        .unwrap_or(if get("top_bar").as_deref() == Some("solid") {
            0
        } else {
            standard_bar.min(MAX_BAR_TRANSPARENCY)
        });
    let island_outline = get("island_outline").as_deref() == Some("on");
    let island_outline_color = color_setting(get("island_outline_color").as_deref());
    let messages = get("messages").as_deref() != Some("off");
    let clock_centered = get("top_bar_center").as_deref() == Some("clock");
    let title_bar_height = match get("title_bar_height").as_deref() {
        Some("compact") => 24,
        Some("tall") => 36,
        Some("standard") | None => 28,
        Some(other) => other
            .trim()
            .parse::<i32>()
            .map(|h| h.clamp(MIN_TITLE_BAR_HEIGHT, MAX_TITLE_BAR_HEIGHT))
            .unwrap_or(28),
    };
    let window_buttons_left = get("window_buttons_side").as_deref() == Some("left");
    let send_to_pos = match get("send_to_pos").as_deref() {
        Some("left") => TitlePos::Left,
        Some("right") => TitlePos::Right,
        _ => TitlePos::Center,
    };
    let window_title_pos = match get("window_title_pos").as_deref() {
        Some(s) => TitlePos::parse(s),
        None => TitlePos::Left,
    };
    let switcher_shape = get("switcher_shape").filter(|s| {
        matches!(
            s.as_str(),
            "circle" | "square" | "rounded_square" | "hexagon" | "octagon" | "diamond"
        )
    });
    let icon_pack = get("icon_pack")
        .filter(|p| {
            matches!(p.as_str(), "standard" | "outline" | "monochrome")
                || p.strip_prefix("custom:").is_some_and(valid_pack_name)
        })
        .unwrap_or_else(|| "standard".to_string());

    let flathub_own_icons = get("flathub_icons").as_deref() == Some("own");

    let wallpaper_setting = get("wallpaper").unwrap_or_default();
    let auto = matches!(wallpaper_setting.trim(), "" | "auto");
    let desktop = match (auto, style.desktop, style.desktop_edge) {
        (true, Some(center), edge) => Some((center, edge.unwrap_or(center))),
        _ => None,
    };
    let wallpaper = if desktop.is_some() {
        Wallpaper::Grey
    } else {
        Wallpaper::parse(&wallpaper_setting)
    };

    let blur = get("blur").as_deref() != Some("off");
    Appearance {
        wallpaper,
        desktop,
        blur,
        style,
        theme,
        colors,
        light,
        panel_opacity,
        font_family,
        font,
        top_bar,
        island_shape,
        top_bar_transparency,
        island_outline,
        island_outline_color,
        messages,
        clock_centered,
        title_bar_height,
        window_buttons_left,
        send_to_pos,
        window_title_pos,
        switcher_shape,
        icon_pack,
        flathub_own_icons,
    }
}

/// A custom icon pack's name: letters, digits, spaces, - and _, at most 40.
pub fn valid_pack_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= 40
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
}

/// How readable text of colour `text` is on the look's surfaces: the
/// lowest contrast. Below 4.5 Appearance Studio warns "Hard to read".
pub fn text_contrast(colors: &Colors) -> f64 {
    [colors.surface, colors.surface_2]
        .into_iter()
        .map(|bg| colors.text.contrast(bg))
        .fold(f64::INFINITY, f64::min)
}

impl Appearance {
    /// The look on this computer: defaults, the person's choices and IT's
    /// policy (`user`: include the person's own settings).
    pub fn load(user: bool) -> Self {
        let (purpose, _) = crate::read_purpose(std::path::Path::new(crate::PURPOSE_FILE));
        let layers =
            crate::settings::Layers::load(&crate::settings::SettingsDirs::installed(user), purpose);
        let tokens = Tokens::installed_or_built_in();
        let get = |key: &str| {
            layers.get("appearance", key).map(|e| match e.value {
                toml::Value::String(s) => s,
                other => other.to_string(),
            })
        };
        let mode = get("mode").unwrap_or_default();
        let theme = if matches!(mode.as_str(), "light" | "dark" | "auto") {
            Some(effective_theme(
                &mode,
                &get("theme").unwrap_or_default(),
                &get("light_theme").unwrap_or_else(|| "riced".into()),
                &get("dark_theme").unwrap_or_else(|| DEFAULT_THEME.into()),
                if mode == "auto" { local_minutes() } else { 0 },
            ))
        } else {
            None
        };
        resolve(&tokens, |key| match (key, &theme) {
            ("theme", Some(t)) => Some(t.clone()),
            _ => get(key),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn light_dark_and_auto() {
        let t = |mode, minutes| effective_theme(mode, "forest", "sand", "midnight", minutes);
        assert_eq!(t("manual", 600), "forest");
        assert_eq!(t("light", 100), "sand");
        assert_eq!(t("dark", 600), "midnight");
        assert_eq!(t("auto", 7 * 60), "sand");
        assert_eq!(t("auto", 19 * 60 - 1), "sand");
        assert_eq!(t("auto", 19 * 60), "midnight");
        assert_eq!(t("auto", 3 * 60), "midnight");
        let tokens = Tokens::built_in();
        assert!(theme_is_light(&tokens, "riced", None));
        assert!(!theme_is_light(&tokens, "grid_matte", None));
        assert!(theme_is_light(&tokens, "custom", Some("#F0F0F0")));
    }

    fn with(pairs: &[(&str, &str)]) -> Appearance {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        resolve(&Tokens::built_in(), |k| map.get(k).cloned())
    }

    #[test]
    fn defaults_are_grid_matte() {
        let a = with(&[]);
        let t = Tokens::built_in();
        assert_eq!(a.theme, "grid_matte");
        assert_eq!(a.colors.surface, t.dark.surface);
        // The window outline from the Grid Matte picture (D95).
        assert_eq!(Some(a.colors.highlight), t.dark.style.highlight);
        assert_eq!(Some(a.colors.title_bar), t.dark.title_bar);
        assert!((a.panel_opacity - 0.80).abs() < 0.01);
        assert_eq!(a.top_bar, TopBarStyle::Full);
        assert_eq!(a.top_bar_transparency, 55);
        assert_eq!(a.font_family, "Inter Variable");
        assert_eq!(a.style.pattern.as_deref(), Some("dots"));
        assert!(!a.light);
    }

    #[test]
    fn a_theme_brings_its_font_and_bar_shape_unless_chosen() {
        let crt = with(&[("theme", "crt_terminal")]);
        assert_eq!(crt.font_family, "DejaVu Sans Mono");
        assert!(crt.style.caps);
        let chosen = with(&[("theme", "crt_terminal"), ("font", "inter")]);
        assert_eq!(chosen.font_family, "Inter Variable");
        assert_eq!(with(&[("theme", "riced")]).top_bar, TopBarStyle::Floating);
        let full = with(&[("theme", "riced"), ("top_bar", "full")]);
        assert_eq!(full.top_bar, TopBarStyle::Full);
        // Custom keeps Meridian's standard look.
        let custom = with(&[("theme", "custom")]);
        assert_eq!(custom.style, crate::ThemeStyle::default());
        // Blur: the theme has it, and it is on unless turned off.
        let glow = with(&[("theme", "smoked_bento")]);
        assert!(glow.style.blur && glow.blur);
        assert!(!with(&[("theme", "smoked_bento"), ("blur", "off")]).blur);
        assert!(!with(&[("theme", "swiss_ink")]).style.blur);
    }

    #[test]
    fn window_corners_can_be_round_or_square_on_any_theme() {
        let cut = with(&[("theme", "army_green")]);
        let square = with(&[("theme", "army_green"), ("window_corners", "square")]);
        assert_eq!(square.style.radius, Some(0));
        assert_eq!(square.style.corners, None);
        let round = with(&[("theme", "swiss_ink"), ("window_corners", "round")]);
        assert!(round.style.radius.unwrap_or(0) >= ROUND_CORNERS);
        assert_eq!(round.style.corners, None);
        // Left as the theme's own: unchanged.
        let own = with(&[("theme", "army_green"), ("window_corners", "theme")]);
        assert_eq!(own.style.corners, cut.style.corners);
        assert_eq!(own.style.radius, cut.style.radius);
    }

    #[test]
    fn every_theme_exists_and_reads_well() {
        let t = Tokens::built_in();
        for (key, _) in THEMES {
            if key == "custom" {
                continue;
            }
            let a = with(&[("theme", key)]);
            assert_eq!(a.theme, key);
            assert!(text_contrast(&a.colors) >= 4.5, "{key}");
            if key != "grid_matte" {
                assert!(t.themes.contains_key(key), "{key} missing");
            }
            // Title text stays readable on the theme's own title bars.
            assert!(
                a.colors.title_text.contrast(a.colors.title_bar) >= 4.5,
                "{key}"
            );
        }
        assert!(with(&[("theme", "riced")]).light);
        assert!(with(&[("theme", "smoked_bento")]).panel_opacity < 1.0);
        // Unknown themes fall back to the default.
        assert_eq!(with(&[("theme", "vaporwave")]).theme, DEFAULT_THEME);
    }

    #[test]
    fn custom_colours_stay_readable() {
        for bg in [
            "#123456", "#F5E6C8", "#7A1F3D", "#FFFFFF", "#000000", "#808080",
        ] {
            let a = with(&[("theme", "custom"), ("custom_background", bg)]);
            assert!(text_contrast(&a.colors) >= 4.5, "{bg}");
        }
        assert!(with(&[("theme", "custom"), ("custom_background", "#F5E6C8")]).light);
    }

    #[test]
    fn colour_choices_and_automatic_title_text() {
        let a = with(&[
            ("accent", "#FFD400"),
            ("title_bar", "#FFFFFF"),
            ("window_highlight", "#00AA55"),
        ]);
        assert_eq!(Some(a.colors.accent), "#FFD400".parse::<Color>().ok());
        // A yellow button gets dark text; a white title bar dark text.
        assert!(is_light(a.colors.accent) && a.colors.on_accent.luminance() < 0.1);
        assert!(a.colors.title_text.luminance() < 0.1);
        assert_eq!(Some(a.colors.highlight), "#00AA55".parse::<Color>().ok());
        // "auto" and nonsense mean automatic.
        let b = with(&[("accent", "auto"), ("title_bar", "purple-ish")]);
        assert_eq!(b, with(&[]));
    }

    #[test]
    fn solid_from_before_is_full_width_and_not_see_through() {
        let a = with(&[("top_bar", "solid")]);
        assert_eq!(a.top_bar, TopBarStyle::Full);
        assert_eq!(a.top_bar_transparency, 0);
        // A slider choice made since still counts.
        let b = with(&[("top_bar", "solid"), ("top_bar_transparency", "30")]);
        assert_eq!(b.top_bar_transparency, 30);
    }

    #[test]
    fn cyberpunk_has_two_accents_and_outlines_are_a_choice() {
        let n = with(&[("theme", "cyberpunk")]);
        assert_ne!(n.colors.accent, n.colors.accent_2);
        let g = with(&[("theme", "grid_matte")]);
        assert_eq!(g.colors.accent, g.colors.accent_2);
        // Choosing an accent: one-accent themes follow it; Cyberpunk keeps cyan.
        let red = Some(Color::new(0xE0, 0x40, 0x40));
        let g2 = with(&[("theme", "grid_matte"), ("accent", "#E04040")]);
        assert_eq!(Some(g2.colors.accent_2), red);
        let n2 = with(&[("theme", "cyberpunk"), ("accent", "#E04040")]);
        assert_eq!(n2.colors.accent_2, n.colors.accent_2);
        assert!(!with(&[]).island_outline);
        assert!(with(&[("island_outline", "on")]).island_outline);
        assert!(with(&[]).messages);
        assert!(!with(&[("messages", "off")]).messages);
    }

    #[test]
    fn top_bar_transparency_is_chosen_and_limited() {
        // Grid Matte's bar is 55 % transparent; Smoked Bento's is 65 %; Story Book is solid.
        assert_eq!(with(&[]).top_bar_transparency, 55);
        assert_eq!(
            with(&[("top_bar_transparency", "auto")]).top_bar_transparency,
            55
        );
        assert_eq!(
            with(&[("theme", "swiss_ink")]).top_bar_transparency,
            0
        );
        assert_eq!(
            with(&[("theme", "smoked_bento")]).top_bar_transparency,
            65
        );
        assert_eq!(
            with(&[("top_bar_transparency", "0")]).top_bar_transparency,
            0
        );
        assert_eq!(
            with(&[("top_bar_transparency", "65")]).top_bar_transparency,
            65
        );
        assert_eq!(
            with(&[("top_bar_transparency", "100")]).top_bar_transparency,
            80
        );
        assert_eq!(
            with(&[("top_bar_transparency", "-3")]).top_bar_transparency,
            0
        );
        assert_eq!(
            with(&[("top_bar_transparency", "lots")]).top_bar_transparency,
            55
        );
    }

    #[test]
    fn transparency_is_limited() {
        assert_eq!(with(&[("transparency", "25")]).panel_opacity, 0.75);
        assert_eq!(with(&[("transparency", "95")]).panel_opacity, 0.4);
        assert_eq!(with(&[("transparency", "-5")]).panel_opacity, 1.0);
        // "auto": the theme's own.
        let glass = with(&[("theme", "smoked_bento"), ("transparency", "auto")]);
        assert!(glass.panel_opacity < 1.0);
    }

    #[test]
    fn fonts_bars_and_packs() {
        assert_eq!(
            with(&[("font", "atkinson")]).font_family,
            "Atkinson Hyperlegible"
        );
        // Any font by name; a name with odd characters is refused.
        let comic = with(&[("font", "Comic Neue")]);
        assert_eq!((comic.font, comic.font_family), ("Comic Neue", "Comic Neue"));
        assert_eq!(with(&[("font", "bad\nname")]).font, "inter");
        assert_eq!(with(&[("font", "")]).font, "inter");
        let a = with(&[("top_bar", "islands"), ("island_shape", "parallelogram")]);
        assert_eq!(
            (a.top_bar, a.island_shape),
            (TopBarStyle::Islands, IslandShape::Parallelogram)
        );
        assert_eq!(
            with(&[("icon_pack", "custom:My icons")]).icon_pack,
            "custom:My icons"
        );
        assert_eq!(
            with(&[("icon_pack", "custom:../../etc")]).icon_pack,
            "standard"
        );
    }

    #[test]
    fn chosen_text_colour_is_used_and_measured() {
        let a = with(&[("text_color", "#3A3A3A")]);
        assert_eq!(Some(a.colors.text), "#3A3A3A".parse::<Color>().ok());
        assert!(text_contrast(&a.colors) < 4.5);
    }

    #[test]
    fn wallpaper_choices() {
        assert_eq!(with(&[]).wallpaper, Wallpaper::Named("tide"));
        assert_eq!(Wallpaper::parse("aurora"), Wallpaper::Named("aurora"));
        assert_eq!(Wallpaper::parse("grey"), Wallpaper::Grey);
        assert_eq!(
            Wallpaper::parse("/usr/share/os-branding/wallpaper.png"),
            Wallpaper::Grey
        );
        assert_eq!(
            Wallpaper::parse("/home/a/Pictures/cat.JPG"),
            Wallpaper::Own("/home/a/Pictures/cat.JPG".into())
        );
        // Not a picture, or not a full path: the default.
        assert_eq!(Wallpaper::parse("/etc/passwd"), Wallpaper::Named("tide"));
        assert_eq!(Wallpaper::parse("cat.png"), Wallpaper::Named("tide"));
        // The 4K copy only for screens larger than 1080p.
        let tide = Wallpaper::Named("tide");
        let f = |w, h| {
            tide.file_for(w, h)
                .map(|p| p.to_string_lossy().into_owned())
        };
        assert_eq!(
            f(1920, 1080).as_deref(),
            Some("/usr/share/backgrounds/meridian/tide-1920x1080.jpg")
        );
        assert_eq!(
            f(1366, 768).as_deref(),
            Some("/usr/share/backgrounds/meridian/tide-1920x1080.jpg")
        );
        assert_eq!(
            f(2560, 1440).as_deref(),
            Some("/usr/share/backgrounds/meridian/tide-3840x2160.jpg")
        );
        assert_eq!(Wallpaper::Grey.file_for(3840, 2160), None);
    }
}
