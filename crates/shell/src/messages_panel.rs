//! The Messages drop-down panel (blueprint section 5, Milestone 12 part 2):
//! opened from the Messages icon on the top bar or with Ctrl+Alt+M.
//! Channels and Direct messages only (announcements never interrupt here),
//! with Expand to open the larger window.
//!
//! **A resize corner at the bottom left:** drag it to resize the panel (its
//! right edge stays put), double-click it to switch between compact and
//! large. The size is remembered. The corner sits above everything else, so
//! nothing can hide it, and the conversation never cuts text off (it
//! wraps; the panel has a minimum size).

use std::path::PathBuf;

use iced::widget::{container, image, mouse_area, pin, stack, Space};
use iced::{Border, Color, Element, Length, Point, Size, Subscription, Task, Theme};
use serde::{Deserialize, Serialize};

use crate::panel;
use meridian_shell::chat::{self, Chat, Mode, Outcome};
use meridian_shell::style::Look;

/// Compact and large sizes (double-click the corner to switch).
pub const COMPACT: Size = Size {
    width: 640.0,
    height: 460.0,
};
pub const LARGE: Size = Size {
    width: 900.0,
    height: 640.0,
};
/// Never smaller than this: text would be cut off (window-sizes.md).
pub const MIN: Size = Size {
    width: 560.0,
    height: 360.0,
};
/// Narrower width when no contacts or conversations exist yet (still keeps
/// the two-column layout, since NARROW is 560).
const EMPTY_W: f32 = 560.0;
const CORNER: f32 = 18.0;

pub(crate) struct PanelState {
    look: Look,
    chat: Chat,
    click_x: f32,
    screen: Size,
    size: Size,
    /// The panel's right edge, kept while resizing from the left.
    right: Option<f32>,
    resizing: bool,
    /// Whether the panel grows automatically with the conversation/message count.
    auto_height: bool,
    /// Where the pointer is (the corner is found from this, not from what
    /// the toolkit thinks is under the pointer, so a press on it always
    /// counts). None until the pointer first moves over the panel: the
    /// toolkit isn't told where it is when the panel opens.
    pointer: Option<Point>,
    /// The last press on the corner (two quickly: a double-click).
    last_corner_press: Option<std::time::Instant>,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Chat(chat::Msg),
    Resized(Size),
    Pointer(Point),
    /// The left mouse button went down (anywhere).
    Pressed,
    EndResize,
    /// A click outside the panel.
    Outside,
    Close,
    Nothing,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    width: f32,
    height: f32,
}

fn size_file() -> Option<PathBuf> {
    meridian_shell::nexus::drives::config_dir().map(|d| d.join("messages-panel.json"))
}

fn load_size() -> Size {
    size_file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<Saved>(&t).ok())
        .map_or(COMPACT, |s| Size::new(s.width, s.height))
}

fn save_size(size: Size) {
    if let Some(f) = size_file() {
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(t) = serde_json::to_string(&Saved {
            width: size.width,
            height: size.height,
        }) {
            let _ = std::fs::write(f, t);
        }
    }
}

/// The panel's size kept between the minimum and what fits on screen.
pub fn fit(size: Size, room: Size) -> Size {
    let max_w = room.width.max(MIN.width);
    let max_h = room.height.max(MIN.height);
    Size::new(
        size.width.clamp(MIN.width, max_w),
        size.height.clamp(MIN.height, max_h),
    )
}

impl PanelState {
    fn top(&self) -> f32 {
        panel::top(self.look)
    }

    /// Room below the bar, inside the screen's edges.
    fn room(&self) -> Size {
        Size::new(
            self.screen.width - 2.0 * panel::EDGE,
            self.screen.height - self.top() - panel::EDGE,
        )
    }

    /// The resize corner's area on screen (a little larger than its
    /// picture, so it is easy to catch).
    fn effective_size(&self) -> Size {
        if self.auto_height && !self.resizing {
            let room = self.room();
            let w = if self.chat.is_empty() {
                EMPTY_W.min(room.width.max(MIN.width))
            } else {
                self.size.width
            };
            let max_h = room.height.max(MIN.height);
            let h = self.chat.preferred_height().min(max_h);
            Size::new(w, h)
        } else {
            self.size
        }
    }

    fn on_corner(&self, at: Option<Point>) -> bool {
        let Some(at) = at else { return false };
        let left = self.left();
        let bottom = self.top() + self.effective_size().height;
        at.x >= left - 2.0
            && at.x <= left + CORNER + 6.0
            && at.y >= bottom - CORNER - 8.0
            && at.y <= bottom + 2.0
    }

    fn left(&self) -> f32 {
        let w = self.effective_size().width;
        match self.right {
            Some(r) => (r - w).max(panel::EDGE),
            None => self.place_left_for(w),
        }
    }

    /// Under the Messages icon; from the keyboard (no click), at the right.
    fn place_left(&self) -> f32 {
        self.place_left_for(self.size.width)
    }

    fn place_left_for(&self, w: f32) -> f32 {
        if self.click_x > 0.0 {
            panel::left(self.click_x, w, self.screen.width)
        } else {
            (self.screen.width - w - panel::EDGE).max(panel::EDGE)
        }
    }
}

pub(crate) fn update(p: &mut PanelState, message: Message) -> Task<Message> {
    match message {
        Message::Chat(m) => {
            let (task, outcome) = p.chat.update(m);
            if outcome == Some(Outcome::Expand) {
                // The window takes over; this panel closes.
                let _ = std::process::Command::new("meridian-messages")
                    .arg(&p.chat.selected)
                    .spawn();
                return Task::done(Message::Close);
            }
            return task.map(Message::Chat);
        }
        Message::Resized(size) if size.width > 100.0 => {
            p.screen = size;
            p.size = fit(p.size, p.room());
            p.right = Some(p.place_left() + p.size.width);
            p.chat.width = p.effective_size().width;
        }
        Message::Pointer(at) => {
            p.pointer = Some(at);
            if p.resizing {
                let right = p.right.unwrap_or(p.left() + p.size.width);
                let wanted = Size::new(right - at.x, at.y - p.top());
                p.size = fit(wanted, Size::new(right - panel::EDGE, p.room().height));
                p.chat.width = p.size.width;
            }
        }
        Message::Pressed if p.on_corner(p.pointer) => {
            let now = std::time::Instant::now();
            let double = p
                .last_corner_press
                .is_some_and(|t| now.duration_since(t) < std::time::Duration::from_millis(400));
            if double {
                // Double-click: compact or large.
                p.last_corner_press = None;
                p.resizing = false;
                let large = p.size.width >= (COMPACT.width + LARGE.width) / 2.0;
                let right = p.right.unwrap_or(p.left() + p.size.width);
                p.size = fit(
                    if large { COMPACT } else { LARGE },
                    Size::new(right - panel::EDGE, p.room().height),
                );
                p.chat.width = p.size.width;
                save_size(p.size);
            } else {
                p.last_corner_press = Some(now);
                p.size = p.effective_size();
                p.auto_height = false;
                p.resizing = true;
            }
        }
        Message::EndResize => {
            if p.resizing {
                p.resizing = false;
                save_size(p.size);
            }
        }
        // A click outside closes the panel, but never one on the corner,
        // nor one before the panel has seen where the pointer is.
        Message::Outside if p.pointer.is_some() && !p.resizing && !p.on_corner(p.pointer) => {
            return Task::done(Message::Close);
        }
        _ => {}
    }
    Task::none()
}

/// Draws three crisp anti-aliased diagonal grip lines with `tiny-skia`
/// (replaces the generic Unicode triangle character without needing `canvas`).
fn grip_handle(color: Color) -> image::Handle {
    let size = CORNER as u32;
    let Some(mut pixmap) = tiny_skia::Pixmap::new(size, size) else {
        return image::Handle::from_rgba(1, 1, vec![0, 0, 0, 0]);
    };
    let mut pb = tiny_skia::PathBuilder::new();
    let h = size as f32;
    for off in [3.0_f32, 7.0, 11.0] {
        pb.move_to(3.0, h - 3.0 - off);
        pb.line_to(3.0 + off, h - 3.0);
    }
    if let Some(path) = pb.finish() {
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(
            (color.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (color.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (color.b.clamp(0.0, 1.0) * 255.0).round() as u8,
            (color.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        );
        paint.anti_alias = true;
        let stroke = tiny_skia::Stroke {
            width: 1.4,
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        };
        pixmap.stroke_path(
            &path,
            &paint,
            &stroke,
            tiny_skia::Transform::identity(),
            None,
        );
    }
    image::Handle::from_rgba(size, size, pixmap.take())
}

/// The corner's grip: three crisp diagonal lines, at the bottom left.
fn corner<'a>(look: Look, resizing: bool) -> Element<'a, Message> {
    let color = if resizing {
        look.accent
    } else {
        Color {
            a: 0.55,
            ..look.text_2
        }
    };
    let grip = image(grip_handle(color)).width(CORNER).height(CORNER);
    // Presses on it are recognised from the pointer's position (update).
    mouse_area(grip)
        .interaction(iced::mouse::Interaction::ResizingDiagonallyDown)
        .into()
}

pub(crate) fn view(p: &PanelState) -> Element<'_, Message> {
    let look = p.look;
    let content = p.chat.view().map(Message::Chat);
    // The border is drawn last, over the sidebar and the conversation, so
    // it shows all the way round (crisp 1.0px on modern themes, 1.5px on
    // sharp stationery/retro themes).
    let border_w = if look.radius <= 3.0 { 1.5 } else { 1.0 };
    let border =
        container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_: &Theme| {
            container::Style {
                border: Border {
                    color: meridian_shell::style::strong_line(look),
                    width: border_w,
                    radius: look.radius.into(),
                },
                ..container::Style::default()
            }
        });
    let top_glow = container(look.glow_edge()).padding([0.0, look.radius]);
    let cur_size = p.effective_size();
    let framed = container(stack![
        content,
        pin(top_glow).position(Point::new(0.0, 0.0)),
        pin(corner(look, p.resizing)).position(Point::new(2.0, cur_size.height - CORNER - 2.0)),
        border,
    ])
    .width(cur_size.width)
    .height(cur_size.height)
    .clip(true)
    .style(move |_: &Theme| container::Style {
        background: Some(look.depth()),
        border: Border {
            radius: look.radius.into(),
            ..Border::default()
        },
        text_color: Some(look.text),
        ..container::Style::default()
    });
    let background = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Message::Outside);
    stack![
        background,
        pin(mouse_area(framed).on_press(Message::Nothing)).position(Point::new(p.left(), p.top()))
    ]
    .into()
}

pub(crate) fn subscription(w: &PanelState) -> Subscription<Message> {
    // The pointer is followed whatever it is over (while resizing, it
    // leaves the corner at once), so these come straight from the window.
    let events = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(Message::Close),
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab),
            modifiers,
            ..
        }) => Some(Message::Chat(chat::Msg::NextField(modifiers.shift()))),
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Message::Pointer(position))
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => {
            Some(Message::Pressed)
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
            Some(Message::EndResize)
        }
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(Message::Resized(size)),
        _ => None,
    });
    Subscription::batch([
        events,
        w.chat.news().map(Message::Chat),
    ])
}

/// The panel's layer name (the compositor animates it by this name).
pub(crate) const NAMESPACE: &str = "meridian-messages-panel";

/// Opens the panel: under `click_x`, or at the right from the keyboard
/// (0 or less); on `conversation` if given.
pub(crate) fn open(click_x: f32, conversation: Option<String>) -> PanelState {
    let look = Look::load();
    let rtl = meridian_shell::style::is_rtl();
    let size = load_size();
    let mut chat = Chat::new(look, rtl, Mode::Compact, conversation);
    if chat.is_empty() {
        chat.width = EMPTY_W;
    } else {
        chat.width = size.width;
    }
    PanelState {
        look,
        chat,
        click_x,
        screen: Size::new(1280.0, 800.0),
        size,
        right: None,
        resizing: false,
        auto_height: true,
        pointer: None,
        last_corner_press: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_never_gets_too_small_or_leaves_the_screen() {
        let room = Size::new(1264.0, 750.0);
        assert_eq!(fit(Size::new(100.0, 100.0), room), MIN);
        assert_eq!(fit(Size::new(5000.0, 5000.0), room), room);
        assert_eq!(fit(COMPACT, room), COMPACT);
        // A tiny screen still keeps the minimum (text is never cut off).
        assert_eq!(fit(COMPACT, Size::new(400.0, 300.0)), MIN);
    }
}
