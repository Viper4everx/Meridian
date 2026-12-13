//! `meridian-image-viewer PICTURE`: Meridian's Image Viewer (blueprint
//! section 1, "Internet & media"; ours, in Rust, decision D35). Opens
//! pictures from Gallery and anywhere else, with next and previous through
//! the pictures in the same folder (arrow keys or the buttons), fit to the
//! window or actual size with zoom, and full screen.

use std::path::{Path, PathBuf};

use iced::keyboard::{key::Named, Key};
use iced::widget::{button, container, image, mouse_area, text, Column, Row, Space};
use iced::{
    Alignment, Background, Border, Color, ContentFit, Element, Length, Subscription, Task, Theme,
};
use meridian_config::words::{t, tf};
use meridian_shell::nexus::files;
use meridian_shell::style::{self, Look};
use meridian_shell::symbols::{self, Symbol};

/// The kinds of picture it opens.
const EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];

/// Larger pictures are refused (they would take too much memory).
const MAX_PIXELS: u64 = 120_000_000;

pub fn is_picture(path: &Path) -> bool {
    EXTENSIONS.contains(&files::extension(&path.to_string_lossy()).as_str())
}

/// The pictures in `picture`'s folder, in name order, and where `picture`
/// is among them.
pub fn siblings(picture: &Path) -> (Vec<PathBuf>, usize) {
    let folder = picture.parent().unwrap_or(Path::new("/"));
    let mut list: Vec<PathBuf> = files::list(folder)
        .map(|entries| {
            entries
                .into_iter()
                .filter(|e| !e.is_dir && is_picture(&e.path))
                .map(|e| e.path)
                .collect()
        })
        .unwrap_or_default();
    if !list.iter().any(|p| p == picture) {
        list.insert(0, picture.to_path_buf());
    }
    let at = list.iter().position(|p| p == picture).unwrap_or(0);
    (list, at)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zoom {
    /// The whole picture fits the window.
    Fit,
    /// Actual size; the mouse wheel zooms and dragging moves.
    Actual,
}

struct Viewer {
    look: Look,
    rtl: bool,
    pictures: Vec<PathBuf>,
    at: usize,
    handle: Option<image::Handle>,
    /// Width × height, or why it can't be shown.
    info: Result<(u32, u32), String>,
    zoom: Zoom,
    full_screen: bool,
    /// An animated GIF's frames and how long each shows (the visual pass);
    /// empty for still pictures.
    frames: Vec<(image::Handle, std::time::Duration)>,
    frame: usize,
}

#[derive(Debug, Clone)]
enum Message {
    Step(i64),
    First,
    Last,
    SetZoom(Zoom),
    ToggleFullScreen,
    LeaveFullScreen,
    Key(Key),
    LookChanged,
    /// The next frame of an animated GIF.
    NextFrame,
}

impl Viewer {
    fn current(&self) -> Option<&PathBuf> {
        self.pictures.get(self.at)
    }

    fn load(&mut self) {
        self.zoom = Zoom::Fit;
        let Some(path) = self.current().cloned() else {
            self.handle = None;
            self.info = Err(t("No picture").into());
            return;
        };
        self.info = match ::image::image_dimensions(&path) {
            Ok((w, h)) if u64::from(w) * u64::from(h) > MAX_PIXELS => {
                Err(t("This picture is too large to show.").into())
            }
            Ok(size) => Ok(size),
            Err(_) => Err(t("This picture can't be shown.").into()),
        };
        self.handle = self.info.is_ok().then(|| image::Handle::from_path(&path));
        self.frames = if self.info.is_ok() {
            gif_frames(&path)
        } else {
            Vec::new()
        };
        self.frame = 0;
        if let Some((first, _)) = self.frames.first() {
            self.handle = Some(first.clone());
        }
    }
}

/// Most memory an animation's frames may take; bigger ones show their
/// first frame only.
const MAX_ANIMATION_BYTES: usize = 256 * 1024 * 1024;

/// An animated GIF's frames, each with how long it shows (at least 20 ms,
/// as browsers do). Empty for still pictures, other formats, or animations
/// too big to keep in memory.
fn gif_frames(path: &std::path::Path) -> Vec<(image::Handle, std::time::Duration)> {
    use ::image::AnimationDecoder;
    let is_gif = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("gif"));
    if !is_gif {
        return Vec::new();
    }
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let Ok(decoder) = ::image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file)) else {
        return Vec::new();
    };
    let mut frames = Vec::new();
    let mut bytes = 0usize;
    for frame in decoder.into_frames() {
        let Ok(frame) = frame else { break };
        let (num, den) = frame.delay().numer_denom_ms();
        let ms = num.checked_div(den).map_or(100, |ms| ms.max(20));
        let buffer = frame.into_buffer();
        let (w, h) = buffer.dimensions();
        bytes += buffer.len();
        if bytes > MAX_ANIMATION_BYTES {
            return Vec::new();
        }
        frames.push((
            image::Handle::from_rgba(w, h, buffer.into_raw()),
            std::time::Duration::from_millis(u64::from(ms)),
        ));
    }
    if frames.len() > 1 {
        frames
    } else {
        Vec::new()
    }
}

fn boot() -> (Viewer, Task<Message>) {
    let given = std::env::args_os().nth(1).map(PathBuf::from);
    let (pictures, at) = match given.and_then(|p| std::path::absolute(p).ok()) {
        Some(p) => siblings(&p),
        None => (Vec::new(), 0),
    };
    let mut v = Viewer {
        look: Look::load(),
        rtl: style::is_rtl(),
        pictures,
        at,
        handle: None,
        info: Err(String::new()),
        zoom: Zoom::Fit,
        full_screen: false,
        frames: Vec::new(),
        frame: 0,
    };
    v.load();
    (v, Task::none())
}

fn set_full_screen(on: bool) -> Task<Message> {
    let mode = if on {
        iced::window::Mode::Fullscreen
    } else {
        iced::window::Mode::Windowed
    };
    iced::window::latest().and_then(move |id| iced::window::set_mode(id, mode))
}

fn update(v: &mut Viewer, message: Message) -> Task<Message> {
    match message {
        Message::NextFrame => {
            if !v.frames.is_empty() {
                v.frame = (v.frame + 1) % v.frames.len();
                v.handle = Some(v.frames[v.frame].0.clone());
            }
        }
        Message::Step(step) => {
            let last = v.pictures.len().saturating_sub(1) as i64;
            let next = (v.at as i64 + step).clamp(0, last) as usize;
            if next != v.at {
                v.at = next;
                v.load();
            }
        }
        Message::First => {
            v.at = 0;
            v.load();
        }
        Message::Last => {
            v.at = v.pictures.len().saturating_sub(1);
            v.load();
        }
        Message::SetZoom(z) => v.zoom = z,
        Message::ToggleFullScreen => {
            v.full_screen = !v.full_screen;
            return set_full_screen(v.full_screen);
        }
        Message::LeaveFullScreen => {
            if v.full_screen {
                v.full_screen = false;
                return set_full_screen(false);
            }
        }
        Message::Key(key) => {
            // "Next" is toward the end of the line: right, or left in
            // right-to-left languages.
            let (back, forward) = if v.rtl {
                (Named::ArrowRight, Named::ArrowLeft)
            } else {
                (Named::ArrowLeft, Named::ArrowRight)
            };
            return match key.as_ref() {
                Key::Named(n) if n == back => update(v, Message::Step(-1)),
                Key::Named(n) if n == forward => update(v, Message::Step(1)),
                Key::Named(Named::Space | Named::PageDown) => update(v, Message::Step(1)),
                Key::Named(Named::Backspace | Named::PageUp) => update(v, Message::Step(-1)),
                Key::Named(Named::Home) => update(v, Message::First),
                Key::Named(Named::End) => update(v, Message::Last),
                Key::Named(Named::F11) | Key::Character("f") => {
                    update(v, Message::ToggleFullScreen)
                }
                Key::Named(Named::Escape) => update(v, Message::LeaveFullScreen),
                Key::Character("0") => update(v, Message::SetZoom(Zoom::Fit)),
                Key::Character("1") => update(v, Message::SetZoom(Zoom::Actual)),
                _ => Task::none(),
            };
        }
        Message::LookChanged => v.look = Look::load(),
    }
    Task::none()
}

fn icon_button<'a>(
    look: Look,
    symbol: Symbol,
    press: Option<Message>,
    active: bool,
) -> Element<'a, Message> {
    let colour = if press.is_some() {
        look.text
    } else {
        Color {
            a: 0.35,
            ..look.text
        }
    };
    button(
        image(symbols::handle(symbol, 36, style::rgb(colour)))
            .width(18)
            .height(18),
    )
    .padding(8)
    .style(move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: (active || hover).then_some(Background::Color(Color {
                a: if active { 0.18 } else { 0.08 },
                ..if active { look.accent } else { look.ink }
            })),
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    })
    .on_press_maybe(press)
    .into()
}

fn text_button<'a>(
    look: Look,
    label: &'a str,
    press: Message,
    active: bool,
) -> Element<'a, Message> {
    button(text(label).size(13))
        .padding([6, 10])
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: (active || hover).then_some(Background::Color(Color {
                    a: if active { 0.18 } else { 0.08 },
                    ..if active { look.accent } else { look.ink }
                })),
                text_color: look.text,
                border: Border {
                    radius: 6.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .on_press(press)
        .into()
}

fn view(v: &Viewer) -> Element<'_, Message> {
    let look = v.look;
    let picture: Element<'_, Message> = match (&v.handle, &v.info) {
        (Some(h), Ok(_)) => match v.zoom {
            Zoom::Fit => image(h.clone())
                .content_fit(ContentFit::ScaleDown)
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
            Zoom::Actual => image::viewer(h.clone())
                .min_scale(0.1)
                .max_scale(16.0)
                .scale_step(0.15)
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        },
        (_, Err(why)) => container(text(why.clone()).size(15).color(look.text_2))
            .center(Length::Fill)
            .into(),
        _ => Space::new().into(),
    };
    // Double-click switches full screen, as in most viewers.
    let stage = container(
        mouse_area(container(picture).center(Length::Fill))
            .on_double_click(Message::ToggleFullScreen),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_: &Theme| container::Style {
        // Pictures look best on a dark, quiet background in every theme.
        background: Some(Background::Color(Color::from_rgb8(0x10, 0x12, 0x17))),
        ..container::Style::default()
    });
    if v.full_screen {
        return stage.into();
    }
    let name = v
        .current()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let count = v.pictures.len();
    let detail = match &v.info {
        Ok((w, h)) => format!(
            "{} · {w} × {h}",
            tf("{n} of {count}", &[("n", &(v.at + 1)), ("count", &count)])
        ),
        Err(_) if count > 0 => tf("{n} of {count}", &[("n", &(v.at + 1)), ("count", &count)]),
        Err(_) => String::new(),
    };
    let (prev_sym, next_sym) = if v.rtl {
        (Symbol::ChevronLeft, Symbol::Chevron)
    } else {
        (Symbol::Chevron, Symbol::ChevronLeft)
    };
    let mut items: Vec<Element<'_, Message>> = vec![
        // "Previous" points back (left), "next" forward (right); mirrored
        // for right-to-left languages.
        icon_button(
            look,
            next_sym,
            (v.at > 0).then_some(Message::Step(-1)),
            false,
        ),
        icon_button(
            look,
            prev_sym,
            (v.at + 1 < count).then_some(Message::Step(1)),
            false,
        ),
        Column::new()
            .push(text(name).size(14).color(look.text))
            .push(text(detail).size(12).color(look.text_2))
            .width(Length::Fill)
            .into(),
        text_button(
            look,
            t("Fit"),
            Message::SetZoom(Zoom::Fit),
            v.zoom == Zoom::Fit,
        ),
        text_button(
            look,
            "100%",
            Message::SetZoom(Zoom::Actual),
            v.zoom == Zoom::Actual,
        ),
        icon_button(look, Symbol::Screen, Some(Message::ToggleFullScreen), false),
    ];
    if v.rtl {
        items.reverse();
    }
    let toolbar = container(
        Row::with_children(items)
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding([6, 10])
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface)),
        ..container::Style::default()
    });
    Column::new()
        .push(toolbar)
        .push(stage)
        .height(Length::Fill)
        .into()
}

fn subscription(v: &Viewer) -> Subscription<Message> {
    let keys = iced::event::listen_with(|event, _status, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. }) => {
            Some(Message::Key(key))
        }
        _ => None,
    });
    let mut subs = vec![
        keys,
        Subscription::run(style::appearance_changes).map(|()| Message::LookChanged),
    ];
    // An animated GIF plays (each frame for its own time).
    if let Some((_, delay)) = v.frames.get(v.frame) {
        subs.push(iced::time::every(*delay).map(|_| Message::NextFrame));
    }
    Subscription::batch(subs)
}

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();
    let look = Look::load();
    iced::application(boot, update, view)
        .title(|v: &Viewer| {
            v.current()
                .and_then(|p| p.file_name())
                .map(|n| format!("{} — {}", n.to_string_lossy(), t("Image Viewer")))
                .unwrap_or_else(|| t("Image Viewer").into())
        })
        .theme(|v: &Viewer| v.look.theme())
        .style(|v: &Viewer, _t: &Theme| iced::theme::Style {
            background_color: v.look.surface,
            text_color: v.look.text,
        })
        .default_font(look.font)
        .subscription(subscription)
        .window(iced::window::Settings {
            // See-through themes, with blur behind (D88).
            transparent: true,
            size: iced::Size::new(960.0, 680.0),
            // See docs/window-sizes.md.
            min_size: Some(iced::Size::new(360.0, 280.0)),
            platform_specific: iced::window::settings::PlatformSpecific {
                application_id: "meridian-image-viewer".into(),
                ..Default::default()
            },
            ..iced::window::Settings::default()
        })
        .run()
}

#[cfg(test)]
mod tests {

    /// A tiny two-frame GIF made here, written to a temporary file.
    fn two_frame_gif(dir: &std::path::Path) -> std::path::PathBuf {
        use ::image::codecs::gif::GifEncoder;
        use ::image::{Delay, Frame, RgbaImage};
        let path = dir.join("blink.gif");
        let file = std::fs::File::create(&path).unwrap_or_else(|e| panic!("{e}"));
        let mut enc = GifEncoder::new(file);
        for colour in [[255u8, 0, 0, 255], [0, 0, 255, 255]] {
            let img = RgbaImage::from_pixel(4, 4, ::image::Rgba(colour));
            let frame = Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(150, 1));
            enc.encode_frame(frame).unwrap_or_else(|e| panic!("{e}"));
        }
        path
    }

    #[test]
    fn animated_gifs_have_their_frames_and_timing() {
        let dir = std::env::temp_dir().join(format!("viewer-gif-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let frames = gif_frames(&two_frame_gif(&dir));
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].1, std::time::Duration::from_millis(150));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn other_pictures_are_still() {
        assert!(gif_frames(std::path::Path::new("/nonexistent/photo.png")).is_empty());
    }

    use super::*;

    #[test]
    fn pictures_in_the_folder_in_name_order() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("meridian-viewer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        for name in ["b 10.jpg", "b 2.png", "a.webp", "notes.txt", "c.GIF"] {
            std::fs::write(dir.join(name), "x")?;
        }
        std::fs::create_dir(dir.join("folder.png"))?;
        let (list, at) = siblings(&dir.join("b 2.png"));
        let names: Vec<_> = list
            .iter()
            .map(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
            .collect();
        assert_eq!(names, ["a.webp", "b 2.png", "b 10.jpg", "c.GIF"]);
        assert_eq!(at, 1);
        assert!(!is_picture(Path::new("x.txt")));
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
