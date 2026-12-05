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

use iced::widget::{container, mouse_area, pin, stack, text, Space};
use iced::{Border, Color, Element, Length, Point, Size, Subscription, Task, Theme};
use iced_layershell::to_layer_message;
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
const CORNER: f32 = 18.0;

struct PanelState {
    look: Look,
    chat: Chat,
    click_x: f32,
    screen: Size,
    size: Size,
    /// The panel's right edge, kept while resizing from the left.
    right: Option<f32>,
    resizing: bool,
    /// Where the pointer is (the corner is found from this, not from what
    /// the toolkit thinks is under the pointer, so a press on it always
    /// counts). None until the pointer first moves over the panel: the
    /// toolkit isn't told where it is when the panel opens.
    pointer: Option<Point>,
    /// The last press on the corner (two quickly: a double-click).
    last_corner_press: Option<std::time::Instant>,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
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
        self.look.bar_bottom + panel::GAP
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
    fn on_corner(&self, at: Option<Point>) -> bool {
        let Some(at) = at else { return false };
        let left = self.left();
        let bottom = self.top() + self.size.height;
        at.x >= left - 2.0
            && at.x <= left + CORNER + 6.0
            && at.y >= bottom - CORNER - 8.0
            && at.y <= bottom + 2.0
    }

    fn left(&self) -> f32 {
        match self.right {
            Some(r) => (r - self.size.width).max(panel::EDGE),
            None => self.place_left(),
        }
    }

    /// Under the Messages icon; from the keyboard (no click), at the right.
    fn place_left(&self) -> f32 {
        if self.click_x > 0.0 {
            panel::left(self.click_x, self.size.width, self.screen.width)
        } else {
            (self.screen.width - self.size.width - panel::EDGE).max(panel::EDGE)
        }
    }
}

fn update(p: &mut PanelState, message: Message) -> Task<Message> {
    match message {
        Message::Chat(m) => {
            let (task, outcome) = p.chat.update(m);
            if outcome == Some(Outcome::Expand) {
                // The window takes over; this panel closes.
                let _ = std::process::Command::new("meridian-messages")
                    .arg(&p.chat.selected)
                    .spawn();
                return iced::exit();
            }
            return task.map(Message::Chat);
        }
        Message::Resized(size) if size.width > 100.0 => {
            p.screen = size;
            p.size = fit(p.size, p.room());
            p.right = Some(p.place_left() + p.size.width);
            p.chat.width = p.size.width;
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
            return iced::exit()
        }
        Message::Close => return iced::exit(),
        _ => {}
    }
    Task::none()
}

/// The corner's grip: three short diagonal lines, at the bottom left.
fn corner<'a>(look: Look) -> Element<'a, Message> {
    let grip = container(text("\u{25E3}").size(12).color(look.text_2))
        .width(CORNER)
        .height(CORNER)
        .center_x(CORNER)
        .center_y(CORNER);
    // Presses on it are recognised from the pointer's position (update).
    mouse_area(grip)
        .interaction(iced::mouse::Interaction::ResizingDiagonallyDown)
        .into()
}

fn view(p: &PanelState) -> Element<'_, Message> {
    let look = p.look;
    let content = p.chat.view().map(Message::Chat);
    // The border is drawn last, over the sidebar and the conversation, so
    // it shows all the way round (your request).
    let border =
        container(Space::new().width(Length::Fill).height(Length::Fill)).style(move |_: &Theme| {
            container::Style {
                border: Border {
                    color: meridian_shell::style::strong_line(look),
                    width: 1.5,
                    radius: look.radius.into(),
                },
                ..container::Style::default()
            }
        });
    let framed = container(stack![
        content,
        pin(corner(look)).position(Point::new(0.0, p.size.height - CORNER - 2.0)),
        border,
    ])
    .width(p.size.width)
    .height(p.size.height)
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

fn subscription(_: &PanelState) -> Subscription<Message> {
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
        iced::time::every(std::time::Duration::from_secs(1))
            .map(|_| Message::Chat(chat::Msg::Tick)),
    ])
}

fn pid_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(|d| PathBuf::from(d).join("meridian-messages-panel.pid"))
}

/// Closes a Messages panel that is already open (Ctrl+Alt+M again, or the
/// icon clicked again). True if there was one.
fn close_open_one() -> bool {
    let Some(file) = pid_file() else { return false };
    let Some(pid) = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| t.trim().parse::<u32>().ok())
    else {
        return false;
    };
    if pid == std::process::id() {
        return false;
    }
    // Only if that process really is a Messages panel (ids are reused).
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let words: Vec<&[u8]> = cmdline.split(|b| *b == 0).collect();
    let is_panel = words
        .first()
        .is_some_and(|w| w.ends_with(b"meridian-shell"))
        && words.get(1) == Some(&&b"panel"[..])
        && words.get(2) == Some(&&b"messages"[..]);
    if !is_panel {
        return false;
    }
    let _ = std::fs::remove_file(&file);
    std::process::Command::new("kill")
        .arg(pid.to_string())
        .status()
        .is_ok_and(|s| s.success())
}

/// `click_x` is where the icon was clicked; 0 or less from the keyboard.
pub fn run(click_x: f32, conversation: Option<String>) -> anyhow::Result<()> {
    // Messaging turned off in Appearance Studio (D67): nothing opens.
    if !meridian_config::appearance::Appearance::load(true).messages {
        return Ok(());
    }
    if close_open_one() {
        return Ok(());
    }
    if let Some(file) = pid_file() {
        let _ = std::fs::write(file, std::process::id().to_string());
    }
    let look = Look::load();
    let rtl = meridian_shell::style::is_rtl();
    let size = load_size();
    let result = iced_layershell::application(
        move || {
            let mut chat = Chat::new(look, rtl, Mode::Compact, conversation.clone());
            chat.width = size.width;
            (
                PanelState {
                    look,
                    chat,
                    click_x,
                    screen: Size::new(1280.0, 800.0),
                    size,
                    right: None,
                    resizing: false,
                    pointer: None,
                    last_corner_press: None,
                },
                iced::widget::operation::focus(chat::COMPOSER),
            )
        },
        || "meridian-messages-panel".to_owned(),
        update,
        view,
    )
    .style(|_: &PanelState, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &PanelState| Theme::Dark)
    .subscription(subscription)
    .settings(panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("messages panel: {e}"));
    if let Some(file) = pid_file() {
        let _ = std::fs::remove_file(file);
    }
    result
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
