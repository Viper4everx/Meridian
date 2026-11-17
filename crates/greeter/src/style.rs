//! The shared look of the three password screens, from theme/tokens.toml.
//!
//! The prototype has not arrived yet, so these screens follow the blueprint's
//! rules (colors, 8 px menu radius, accent for focus) in the simplest calm
//! layout: one card in the middle of the screen. See docs/known-gaps.md.

use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};
use meridian_config::Tokens;

/// The colors the screens use, converted once from the tokens.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub surface: Color,
    pub surface_2: Color,
    pub surface_3: Color,
    pub text: Color,
    pub text_2: Color,
    pub text_3: Color,
    pub accent: Color,
    pub red: Color,
    pub line: Color,
    pub radius: f32,
}

fn color(c: meridian_config::Color) -> Color {
    Color::from_rgb8(c.r, c.g, c.b)
}

impl Palette {
    pub fn load() -> Self {
        let tokens = Tokens::installed_or_built_in();
        let p = &tokens.dark;
        Self {
            surface: color(p.surface),
            surface_2: color(p.surface_2),
            surface_3: color(p.surface_3),
            text: color(p.text),
            text_2: color(p.text_2),
            text_3: color(p.text_3),
            accent: color(p.accent),
            red: color(p.red),
            line: Color {
                a: p.line_strong_opacity as f32,
                ..Color::WHITE
            },
            radius: tokens.menu.radius_px as f32,
        }
    }

    /// The card holding the password field.
    pub fn card(self) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(Background::Color(self.surface)),
            border: Border {
                color: self.line,
                width: 1.0,
                radius: self.radius.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 24.0,
            },
            text_color: Some(self.text),
            ..container::Style::default()
        }
    }

    pub fn input(self) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
        move |_, status| {
            let focused = matches!(status, text_input::Status::Focused { .. });
            text_input::Style {
                background: Background::Color(self.surface_2),
                border: Border {
                    color: if focused { self.accent } else { self.line },
                    width: 1.0,
                    radius: 6.0.into(),
                },
                icon: self.text_3,
                placeholder: self.text_3,
                value: self.text,
                selection: Color {
                    a: 0.4,
                    ..self.accent
                },
            }
        }
    }

    /// The main button (Sign in, Unlock, Authenticate).
    pub fn primary(self) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |_, status| {
            let base = match status {
                button::Status::Hovered | button::Status::Pressed => Color {
                    a: 0.85,
                    ..self.accent
                },
                button::Status::Disabled => self.surface_3,
                button::Status::Active => self.accent,
            };
            button::Style {
                background: Some(Background::Color(base)),
                text_color: if status == button::Status::Disabled {
                    self.text_3
                } else {
                    // Dark text on the light accent keeps contrast high.
                    Color::from_rgb8(0x1C, 0x1D, 0x20)
                },
                border: Border {
                    radius: 6.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        }
    }

    /// Secondary buttons (Cancel, choosing a user).
    pub fn secondary(self) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |_, status| button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered | button::Status::Pressed => self.surface_3,
                _ => self.surface_2,
            })),
            text_color: self.text,
            border: Border {
                color: match status {
                    button::Status::Hovered => self.accent,
                    _ => self.line,
                },
                width: 1.0,
                radius: 6.0.into(),
            },
            ..button::Style::default()
        }
    }
}
