//! The shared look of the three password screens, from theme/tokens.toml.
//!
//! The prototype has not arrived yet, so these screens follow the blueprint's
//! rules (colors, 8 px menu radius, accent for focus) in the simplest calm
//! layout: one card in the middle of the screen. See docs/known-gaps.md.

use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Theme};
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
            // No drop shadow: iced's software renderer drew it on top of
            // the card on full redraws (found in VM testing).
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

/// The password field's name, so it can be given keyboard focus.
pub const PASSWORD_FIELD: &str = "password";

/// Puts the typing cursor in the password field, so people can type at once
/// (iced text fields otherwise wait for a click).
pub fn focus_password<T>() -> iced::Task<T> {
    iced::widget::operation::focus(PASSWORD_FIELD)
}

/// Where the wallpaper picture is installed (generated from the tokens when
/// the image is built).
const WALLPAPER: &str = "/usr/share/os-branding/wallpaper.png";

/// Reads the wallpaper and darkens it by `dim` (0.0 keeps it as is). Done
/// once, in memory, instead of drawing a dark layer on top: iced's software
/// renderer drew such a layer over the dialog on the first frame.
fn load_wallpaper(dim: f32) -> Option<iced::widget::image::Handle> {
    let file = std::fs::File::open(WALLPAPER).ok()?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).ok()?;
    pixels.truncate(info.buffer_size());
    if info.color_type != png::ColorType::Rgba {
        return None;
    }
    let keep = (1.0 - dim).clamp(0.0, 1.0);
    for pixel in pixels.chunks_exact_mut(4) {
        for channel in &mut pixel[..3] {
            *channel = (f32::from(*channel) * keep).round() as u8;
        }
    }
    Some(iced::widget::image::Handle::from_rgba(
        info.width,
        info.height,
        pixels,
    ))
}

/// The wallpaper filling the whole screen, optionally darkened, behind
/// `content`.
///
/// These screens draw it themselves rather than letting the compositor's
/// wallpaper show through: software drawing produces opaque pictures, and an
/// opaque backdrop also hides open windows while a password is typed.
pub fn backdrop<'a, M: 'a>(
    palette: Palette,
    dim: f32,
    content: iced::Element<'a, M>,
) -> iced::Element<'a, M> {
    use iced::widget::{container, image, stack};
    use iced::{ContentFit, Length};
    // Loaded once per program and kept (Rust concept: `OnceLock` runs the
    // loading code the first time and hands out the same result after).
    static PICTURE: std::sync::OnceLock<Option<iced::widget::image::Handle>> =
        std::sync::OnceLock::new();
    let picture: iced::Element<'a, M> = match PICTURE.get_or_init(|| load_wallpaper(dim)) {
        Some(handle) => image(handle.clone())
            .content_fit(ContentFit::Cover)
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        None => container(iced::widget::Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(palette.surface_2)),
                ..container::Style::default()
            })
            .into(),
    };
    stack![picture, content].into()
}
