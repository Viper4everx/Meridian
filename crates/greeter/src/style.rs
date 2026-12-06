//! The shared look of the three password screens, from theme/tokens.toml.
//!
//! The prototype has not arrived yet, so these screens follow the blueprint's
//! rules (colors, 8 px menu radius, accent for focus) in the simplest calm
//! layout: one card in the middle of the screen. See docs/known-gaps.md.

use iced::widget::{button, container, overlay::menu, pick_list, text_input};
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
    /// Text on the accent colour.
    pub on_accent: Color,
    pub line: Color,
    /// The theme's border colour, fully solid (used faintly).
    pub ink: Color,
    pub radius: f32,
}

fn color(c: meridian_config::Color) -> Color {
    Color::from_rgb8(c.r, c.g, c.b)
}

impl Palette {
    /// The default theme (Navy, decision D34): before anyone is chosen, or
    /// for someone whose colours are not recorded yet.
    pub fn load() -> Self {
        let tokens = Tokens::installed_or_built_in();
        let look = meridian_config::appearance::resolve(&tokens, |_| None);
        Self::from_colors(
            meridian_config::login_wallpaper::LoginColors::from_look(&look.colors),
            &tokens,
        )
    }

    /// The colours of `login`'s chosen theme (your request after D34), as
    /// recorded by the system service; the default theme otherwise.
    pub fn for_login(login: Option<&str>) -> Self {
        let recorded = login.and_then(uid_of).and_then(|uid| {
            meridian_config::login_wallpaper::colors_for(
                std::path::Path::new(meridian_config::login_wallpaper::LOGIN_DIR),
                uid,
            )
        });
        match recorded {
            Some(colors) => Self::from_colors(colors, &Tokens::installed_or_built_in()),
            None => Self::load(),
        }
    }

    fn from_colors(c: meridian_config::login_wallpaper::LoginColors, tokens: &Tokens) -> Self {
        let ink = color(c.line);
        Self {
            surface: color(c.surface),
            surface_2: color(c.surface_2),
            surface_3: color(c.surface_3),
            text: color(c.text),
            text_2: color(c.text_2),
            text_3: color(c.text_3),
            accent: color(c.accent),
            red: color(c.red),
            on_accent: color(c.on_accent),
            line: Color {
                a: tokens.dark.line_strong_opacity as f32,
                ..ink
            },
            ink,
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
                    self.on_accent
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

/// The sign-in screen's fields float straight on the wallpaper (your
/// request after decision D34: no box around them). Each field is a
/// see-through panel of the theme colour, so it stays readable on any
/// picture.
const FIELD_OPACITY: f32 = 0.72;
const FIELD_RADIUS: f32 = 12.0;

impl Palette {
    fn glass(self) -> Background {
        Background::Color(Color {
            a: FIELD_OPACITY,
            ..self.surface
        })
    }

    fn soft_line(self) -> Color {
        Color {
            a: 0.28,
            ..self.ink
        }
    }

    /// The account chooser.
    pub fn account(self) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
        move |_, status| pick_list::Style {
            text_color: self.text,
            placeholder_color: self.text_3,
            handle_color: self.text_2,
            background: self.glass(),
            border: Border {
                color: match status {
                    pick_list::Status::Active => self.soft_line(),
                    _ => self.accent,
                },
                width: 1.0,
                radius: FIELD_RADIUS.into(),
            },
        }
    }

    /// The list of accounts that opens under the chooser.
    pub fn account_menu(self) -> impl Fn(&Theme) -> menu::Style {
        move |_| menu::Style {
            background: Background::Color(self.surface),
            border: Border {
                color: self.soft_line(),
                width: 1.0,
                radius: FIELD_RADIUS.into(),
            },
            text_color: self.text,
            selected_text_color: self.text,
            selected_background: Background::Color(Color {
                a: 0.35,
                ..self.accent
            }),
            shadow: iced::Shadow::default(),
        }
    }

    /// The panel holding the password and the arrow that signs in.
    pub fn password_field(self, active: bool) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(self.glass()),
            border: Border {
                color: if active {
                    self.accent
                } else {
                    self.soft_line()
                },
                width: 1.0,
                radius: FIELD_RADIUS.into(),
            },
            text_color: Some(self.text),
            ..container::Style::default()
        }
    }

    /// The password text itself, drawn inside [`Self::password_field`].
    pub fn bare_input(self) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
        move |_, _| text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            icon: self.text_3,
            placeholder: self.text_3,
            value: self.text,
            selection: Color {
                a: 0.4,
                ..self.accent
            },
        }
    }

    /// The round arrow button at the end of the password field.
    pub fn go(self) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |_, status| button::Style {
            background: Some(Background::Color(match status {
                button::Status::Disabled => Color {
                    a: 0.25,
                    ..self.text_3
                },
                button::Status::Hovered | button::Status::Pressed => Color {
                    a: 0.85,
                    ..self.accent
                },
                button::Status::Active => self.accent,
            })),
            text_color: if status == button::Status::Disabled {
                self.text_3
            } else {
                self.on_accent
            },
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }

    /// Restart and Shut down: small see-through round buttons in a corner.
    pub fn quiet(self) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |_, status| button::Style {
            background: Some(match status {
                button::Status::Hovered | button::Status::Pressed => {
                    Background::Color(self.surface)
                }
                _ => self.glass(),
            }),
            text_color: self.text_2,
            border: Border {
                color: self.soft_line(),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..button::Style::default()
        }
    }

    /// A message (a wrong password) on its own small panel.
    pub fn note(self) -> impl Fn(&Theme) -> container::Style {
        move |_| container::Style {
            background: Some(self.glass()),
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
            },
            text_color: Some(self.red),
            ..container::Style::default()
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

/// The plain grey wallpaper (generated from the tokens when the image is
/// built), for people who chose it or whose choice cannot be shown.
const GREY: &str = "/usr/share/os-branding/wallpaper.png";

/// A person's user id, from /etc/passwd.
fn uid_of(login: &str) -> Option<u32> {
    std::fs::read_to_string("/etc/passwd")
        .ok()?
        .lines()
        .find_map(|line| {
            let mut f = line.split(':');
            (f.next()? == login).then(|| f.nth(1)?.parse().ok())?
        })
}

/// The signed-in person (the lock screen and password prompt run as them).
pub fn current_login() -> Option<String> {
    let uid = std::fs::metadata("/proc/self").ok().map(|m| {
        use std::os::unix::fs::MetadataExt;
        m.uid()
    })?;
    std::fs::read_to_string("/etc/passwd")
        .ok()?
        .lines()
        .find_map(|line| {
            let f: Vec<&str> = line.split(':').collect();
            (f.get(2)?.parse::<u32>().ok()? == uid).then(|| f[0].to_string())
        })
}

/// The picture file for a person: their chosen wallpaper (decision D34,
/// shown on these screens at your request), or the grey.
fn wallpaper_file(login: Option<&str>) -> std::path::PathBuf {
    let (w, h) = meridian_config::login_wallpaper::largest_screen();
    login
        .and_then(uid_of)
        .and_then(|uid| {
            meridian_config::login_wallpaper::picture_for(
                std::path::Path::new(meridian_config::login_wallpaper::LOGIN_DIR),
                uid,
                w,
                h,
            )
        })
        .unwrap_or_else(|| std::path::PathBuf::from(GREY))
}

/// Reads a picture and darkens it by `dim` (0.0 keeps it as is). Done
/// once, in memory, instead of drawing a dark layer on top: iced's software
/// renderer drew such a layer over the dialog on the first frame.
fn load_wallpaper(path: &std::path::Path, dim: f32) -> Option<iced::widget::image::Handle> {
    let (w, h) = image::image_dimensions(path).ok()?;
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return None;
    }
    let mut pixels = image::open(path).ok()?.to_rgba8();
    let keep = (1.0 - dim).clamp(0.0, 1.0);
    if keep < 1.0 {
        for pixel in pixels.chunks_exact_mut(4) {
            for channel in &mut pixel[..3] {
                *channel = (f32::from(*channel) * keep).round() as u8;
            }
        }
    }
    Some(iced::widget::image::Handle::from_rgba(
        w,
        h,
        pixels.into_raw(),
    ))
}

/// The wallpaper for `login` (None: nobody chosen yet), darkened by `dim`.
/// Each picture is read once and kept.
pub fn wallpaper(login: Option<&str>, dim: f32) -> Option<iced::widget::image::Handle> {
    // Remembered per person and dimming (these screens redraw often; each
    // screen is a short-lived program, so a new choice is seen next time).
    type Cache =
        std::collections::HashMap<(Option<String>, u32), Option<iced::widget::image::Handle>>;
    static CACHE: std::sync::Mutex<Option<Cache>> = std::sync::Mutex::new(None);
    let key = (login.map(String::from), (dim * 100.0) as u32);
    let mut cache = CACHE.lock().ok()?;
    let cache = cache.get_or_insert_with(Default::default);
    if let Some(found) = cache.get(&key) {
        return found.clone();
    }
    let loaded = load_wallpaper(&wallpaper_file(login), dim)
        .or_else(|| load_wallpaper(std::path::Path::new(GREY), dim));
    cache.insert(key, loaded.clone());
    loaded
}

/// `picture` filling the whole screen behind `content` (a plain colour if
/// there is none).
///
/// These screens draw it themselves rather than letting the compositor's
/// wallpaper show through: software drawing produces opaque pictures, and an
/// opaque backdrop also hides open windows while a password is typed.
pub fn backdrop<'a, M: 'a>(
    palette: Palette,
    picture: Option<iced::widget::image::Handle>,
    content: iced::Element<'a, M>,
) -> iced::Element<'a, M> {
    use iced::widget::{container, image, stack};
    use iced::{ContentFit, Length};
    let picture: iced::Element<'a, M> = match picture {
        Some(handle) => image(handle)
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

/// Where the image build puts the coloured logo (decision D44).
pub const LOGO_FILE: &str = "/usr/share/os-branding/logo.png";

/// The operating system's logo for the sign-in screen (read once). None if
/// the file is missing: the screen then shows no logo.
pub fn logo() -> Option<iced::widget::image::Handle> {
    static LOGO: std::sync::OnceLock<Option<iced::widget::image::Handle>> =
        std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        let img = image::open(LOGO_FILE).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        Some(iced::widget::image::Handle::from_rgba(w, h, img.into_raw()))
    })
    .clone()
}
