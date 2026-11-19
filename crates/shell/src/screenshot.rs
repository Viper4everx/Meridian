//! The screenshot tool (blueprint 4.9, Milestone 9 part 6):
//! `meridian-shell screenshot`, started by the camera icon, "Take a
//! screenshot" in the desktop menu, Ctrl+Shift+S, or an app asking through
//! meridian-portal.
//!
//! It asks the compositor to freeze the screen under the pointer, shows
//! that picture dimmed with a small toolbar (Area, Window, Full screen),
//! and once you pick, saves the part you chose to Downloads as
//! "Screenshot 2026-11-19 14.05.33.png". The compositor then copies it to
//! the clipboard (and records it on organization computers), and a
//! notification says where it went. Escape cancels.
//!
//! The saved file's path is printed, so meridian-portal can hand it to the
//! app that asked. Cancelling exits with status 1.

use std::path::{Path, PathBuf};

use iced::widget::{button, container, image, mouse_area, pin, row, stack, text, Space};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Point, Subscription, Task, Theme,
};

use crate::style::Look;

const BUS_NAME: &str = "org.meridian.Compositor";
const PATH: &str = "/org/meridian/Desktops";
const INTERFACE: &str = "org.meridian.Desktops1";
/// A drag shorter than this (in points) is a click, not an area.
const MIN_DRAG: f32 = 4.0;
/// How dark the screen gets outside what is picked.
const DIM: f32 = 0.45;

/// A rectangle in screen points: x, y, width, height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    /// The rectangle between where a drag started and where it is now
    /// (any direction), kept on the screen.
    pub fn between(a: Point, b: Point, screen_w: f32, screen_h: f32) -> Self {
        let x0 = a.x.min(b.x).clamp(0.0, screen_w);
        let y0 = a.y.min(b.y).clamp(0.0, screen_h);
        let x1 = a.x.max(b.x).clamp(0.0, screen_w);
        let y1 = a.y.max(b.y).clamp(0.0, screen_h);
        Area {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }

    fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.x + self.w && p.y >= self.y && p.y < self.y + self.h
    }

    /// The same rectangle in the picture's pixels (the screen may be
    /// scaled), kept inside the picture. None if nothing is left.
    pub fn to_pixels(self, scale: f64, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
        let s = scale as f32;
        let x0 = (self.x * s).round().clamp(0.0, width as f32) as u32;
        let y0 = (self.y * s).round().clamp(0.0, height as f32) as u32;
        let x1 = ((self.x + self.w) * s).round().clamp(0.0, width as f32) as u32;
        let y1 = ((self.y + self.h) * s).round().clamp(0.0, height as f32) as u32;
        (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
    }
}

/// The front window under a point (windows are listed front first).
pub fn window_at(p: Point, windows: &[Area]) -> Option<Area> {
    windows.iter().copied().find(|w| w.contains(p))
}

/// Part of an RGBA picture `width` pixels wide, fully opaque.
pub fn crop(pixels: &[u8], width: u32, (x, y, w, h): (u32, u32, u32, u32)) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let start = ((row * width + x) * 4) as usize;
        let end = start + (w * 4) as usize;
        if let Some(line) = pixels.get(start..end) {
            out.extend_from_slice(line);
        }
    }
    for alpha in out.iter_mut().skip(3).step_by(4) {
        *alpha = 255;
    }
    out
}

/// "Screenshot 2026-11-19 14.05.33.png" for a UTC time (`secs`) in a time
/// zone (`offset` seconds). Dots, not colons: colons are not allowed in
/// file names on Windows, and these files are often shared.
pub fn file_name(secs: u64, offset: i64) -> String {
    let (day, _) = crate::dates::local(secs, offset);
    let t = (i64::try_from(secs).unwrap_or(0) + offset).rem_euclid(86_400);
    format!(
        "Screenshot {:04}-{:02}-{:02} {:02}.{:02}.{:02}.png",
        day.year,
        day.month,
        day.day,
        t / 3600,
        t % 3600 / 60,
        t % 60
    )
}

/// The Downloads folder: from `~/.config/user-dirs.dirs` (the standard
/// place, which also holds its name in the person's language), or
/// `~/Downloads`.
pub fn downloads_dir(home: &Path, user_dirs: &str) -> PathBuf {
    for line in user_dirs.lines() {
        let Some(value) = line.trim().strip_prefix("XDG_DOWNLOAD_DIR=") else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        let path = match value.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(value),
        };
        // "$HOME/" alone means "no Downloads folder"; use the usual one.
        if path.is_absolute() && path != home {
            return path;
        }
    }
    home.join("Downloads")
}

/// A name not yet taken in `dir`: "Screenshot … (2).png" if needed.
pub fn unique_path(dir: &Path, name: &str, exists: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(name);
    if !exists(&first) {
        return first;
    }
    let stem = name.strip_suffix(".png").unwrap_or(name);
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}).png")))
        .find(|p| !exists(p))
        .unwrap_or(first)
}

// ---------------------------------------------------------------------------
// Talking to the compositor and the notifications service.

/// The frozen screen, as the compositor answered.
struct Frozen {
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    scale: f64,
    windows: Vec<Area>,
}

type CaptureAnswer = (String, u32, u32, f64, Vec<(i32, i32, i32, i32)>);

async fn capture() -> anyhow::Result<Frozen> {
    let conn = zbus::Connection::session().await?;
    let reply = conn
        .call_method(Some(BUS_NAME), PATH, Some(INTERFACE), "Capture", &())
        .await?;
    let (file, width, height, scale, windows): CaptureAnswer = reply.body().deserialize()?;
    let pixels = std::fs::read(&file)?;
    // Not needed on disk any more: the picture is in memory now.
    let _ = std::fs::remove_file(&file);
    if pixels.len() != (width * height * 4) as usize {
        anyhow::bail!("the screen picture has the wrong size");
    }
    Ok(Frozen {
        pixels,
        width,
        height,
        scale: if scale > 0.0 { scale } else { 1.0 },
        windows: windows
            .into_iter()
            .map(|(x, y, w, h)| Area {
                x: x as f32,
                y: y as f32,
                w: w as f32,
                h: h as f32,
            })
            .collect(),
    })
}

/// After saving: the compositor copies it and records it; a notification
/// says where it went.
async fn announce(path: String, area: &'static str) {
    let Ok(conn) = zbus::Connection::session().await else {
        return;
    };
    let _ = conn
        .call_method(
            Some(BUS_NAME),
            PATH,
            Some(INTERFACE),
            "ScreenshotTaken",
            &(path.as_str(), area),
        )
        .await;
    let hints: std::collections::HashMap<&str, zbus::zvariant::Value<'_>> =
        std::collections::HashMap::new();
    let _ = conn
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                "meridian",
                0u32,
                "",
                "Screenshot saved",
                "Saved to Downloads and copied to the clipboard.",
                Vec::<&str>::new(),
                hints,
                -1i32,
            ),
        )
        .await;
}

// ---------------------------------------------------------------------------
// The window.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Area,
    Window,
}

struct Shot {
    look: Look,
    frozen: Frozen,
    picture: image::Handle,
    mode: Mode,
    /// The screen's size in points.
    screen: (f32, f32),
    pointer: Point,
    /// Where an Area drag started.
    drag_from: Option<Point>,
}

#[iced_layershell::to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    SetMode(Mode),
    FullScreen,
    Press,
    Release,
    Moved(Point),
    Opened(iced::Size),
    Cancel,
    Done,
    Nothing,
}

impl Shot {
    /// What would be taken now: the area being dragged, or the window
    /// under the pointer.
    fn picked(&self) -> Option<Area> {
        match self.mode {
            Mode::Area => self
                .drag_from
                .map(|from| Area::between(from, self.pointer, self.screen.0, self.screen.1)),
            Mode::Window => window_at(self.pointer, &self.frozen.windows),
        }
    }

    /// Saves `area` and finishes.
    fn take(&self, area: Area, what: &'static str) -> Task<Message> {
        let f = &self.frozen;
        let Some(rect) = area.to_pixels(f.scale, f.width, f.height) else {
            return Task::none();
        };
        match save(&crop(&f.pixels, f.width, rect), rect.2, rect.3) {
            Ok(path) => {
                let shown = path.to_string_lossy().into_owned();
                // For meridian-portal: the app that asked gets this file.
                println!("{shown}");
                Task::perform(announce(shown, what), |()| Message::Done)
            }
            Err(err) => {
                tracing::warn!("screenshot not saved: {err}");
                iced::exit()
            }
        }
    }
}

/// Writes the picture as a PNG in Downloads; answers where.
fn save(rgba: &[u8], width: u32, height: u32) -> anyhow::Result<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or_else(|| anyhow::anyhow!("no home"))?);
    let user_dirs =
        std::fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
    let dir = downloads_dir(&home, &user_dirs);
    std::fs::create_dir_all(&dir)?;
    let name = file_name(crate::dates::now_secs(), crate::dates::local_offset());
    let path = unique_path(&dir, &name, |p| p.exists());
    let size = tiny_skia::IntSize::from_wh(width, height)
        .ok_or_else(|| anyhow::anyhow!("empty picture"))?;
    // Fully opaque pixels are the same premultiplied or not.
    let pixmap = tiny_skia::Pixmap::from_vec(rgba.to_vec(), size)
        .ok_or_else(|| anyhow::anyhow!("bad picture"))?;
    std::fs::write(&path, pixmap.encode_png()?)?;
    Ok(path)
}

fn update(s: &mut Shot, message: Message) -> Task<Message> {
    match message {
        Message::SetMode(mode) => {
            s.mode = mode;
            s.drag_from = None;
        }
        Message::FullScreen => {
            let (w, h) = s.screen;
            return s.take(
                Area {
                    x: 0.0,
                    y: 0.0,
                    w,
                    h,
                },
                "full screen",
            );
        }
        Message::Moved(p) => s.pointer = p,
        Message::Press => match s.mode {
            Mode::Area => s.drag_from = Some(s.pointer),
            Mode::Window => {
                if let Some(window) = s.picked() {
                    return s.take(window, "window");
                }
            }
        },
        Message::Release => {
            if s.mode == Mode::Area {
                let picked = s.picked();
                s.drag_from = None;
                if let Some(area) = picked.filter(|a| a.w >= MIN_DRAG && a.h >= MIN_DRAG) {
                    return s.take(area, "area");
                }
            }
        }
        Message::Opened(size) => {
            // The first size can be 0 before the screen is known.
            if size.width > 100.0 && size.height > 100.0 {
                s.screen = (size.width, size.height);
            }
        }
        Message::Cancel => std::process::exit(1),
        Message::Done => return iced::exit(),
        Message::Nothing => {}
        _ => {}
    }
    Task::none()
}

/// A see-through dark rectangle.
fn shade<'a>(w: f32, h: f32) -> Element<'a, Message> {
    container(Space::new())
        .width(w.max(0.0))
        .height(h.max(0.0))
        .style(|_: &Theme| container::Style {
            background: Some(Background::Color(Color {
                a: DIM,
                ..Color::BLACK
            })),
            ..container::Style::default()
        })
        .into()
}

fn view(s: &Shot) -> Element<'_, Message> {
    let look = s.look;
    let (sw, sh) = s.screen;
    let mut layers = stack![image(s.picture.clone())
        .width(Length::Fill)
        .height(Length::Fill)
        .content_fit(iced::ContentFit::Fill)];

    // Dim everything but what would be taken.
    match s.picked() {
        Some(a) => {
            layers = layers
                .push(pin(shade(sw, a.y)).position(Point::ORIGIN))
                .push(pin(shade(sw, sh - a.y - a.h)).position(Point::new(0.0, a.y + a.h)))
                .push(pin(shade(a.x, a.h)).position(Point::new(0.0, a.y)))
                .push(pin(shade(sw - a.x - a.w, a.h)).position(Point::new(a.x + a.w, a.y)))
                .push(
                    pin(container(Space::new())
                        .width(a.w + 2.0)
                        .height(a.h + 2.0)
                        .style(move |_: &Theme| container::Style {
                            border: Border {
                                color: look.accent,
                                width: 2.0,
                                radius: 0.0.into(),
                            },
                            ..container::Style::default()
                        }))
                    .position(Point::new(a.x - 1.0, a.y - 1.0)),
                );
        }
        None => layers = layers.push(shade(sw, sh)),
    }

    // Presses anywhere outside the toolbar pick an area or a window.
    layers = layers.push(Element::new(Catcher {
        interaction: if s.mode == Mode::Area {
            iced::mouse::Interaction::Crosshair
        } else {
            iced::mouse::Interaction::Pointer
        },
    }));

    // The toolbar, near the bottom of the screen.
    let tool = |label: &'static str, on: bool, press: Message| {
        button(text(label).size(13))
            .padding(iced::Padding::from([7, 14]))
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: if on {
                        Some(Background::Color(look.accent))
                    } else if hover {
                        Some(Background::Color(Color {
                            a: 0.08,
                            ..look.white
                        }))
                    } else {
                        None
                    },
                    text_color: if on { look.dark } else { look.text },
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .on_press(press)
    };
    let close = button(text("\u{2715}").size(13))
        .padding(iced::Padding::from([7, 10]))
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(Background::Color(Color {
                    a: 0.08,
                    ..look.white
                })),
            text_color: look.text_2,
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press(Message::Cancel);
    let divider = container(Space::new())
        .width(1)
        .height(18)
        .style(look.divider());
    let bar = container(
        row![
            tool("Area", s.mode == Mode::Area, Message::SetMode(Mode::Area)),
            tool(
                "Window",
                s.mode == Mode::Window,
                Message::SetMode(Mode::Window)
            ),
            tool("Full screen", false, Message::FullScreen),
            divider,
            close,
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .padding(5)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface)),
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
    });
    // Hidden while dragging, so it never covers what you are picking.
    if s.drag_from.is_none() {
        layers = layers.push(
            container(mouse_area(bar).on_press(Message::Nothing))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::End)
                .padding(iced::Padding::ZERO.bottom(40)),
        );
    }
    layers.into()
}

/// The layer that picks: reads each mouse event in order, with the
/// position the event itself carries. (When the computer is busy, several
/// events arrive together, and the pointer position iced's own widgets see
/// is only the last one, so a drag would start in the wrong place.)
struct Catcher {
    interaction: iced::mouse::Interaction,
}

impl<Theme, Renderer: iced::advanced::Renderer> iced::advanced::Widget<Message, Theme, Renderer>
    for Catcher
{
    fn size(&self) -> iced::Size<Length> {
        iced::Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut iced::advanced::widget::Tree,
        _renderer: &Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        iced::advanced::layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &iced::advanced::widget::Tree,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &iced::advanced::renderer::Style,
        _layout: iced::advanced::Layout<'_>,
        _cursor: iced::mouse::Cursor,
        _viewport: &iced::Rectangle,
    ) {
    }

    fn update(
        &mut self,
        _tree: &mut iced::advanced::widget::Tree,
        event: &iced::Event,
        _layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
        _viewport: &iced::Rectangle,
    ) {
        use iced::mouse::{Button, Event as Mouse};
        match event {
            iced::Event::Mouse(Mouse::CursorMoved { position }) => {
                shell.publish(Message::Moved(*position));
            }
            // Coming in is not a move; the position is known all the same.
            iced::Event::Mouse(Mouse::CursorEntered) => {
                if let Some(position) = cursor.position() {
                    shell.publish(Message::Moved(position));
                }
            }
            iced::Event::Mouse(Mouse::ButtonPressed(Button::Left)) => {
                shell.publish(Message::Press);
                shell.capture_event();
            }
            iced::Event::Mouse(Mouse::ButtonReleased(Button::Left)) => {
                shell.publish(Message::Release);
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        _viewport: &iced::Rectangle,
        _renderer: &Renderer,
    ) -> iced::mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            self.interaction
        } else {
            iced::mouse::Interaction::None
        }
    }
}

fn subscription(_: &Shot) -> Subscription<Message> {
    iced::event::listen_with(|event, _status, _window| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(Message::Cancel),
        iced::Event::Window(iced::window::Event::Opened { size, .. })
        | iced::Event::Window(iced::window::Event::Resized(size)) => Some(Message::Opened(size)),
        _ => None,
    })
}

/// `after_menu`: started from the desktop menu, which needs a moment to
/// disappear before the screen is frozen.
pub fn run(after_menu: bool) -> anyhow::Result<()> {
    if after_menu {
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let frozen = runtime.block_on(capture())?;
    drop(runtime);
    let look = Look::load();
    // Until the window knows its size: the picture's size in points.
    let screen = (
        (f64::from(frozen.width) / frozen.scale) as f32,
        (f64::from(frozen.height) / frozen.scale) as f32,
    );
    let picture = image::Handle::from_rgba(frozen.width, frozen.height, frozen.pixels.clone());
    // Handed to the window once (the set-up function may only borrow).
    let parts = std::sync::Mutex::new(Some((frozen, picture)));
    iced_layershell::application(
        move || {
            let (frozen, picture) =
                parts
                    .lock()
                    .ok()
                    .and_then(|mut p| p.take())
                    .unwrap_or_else(|| {
                        (
                            Frozen {
                                pixels: Vec::new(),
                                width: 0,
                                height: 0,
                                scale: 1.0,
                                windows: Vec::new(),
                            },
                            image::Handle::from_rgba(1, 1, vec![0; 4]),
                        )
                    });
            (
                Shot {
                    look,
                    frozen,
                    picture,
                    mode: Mode::Area,
                    screen,
                    pointer: Point::ORIGIN,
                    drag_from: None,
                },
                Task::none(),
            )
        },
        || "meridian-screenshot".to_owned(),
        update,
        view,
    )
    .style(|_: &Shot, _: &Theme| iced::theme::Style {
        background_color: Color::BLACK,
        text_color: Color::WHITE,
    })
    .theme(|_: &Shot| Theme::Dark)
    .subscription(subscription)
    .settings(crate::panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("screenshot: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_makes_an_area_in_any_direction() {
        let a = Area::between(
            Point::new(100.0, 80.0),
            Point::new(40.0, 200.0),
            1280.0,
            800.0,
        );
        assert_eq!(
            a,
            Area {
                x: 40.0,
                y: 80.0,
                w: 60.0,
                h: 120.0
            }
        );
        // Dragging past the edge stops at the edge.
        let b = Area::between(
            Point::new(1200.0, 700.0),
            Point::new(1500.0, 900.0),
            1280.0,
            800.0,
        );
        assert_eq!((b.w, b.h), (80.0, 100.0));
    }

    #[test]
    fn areas_become_pixels_on_scaled_screens() {
        let a = Area {
            x: 10.0,
            y: 20.0,
            w: 100.0,
            h: 50.0,
        };
        assert_eq!(a.to_pixels(1.0, 1280, 800), Some((10, 20, 100, 50)));
        assert_eq!(a.to_pixels(2.0, 2560, 1600), Some((20, 40, 200, 100)));
        // Kept inside the picture; nothing left means nothing to take.
        let edge = Area {
            x: 1270.0,
            y: 0.0,
            w: 50.0,
            h: 10.0,
        };
        assert_eq!(edge.to_pixels(1.0, 1280, 800), Some((1270, 0, 10, 10)));
        let outside = Area { x: 2000.0, ..edge };
        assert_eq!(outside.to_pixels(1.0, 1280, 800), None);
    }

    #[test]
    fn the_front_window_is_picked() {
        let back = Area {
            x: 0.0,
            y: 0.0,
            w: 500.0,
            h: 500.0,
        };
        let front = Area {
            x: 100.0,
            y: 100.0,
            w: 100.0,
            h: 100.0,
        };
        let windows = [front, back];
        assert_eq!(window_at(Point::new(150.0, 150.0), &windows), Some(front));
        assert_eq!(window_at(Point::new(400.0, 400.0), &windows), Some(back));
        assert_eq!(window_at(Point::new(900.0, 400.0), &windows), None);
    }

    #[test]
    fn cropping_keeps_the_right_pixels_and_makes_them_opaque() {
        // A 3×2 picture; each pixel's red value is its number.
        let pixels: Vec<u8> = (0..6u8).flat_map(|n| [n, 0, 0, 7]).collect();
        let part = crop(&pixels, 3, (1, 0, 2, 2));
        let reds: Vec<u8> = part.chunks(4).map(|p| p[0]).collect();
        assert_eq!(reds, [1, 2, 4, 5]);
        assert!(part.chunks(4).all(|p| p[3] == 255));
    }

    #[test]
    fn file_names_use_the_local_time() {
        // 2026-11-19 13:05:33 UTC, an hour ahead in Paris.
        let secs = 1_795_093_533;
        assert_eq!(file_name(secs, 3600), "Screenshot 2026-11-19 14.05.33.png");
        assert_eq!(file_name(secs, 0), "Screenshot 2026-11-19 13.05.33.png");
    }

    #[test]
    fn the_downloads_folder_follows_the_standard_file() {
        let home = Path::new("/home/a");
        let fr = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Bureau\"\nXDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\n";
        assert_eq!(downloads_dir(home, fr), home.join("Téléchargements"));
        assert_eq!(downloads_dir(home, ""), home.join("Downloads"));
        assert_eq!(
            downloads_dir(home, "XDG_DOWNLOAD_DIR=\"$HOME/\""),
            home.join("Downloads")
        );
        assert_eq!(
            downloads_dir(home, "XDG_DOWNLOAD_DIR=\"/data/dl\""),
            PathBuf::from("/data/dl")
        );
    }

    #[test]
    fn names_already_taken_get_a_number() {
        let dir = Path::new("/d");
        let name = "Screenshot 2026-11-19 14.05.33.png";
        assert_eq!(unique_path(dir, name, |_| false), dir.join(name));
        let taken = [
            dir.join(name),
            dir.join("Screenshot 2026-11-19 14.05.33 (2).png"),
        ];
        assert_eq!(
            unique_path(dir, name, |p| taken.iter().any(|t| t == p)),
            dir.join("Screenshot 2026-11-19 14.05.33 (3).png")
        );
    }
}
