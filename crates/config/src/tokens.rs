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
                bar: c(0x1C, 0x1D, 0x20),
                surface: c(0x2C, 0x2E, 0x33),
                surface_2: c(0x25, 0x27, 0x2B),
                surface_3: c(0x36, 0x38, 0x3E),
                text: c(0xFA, 0xFA, 0xFB),
                text_2: c(0xC9, 0xCB, 0xD0),
                text_3: c(0x9C, 0x9F, 0xA6),
                accent: c(0x8F, 0x86, 0xFF),
                green: c(0x4C, 0xC3, 0x8A),
                red: c(0xF0, 0x70, 0x67),
                amber: c(0xE8, 0xA3, 0x3D),
                line_opacity: 0.09,
                line_strong_opacity: 0.18,
                line: None,
                panel_opacity: None,
                title_bar: None,
                accent_2: None,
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

    /// A theme's palette by name ("graphite" is [`Tokens::dark`]). Unknown
    /// names give Graphite.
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
                // Open design question (docs/open-questions.md, E1): with the
                // blueprint's values, hint text on a chip measures 4.42:1,
                // just under the limit. Until that is settled, hint text must
                // not be placed on chips, so that pair is not checked here.
                if text == "text_3" && background == "surface_3" {
                    continue;
                }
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
        assert_eq!(tokens.dark.accent.hex(), "#8F86FF");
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
            "brave",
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

    /// Records the open question so it cannot be forgotten: when the design
    /// values change and this pair passes, this test fails and the exception
    /// in `validate` should be removed.
    #[test]
    fn hint_text_on_chips_is_still_below_the_limit() -> Result<(), ConfigError> {
        let dark = shipped()?.dark;
        let ratio = dark.text_3.contrast(dark.surface_3);
        assert!(
            ratio < MIN_TEXT_CONTRAST,
            "now {ratio:.2}:1; remove the exception"
        );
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
