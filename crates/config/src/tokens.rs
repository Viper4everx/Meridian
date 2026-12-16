//! The design tokens, read from `theme/tokens.toml`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::{Color, ConfigError};

/// The token file compiled into every program (see [`Tokens::built_in`]).
const BUILT_IN: &str = include_str!("../../../theme/tokens.toml");

/// Text needs at least this contrast against its background (WCAG AA).
const MIN_TEXT_CONTRAST: f64 = 4.5;

/// Every color and size in the design system.
///
/// Rust concept: `#[serde(deny_unknown_fields)]` makes a typo in the TOML file
/// (say `acent`) an error instead of being silently ignored.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tokens {
    /// Graphite, the default theme.
    pub dark: Palette,
    /// Appearance Studio's other themes, by name (Milestone 10).
    #[serde(default)]
    pub themes: BTreeMap<String, Palette>,
    pub wallpaper: Wallpaper,
    pub top_bar: TopBar,
    pub window: WindowStyle,
    pub menu: MenuStyle,
    /// App name to tile color. A `BTreeMap` keeps the names in order.
    pub tiles: BTreeMap<String, Color>,
    pub folder: FolderIcon,
    pub file: FileIcon,
}

/// The colors of one theme.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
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
    /// Administrator actions in the Audit Log (blueprint 7.4).
    pub amber: Color,
    pub line_opacity: f64,
    pub line_strong_opacity: f64,
    /// The colour borders are drawn in; white when not given.
    #[serde(default)]
    pub line: Option<Color>,
    /// How solid menus and panels are by default; solid when not given.
    #[serde(default)]
    pub panel_opacity: Option<f64>,
    /// The theme's title bar colour; `surface_2` when not given.
    #[serde(default)]
    pub title_bar: Option<Color>,
    /// A second accent: glowing island outlines alternate between the two
    /// (the Neon theme). The accent itself when not given.
    #[serde(default)]
    pub accent_2: Option<Color>,
    /// Everything else the theme changes (D88).
    #[serde(default)]
    pub style: ThemeStyle,
}

/// What a theme changes besides its colours (D88): the top bar, the
/// desktop pills, window corners, font, and the canvas pattern. Anything
/// left out keeps Meridian's standard look.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeStyle {
    pub top_bar: Option<Color>,
    pub top_bar_opacity: Option<f64>,
    pub top_bar_text: Option<Color>,
    /// A line under the top bar (all round a floating bar): its colour,
    /// width in pixels, and a second, glowing line under it (Mecha
    /// Cockpit's gold).
    pub top_bar_line: Option<Color>,
    pub top_bar_line_opacity: Option<f64>,
    pub top_bar_line_width: Option<f32>,
    pub top_bar_glow: Option<Color>,
    /// "full" or "floating": the top bar's shape when the person hasn't
    /// chosen one.
    pub top_bar_shape: Option<String>,
    /// The current desktop pill, its text, and the other pills.
    pub pill: Option<Color>,
    pub pill_text: Option<Color>,
    pub pill_idle: Option<Color>,
    pub pill_radius: Option<f32>,
    /// "slant": the pills are parallelograms leaning right (Mecha
    /// Cockpit); otherwise rounded boxes.
    pub pill_shape: Option<String>,
    /// Window corner roundness and border width, in pixels.
    pub radius: Option<u32>,
    pub border: Option<u32>,
    /// Window corners: "round" (the default), "cut" (sliced off at 45
    /// degrees, `cut` pixels) or "sketch" (hand-drawn), stage 2 of D88.
    pub corners: Option<String>,
    pub cut: Option<u32>,
    /// The focused window's outline, when it isn't the accent (Swiss
    /// Ink's black ink, Mecha Cockpit's cyan frame).
    pub highlight: Option<Color>,
    /// Two paper sheets peeking out under the window (Paper).
    #[serde(default)]
    pub stacked_sheets: bool,
    /// A soft coloured glow around the window in front, and a second,
    /// tighter one (Cyberpunk's pink and cyan), with their strengths.
    pub glow: Option<Color>,
    pub glow_opacity: Option<f64>,
    pub glow_2: Option<Color>,
    pub glow_2_opacity: Option<f64>,
    /// A thin light line inside the window's top edge (glass), 0 to 1.
    pub sheen: Option<f64>,
    /// A hard ink shadow down and to the right, in the line colour,
    /// instead of the soft one (Swiss Ink).
    #[serde(default)]
    pub ink_shadow: bool,
    /// The theme's font family (when the person hasn't chosen one).
    pub font: Option<String>,
    /// Blur behind see-through windows and the top bar (stage 3 of D88),
    /// unless the person turns blur off.
    #[serde(default)]
    pub blur: bool,
    /// Floating islands (Smoked Bento): the title bar and toolbar, the
    /// sidebar and the files are separate rounded boxes with gaps.
    #[serde(default)]
    pub islands: bool,
    /// The window switcher button's shape: circle (the default), square,
    /// rounded_square, hexagon, octagon or diamond.
    pub orb: Option<String>,
    /// Window titles in capitals.
    #[serde(default)]
    pub caps: bool,
    /// The canvas pattern: dots, grid, ruled, scanlines, radar or stars.
    pub pattern: Option<String>,
    pub pattern_color: Option<Color>,
    pub pattern_opacity: Option<f64>,
    pub pattern_size: Option<u32>,
    /// A second pattern colour: the grid's upright lines (Cyberpunk's
    /// pink), and a darker screen edge (CRT Terminal).
    pub pattern_color_2: Option<Color>,
    /// A third pattern colour: Cosmic's cyan stars.
    pub pattern_color_3: Option<Color>,
    #[serde(default)]
    pub vignette: bool,
    /// Dividing lines drawn dashed, like pen (Swiss Ink).
    #[serde(default)]
    pub dashed_lines: bool,
    /// The current folder in Nexus's path at the bottom: its colour and
    /// text (Swiss Ink's yellow highlighter).
    pub crumb: Option<Color>,
    pub crumb_text: Option<Color>,
    /// The current folder's outline in Nexus's path (D95).
    pub crumb_box: Option<Color>,
    /// The title bar's own touch: "fade" (a colour fading from the left)
    /// or "stripes" (diagonal milled stripes), in `title_fx_color`.
    pub title_fx: Option<String>,
    pub title_fx_color: Option<Color>,
    pub title_fx_opacity: Option<f64>,
    /// Boxes around the title bar's buttons: "box" or "slant" (leaning,
    /// Mecha Cockpit).
    pub button_boxes: Option<String>,
    /// A font for titles only (Paper's serif).
    pub title_font: Option<String>,
    pub folder_top: Option<Color>,
    pub folder_bottom: Option<Color>,
    /// The folder's shape: standard, tech, block or sketch; its outline
    /// and the small bar or dot on it.
    pub folder_shape: Option<String>,
    pub folder_stroke: Option<Color>,
    pub folder_mark: Option<Color>,
    /// The selected item in Nexus's sidebar (D95, from your theme
    /// pictures): its fill, text, a bar down its left side, and an
    /// outline. Unset: a soft tint, as before.
    pub side_fill: Option<Color>,
    pub side_text: Option<Color>,
    pub side_bar: Option<Color>,
    pub side_box: Option<Color>,
    /// Section names in the sidebar (HOME, SHARED DRIVES).
    pub side_heading: Option<Color>,
    /// The list's names and column names in this font, slanted (Paper's
    /// italic serif, D95).
    pub list_font: Option<String>,
    #[serde(default)]
    pub list_italic: bool,
    /// The list's dates, sizes and kinds, and its file symbols.
    pub list_meta: Option<Color>,
    pub list_icon: Option<Color>,
    /// Nexus's footer: its text colour, in a typewriter font, in capitals.
    pub foot_text: Option<Color>,
    #[serde(default)]
    pub foot_mono: bool,
    #[serde(default)]
    pub foot_caps: bool,
    /// Window titles' letter spacing (in ems) and weight ("bold",
    /// "semibold"), as in your theme pictures (D95).
    pub title_spacing: Option<f64>,
    pub title_weight: Option<String>,
    /// "regular": the big folder name in the app toolbar isn't bold
    /// (Swiss Ink, Executive Light pictures, D95).
    pub heading_weight: Option<String>,
    /// The desktop's own colours (centre, edges) while the wallpaper is
    /// "auto" (D95).
    pub desktop: Option<Color>,
    pub desktop_edge: Option<Color>,
    /// The window switcher button: its face, ring and symbol.
    pub orb_fill: Option<Color>,
    pub orb_ring: Option<Color>,
    pub orb_icon: Option<Color>,
}

/// The wallpaper's two greys.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wallpaper {
    pub center: Color,
    pub edge: Color,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopBar {
    pub height_px: u32,
    pub background: Color,
    pub background_opacity: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowStyle {
    pub radius_px: u32,
    pub border_px: u32,
    pub focus_ring_px: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuStyle {
    pub radius_px: u32,
    pub highlight_bar_px: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FolderIcon {
    pub top: Color,
    pub bottom: Color,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileIcon {
    pub page: Color,
    pub fold: Color,
    /// File type to badge color.
    pub badges: BTreeMap<String, Color>,
}

impl Tokens {
    /// Reads and checks the token file.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_owned(),
            source,
        })?;
        Self::parse(&text).map_err(|error| match error {
            ConfigError::Parse { source, .. } => ConfigError::Parse {
                path: path.to_owned(),
                source,
            },
            other => other,
        })
    }

    /// Parses tokens from TOML text and checks them.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let tokens: Self = toml::from_str(text).map_err(|source| ConfigError::Parse {
            path: "tokens.toml".into(),
            source: Box::new(source),
        })?;
        tokens.validate()?;
        Ok(tokens)
    }

    /// The design tokens as they were when this program was built. Programs
    /// use these if the installed file is missing or broken, so a damaged
    /// file can never leave the screen unusable.
    pub fn built_in() -> Self {
        // The file is checked by this crate's tests, so parsing cannot fail
        // in a released build; the fallback only guards against that check
        // being skipped.
        Self::parse(BUILT_IN).unwrap_or_else(|_| Self::emergency())
    }

    /// Where installed systems keep the tokens.
    pub const INSTALLED_PATH: &'static str = "/usr/share/meridian/tokens.toml";

    /// The installed tokens, or the built-in ones if those cannot be read.
    pub fn installed_or_built_in() -> Self {
        Self::load(Path::new(Self::INSTALLED_PATH)).unwrap_or_else(|_| Self::built_in())
    }

    /// A last-resort palette with the blueprint's values typed in directly.
    fn emergency() -> Self {
        let c = |r, g, b| Color::new(r, g, b);
        Self {
            dark: Palette {
                bar: c(0x0D, 0x0F, 0x13),
                surface: c(0x13, 0x16, 0x1C),
                surface_2: c(0x10, 0x12, 0x17),
                surface_3: c(0x1D, 0x22, 0x2B),
                text: c(0xF1, 0xF5, 0xF9),
                text_2: c(0xCB, 0xD5, 0xE1),
                text_3: c(0x94, 0xA3, 0xB8),
                accent: c(0x22, 0xD3, 0xEE),
                green: c(0x4C, 0xC3, 0x8A),
                red: c(0xF0, 0x70, 0x67),
                amber: c(0xF5, 0x9E, 0x0B),
                line_opacity: 0.08,
                line_strong_opacity: 0.14,
                line: None,
                panel_opacity: None,
                title_bar: Some(c(0x15, 0x18, 0x20)),
                accent_2: None,
                style: ThemeStyle {
                    top_bar: Some(c(0x0D, 0x0F, 0x13)),
                    top_bar_line: Some(c(0x23, 0x27, 0x30)),
                    top_bar_opacity: Some(1.0),
                    radius: Some(12),
                    sheen: Some(0.14),
                    glow: Some(c(0x22, 0xD3, 0xEE)),
                    glow_opacity: Some(0.12),
                    title_fx: Some("fade".into()),
                    title_fx_color: Some(c(0x22, 0xD3, 0xEE)),
                    title_fx_opacity: Some(0.10),
                    button_boxes: Some("box".into()),
                    pattern: Some("dots".into()),
                    pattern_color: Some(c(0xFF, 0xFF, 0xFF)),
                    pattern_opacity: Some(0.07),
                    pattern_size: Some(16),
                    folder_top: Some(c(0x22, 0xD3, 0xEE)),
                    folder_bottom: Some(c(0x08, 0x91, 0xB2)),
                    // From the Grid Matte picture (D95).
                    highlight: Some(c(0x2A, 0x2F, 0x3A)),
                    side_fill: Some(c(0x1D, 0x22, 0x2B)),
                    side_box: Some(c(0x2A, 0x2F, 0x3A)),
                    side_heading: Some(c(0x64, 0x74, 0x8B)),
                    list_meta: Some(c(0x94, 0xA3, 0xB8)),
                    foot_text: Some(c(0x94, 0xA3, 0xB8)),
                    foot_mono: true,
                    orb_fill: Some(c(0x18, 0x1B, 0x22)),
                    orb_ring: Some(c(0x2E, 0x34, 0x40)),
                    orb_icon: Some(c(0x22, 0xD3, 0xEE)),
                    crumb: Some(c(0x28, 0x2A, 0x2E)),
                    crumb_text: Some(c(0xE2, 0xE8, 0xF0)),
                    ..ThemeStyle::default()
                },
            },
            themes: BTreeMap::new(),
            wallpaper: Wallpaper {
                center: c(0x62, 0x66, 0x6D),
                edge: c(0x4E, 0x52, 0x58),
            },
            top_bar: TopBar {
                height_px: 32,
                background: c(0x0A, 0x0B, 0x10),
                background_opacity: 0.58,
            },
            window: WindowStyle {
                radius_px: 6,
                border_px: 1,
                focus_ring_px: 1,
            },
            menu: MenuStyle {
                radius_px: 8,
                highlight_bar_px: 2,
            },
            tiles: BTreeMap::new(),
            folder: FolderIcon {
                top: c(0x9A, 0x94, 0xFF),
                bottom: c(0x6C, 0x63, 0xFF),
            },
            file: FileIcon {
                page: c(0xF7, 0xF8, 0xFA),
                fold: c(0xD5, 0xD9, 0xE0),
                badges: BTreeMap::new(),
            },
        }
    }

    /// A theme's palette by name ("grid_matte" is [`Tokens::dark`]). Unknown
    /// names give Grid Matte.
    pub fn palette(&self, name: &str) -> &Palette {
        self.themes.get(name).unwrap_or(&self.dark)
    }

    /// Checks the design rules that a file can break without being bad TOML.
    pub fn validate(&self) -> Result<(), ConfigError> {
        self.dark.validate()?;
        for palette in self.themes.values() {
            palette.validate()?;
        }
        if !(0.0..=1.0).contains(&self.top_bar.background_opacity) {
            return Err(ConfigError::BadOpacity("top_bar.background_opacity"));
        }
        unique_colors(&self.tiles)
    }
}

impl Palette {
    fn validate(&self) -> Result<(), ConfigError> {
        for (name, value) in [
            ("line_opacity", self.line_opacity),
            ("line_strong_opacity", self.line_strong_opacity),
            ("panel_opacity", self.panel_opacity.unwrap_or(1.0)),
            ("top_bar_opacity", self.style.top_bar_opacity.unwrap_or(1.0)),
            ("pattern_opacity", self.style.pattern_opacity.unwrap_or(0.0)),
            ("glow_opacity", self.style.glow_opacity.unwrap_or(0.0)),
            ("glow_2_opacity", self.style.glow_2_opacity.unwrap_or(0.0)),
            ("sheen", self.style.sheen.unwrap_or(0.0)),
            ("title_fx_opacity", self.style.title_fx_opacity.unwrap_or(0.0)),
            ("top_bar_line_opacity", self.style.top_bar_line_opacity.unwrap_or(1.0)),
        ] {
            if !(0.0..=1.0).contains(&value) {
                return Err(ConfigError::BadOpacity(name));
            }
        }

        // Every text color must be readable on every background it sits on.
        let texts = [
            ("text", self.text),
            ("text_2", self.text_2),
            ("text_3", self.text_3),
        ];
        let backgrounds = [
            ("bar", self.bar),
            ("surface", self.surface),
            ("surface_2", self.surface_2),
            ("surface_3", self.surface_3),
        ];
        for (text, text_color) in texts {
            for (background, background_color) in backgrounds {
                let ratio = text_color.contrast(background_color);
                if ratio < MIN_TEXT_CONTRAST {
                    return Err(ConfigError::LowContrast {
                        text,
                        background,
                        ratio,
                    });
                }
            }
        }
        Ok(())
    }
}

/// Fails if two entries have the same color.
fn unique_colors(colors: &BTreeMap<String, Color>) -> Result<(), ConfigError> {
    // Map from color back to the first name that used it.
    let mut seen: BTreeMap<Color, &str> = BTreeMap::new();
    for (name, color) in colors {
        if let Some(first) = seen.insert(*color, name) {
            return Err(ConfigError::DuplicateTileColor(
                first.to_owned(),
                name.clone(),
                *color,
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> Result<Tokens, ConfigError> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../theme/tokens.toml");
        Tokens::load(&path)
    }

    #[test]
    fn the_shipped_file_is_valid() -> Result<(), ConfigError> {
        let tokens = shipped()?;
        assert_eq!(tokens.dark.accent.hex(), "#22D3EE");
        assert_eq!(tokens.top_bar.height_px, 32);
        assert_eq!(tokens.window.radius_px, 6);
        assert_eq!(tokens.menu.radius_px, 8);
        Ok(())
    }

    #[test]
    fn every_blueprint_tile_is_present() -> Result<(), ConfigError> {
        let tokens = shipped()?;
        for app in [
            "nexus",
            "messages",
            "contacts",
            "calendar",
            "notes",
            "mail",
            "waterfox",
            "vlc",
            "calculator",
            "shortcuts",
            "settings",
            "terminal",
            "audit_log",
        ] {
            assert!(tokens.tiles.contains_key(app), "missing tile for {app}");
        }
        Ok(())
    }

    #[test]
    fn the_built_in_copy_is_the_real_file() -> Result<(), ConfigError> {
        assert_eq!(Tokens::built_in(), shipped()?);
        Ok(())
    }

    #[test]
    fn the_emergency_palette_matches_the_blueprint() -> Result<(), ConfigError> {
        let shipped = shipped()?;
        let emergency = Tokens::emergency();
        assert_eq!(emergency.dark, shipped.dark);
        assert_eq!(emergency.wallpaper, shipped.wallpaper);
        assert_eq!(emergency.window, shipped.window);
        Ok(())
    }

    #[test]
    fn duplicate_tile_colors_are_caught() -> Result<(), ConfigError> {
        let mut tokens = shipped()?;
        let nexus = tokens.tiles["nexus"];
        tokens.tiles.insert("zzz_new_app".to_owned(), nexus);
        assert!(matches!(
            tokens.validate(),
            Err(ConfigError::DuplicateTileColor(..))
        ));
        Ok(())
    }

    #[test]
    fn faint_text_is_caught() -> Result<(), ConfigError> {
        let mut tokens = shipped()?;
        tokens.dark.text_3 = Color::new(0x60, 0x60, 0x60);
        assert!(matches!(
            tokens.validate(),
            Err(ConfigError::LowContrast { text: "text_3", .. })
        ));
        Ok(())
    }

    #[test]
    fn bad_opacity_is_caught() -> Result<(), ConfigError> {
        let mut tokens = shipped()?;
        tokens.dark.line_opacity = 1.5;
        assert!(matches!(tokens.validate(), Err(ConfigError::BadOpacity(_))));
        Ok(())
    }
}
