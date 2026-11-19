//! Colors and sizes, from theme/tokens.toml.

use iced::widget::{button, container};
use iced::{Background, Border, Color, Theme};
use meridian_config::Tokens;

fn color(c: meridian_config::Color) -> Color {
    Color::from_rgb8(c.r, c.g, c.b)
}

/// Size of the bar's symbols, in pixels (24-unit grid scaled down).
pub const SYMBOL_PX: u32 = 18;

#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub bar_height: u32,
    pub bar_background: Color,
    /// Text on the bar, and on the current pill's background.
    pub white: Color,
    /// Text on the current (white) pill.
    pub dark: Color,
    pub surface: Color,
    pub surface_2: Color,
    pub surface_3: Color,
    pub text: Color,
    pub text_2: Color,
    pub accent: Color,
    pub green: Color,
    pub red: Color,
    pub amber: Color,
    pub line: Color,
    pub radius: f32,
}

impl Look {
    pub fn load() -> Self {
        let tokens = Tokens::installed_or_built_in();
        let p = &tokens.dark;
        Self {
            bar_height: tokens.top_bar.height_px,
            bar_background: Color {
                a: tokens.top_bar.background_opacity as f32,
                ..color(tokens.top_bar.background)
            },
            white: Color::WHITE,
            dark: color(p.bar),
            surface: color(p.surface),
            surface_2: color(p.surface_2),
            surface_3: color(p.surface_3),
            text: color(p.text),
            text_2: color(p.text_2),
            accent: color(p.accent),
            green: color(p.green),
            red: color(p.red),
            amber: color(p.amber),
            line: Color {
                a: p.line_strong_opacity as f32,
                ..Color::WHITE
            },
            radius: tokens.menu.radius_px as f32,
        }
    }

    pub fn bar(self) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(Background::Color(self.bar_background)),
            text_color: Some(self.white),
            ..container::Style::default()
        }
    }

    /// A desktop pill. `glow` (0 to 1) brightens it while it pulses.
    pub fn pill(
        self,
        current: bool,
        glow: f32,
    ) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |_, status| {
            let (background, text) = if current {
                (self.white, self.dark)
            } else {
                let base = match status {
                    button::Status::Hovered | button::Status::Pressed => 0.24,
                    _ => 0.12,
                };
                (
                    Color {
                        a: base + 0.5 * glow,
                        ..self.white
                    },
                    self.white,
                )
            };
            button::Style {
                background: Some(Background::Color(background)),
                text_color: text,
                border: Border {
                    radius: 10.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        }
    }

    /// The thin divider between the tools and the status symbols.
    pub fn divider(self) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(Background::Color(Color {
                a: 0.35,
                ..self.white
            })),
            ..container::Style::default()
        }
    }

    /// The live notice card.
    pub fn card(self) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(Background::Color(self.surface)),
            border: Border {
                color: self.line,
                width: 1.0,
                radius: self.radius.into(),
            },
            text_color: Some(self.text),
            ..container::Style::default()
        }
    }

    pub fn primary(self) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |_, status| button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered | button::Status::Pressed => Color {
                    a: 0.85,
                    ..self.accent
                },
                _ => self.accent,
            })),
            text_color: self.dark,
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }

    pub fn secondary(self) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |_, status| button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered | button::Status::Pressed => self.surface_3,
                _ => self.surface_2,
            })),
            text_color: self.text,
            border: Border {
                color: self.line,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..button::Style::default()
        }
    }
}

/// Right-to-left languages mirror the bar.
pub fn is_rtl() -> bool {
    let lang = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()))
        .unwrap_or_default();
    let code = lang.split(['_', '.', '@']).next().unwrap_or_default();
    matches!(
        code,
        "ar" | "he" | "fa" | "ur" | "yi" | "ps" | "dv" | "ckb" | "sd" | "ug"
    )
}

/// The system's name, from /etc/os-release.
pub fn os_name() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|l| l.strip_prefix("NAME="))
                .map(|v| v.trim_matches('"').to_string())
        })
        .unwrap_or_else(|| "this system".to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn rtl_languages_are_recognised() {
        // Only the language part counts.
        for (lang, rtl) in [
            ("ar_EG.UTF-8", true),
            ("he_IL", true),
            ("en_US.UTF-8", false),
            ("fr", false),
        ] {
            let code = lang.split(['_', '.', '@']).next().unwrap_or_default();
            let found = matches!(
                code,
                "ar" | "he" | "fa" | "ur" | "yi" | "ps" | "dv" | "ckb" | "sd" | "ug"
            );
            assert_eq!(found, rtl, "{lang}");
        }
    }
}
