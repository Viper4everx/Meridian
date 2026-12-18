//! Window frames ("decorations"): measurements and hit-testing.
//!
//! Meridian draws the title bar and border of every window itself, so all
//! windows look the same (blueprint section 3, "Windows"). This file holds the
//! measurements and answers "which part of the frame is the pointer on?".
//! Drawing happens in `render.rs` and `title.rs`.

use meridian_config::appearance::TitlePos;
use meridian_wm::{Edges, Point, Rect};

/// Height of the title bar: 28 points (D94, your choice; it was 36).
pub const TITLE_H: i32 = 28;
/// The thin border around every window (blueprint: 1 px).
pub const BORDER: i32 = 1;
/// How far outside the border the pointer can grab an edge to resize.
pub const RESIZE_MARGIN: i32 = 6;
/// Corner areas that resize in two directions at once.
pub const CORNER: i32 = 14;
/// Room around a frame for its shadow and focus ring.
pub const SHADOW: i32 = 24;
/// Width of each title bar button (minimize, maximize, close), and the
/// room between the last one and the window's edge: spread out as in your
/// theme pictures (D95).
pub const BUTTON_W: i32 = 28;
pub const BUTTON_END: i32 = 0;

/// The minimize button was hidden until the floating window switcher
/// existed (Milestone 7), which brings minimized windows back.
pub const MINIMIZE_BUTTON: bool = true;

/// The expanded Messages window's app id (Milestone 12, D40): its title
/// bar has only a minimize button, it is never in the window switcher, and
/// minimizing it closes it and opens the Messages drop-down instead.
pub const MESSAGES_APP: &str = "meridian-messages";

/// Whether a window is the expanded Messages window.
pub fn is_messages(app: &str) -> bool {
    app == MESSAGES_APP
}

/// How many buttons the title bar shows.
pub const fn button_count() -> i32 {
    if MINIMIZE_BUTTON {
        3
    } else {
        2
    }
}

/// The buttons on the right of the title bar, from right to left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    Close,
    Maximize,
    Minimize,
    /// Send to desktop, in the middle of the title bar (blueprint 4.5).
    SendTo,
}

/// What part of a window the pointer is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The app's own area: events go to the app.
    Client,
    /// The title bar, outside the buttons: drag to move, double-click to
    /// maximize.
    TitleBar,
    Button(Button),
    /// The border or just outside it: drag to resize these edges.
    Resize(Edges),
}

/// How a window is framed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameStyle {
    /// Meridian draws the title bar (true for apps that agree to it).
    pub title_bar: bool,
    /// Maximized windows have no border, no outline and square corners.
    pub maximized: bool,
    /// Right-to-left languages: buttons on the left, title on the right
    /// (blueprint section 10: every layout mirrors).
    pub rtl: bool,
    /// Show the Send to desktop button in the middle of the title bar
    /// (only when there is more than one desktop).
    pub send_to: bool,
    /// Only a minimize button (the expanded Messages window, D40).
    pub minimize_only: bool,
    /// How far the buttons (and the title) sit in from the ends of the
    /// title bar, so the theme's cut or very round corners don't clip
    /// them (D88, your request).
    pub button_inset: i32,
    /// User-chosen title bar height, button side, Send-to-desktop & title placement.
    pub layout: WindowLayout,
}

/// User-customizable title bar layout from Appearance Studio → Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowLayout {
    pub title_h: i32,
    pub buttons_left: bool,
    pub send_to_pos: TitlePos,
    pub title_pos: TitlePos,
}

impl WindowLayout {
    pub const DEFAULT: Self = Self {
        title_h: TITLE_H,
        buttons_left: false,
        send_to_pos: TitlePos::Center,
        title_pos: TitlePos::Left,
    };

    pub fn from_appearance(a: &meridian_config::appearance::Appearance) -> Self {
        Self {
            title_h: a.title_bar_height,
            buttons_left: a.window_buttons_left,
            send_to_pos: a.send_to_pos,
            title_pos: a.window_title_pos,
        }
    }
}

impl Default for WindowLayout {
    fn default() -> Self {
        Self::DEFAULT
    }
}

pub fn effective_buttons_left(buttons_left: bool, rtl: bool) -> bool {
    buttons_left ^ rtl
}

pub fn buttons_span(border: i32, inset: i32, minimize_only: bool) -> i32 {
    let count = if minimize_only { 1 } else { button_count() };
    border + inset + BUTTON_END + count * BUTTON_W
}

pub fn send_to_x(
    bar_w: i32,
    border: i32,
    inset: i32,
    minimize_only: bool,
    rtl: bool,
    layout: WindowLayout,
) -> i32 {
    let btns_left = effective_buttons_left(layout.buttons_left, rtl);
    match layout.send_to_pos {
        TitlePos::Center => (bar_w - BUTTON_W) / 2,
        TitlePos::Left => {
            if btns_left {
                buttons_span(border, inset, minimize_only) + 4
            } else {
                border + inset + BUTTON_END
            }
        }
        TitlePos::Right => {
            if !btns_left {
                bar_w - buttons_span(border, inset, minimize_only) - 4 - BUTTON_W
            } else {
                bar_w - border - inset - BUTTON_END - BUTTON_W
            }
        }
    }
}

/// The inset for a theme's corners: the cut size for cut corners, or how
/// much rounder than usual the corners are. None when maximized (square).
pub fn corner_inset(tokens: &meridian_config::Tokens, maximized: bool) -> i32 {
    if maximized {
        return 0;
    }
    let s = &tokens.dark.style;
    match s.corners.as_deref() {
        Some("cut") => s.cut.unwrap_or(0) as i32,
        _ => (tokens.window.radius_px as i32 - 8).max(0),
    }
}

impl FrameStyle {
    pub fn title_h(self) -> i32 {
        if self.title_bar {
            self.layout.title_h
        } else {
            0
        }
    }

    pub fn border(self) -> i32 {
        if self.maximized || !self.title_bar {
            0
        } else {
            BORDER
        }
    }

    /// The app's own area inside a frame.
    pub fn client_rect(self, frame: Rect) -> Rect {
        let b = self.border();
        let t = self.title_h();
        Rect::new(
            frame.x + b,
            frame.y + t,
            (frame.w - 2 * b).max(1),
            (frame.h - t - b).max(1),
        )
    }

    /// The frame around an app area of a given size, the reverse of
    /// [`FrameStyle::client_rect`].
    pub fn frame_size(self, client_w: i32, client_h: i32) -> (i32, i32) {
        let b = self.border();
        (client_w + 2 * b, client_h + self.title_h() + b)
    }
}

/// Which part of the frame `p` is on, if any. `frame` is the window's outer
/// rectangle (title bar included).
pub fn hit_test(frame: Rect, style: FrameStyle, p: Point) -> Option<Hit> {
    let margin = if style.maximized { 0 } else { RESIZE_MARGIN };
    let outer = Rect::new(
        frame.x - margin,
        frame.y - margin,
        frame.w + 2 * margin,
        frame.h + 2 * margin,
    );
    if !outer.contains(p) {
        return None;
    }

    // Resizing first: the outer margin and the border itself.
    if !style.maximized {
        let edges = Edges {
            left: p.x < frame.x + style.border(),
            right: p.x >= frame.right() - style.border(),
            top: p.y < frame.y + style.border(),
            bottom: p.y >= frame.bottom() - style.border(),
        };
        if edges.left || edges.right || edges.top || edges.bottom {
            return Some(Hit::Resize(widen_corners(frame, p, edges)));
        }
    }

    if style.title_bar && p.y < frame.y + style.title_h() {
        if style.send_to {
            let sx = frame.x
                + send_to_x(
                    frame.w,
                    style.border(),
                    style.button_inset,
                    style.minimize_only,
                    style.rtl,
                    style.layout,
                );
            if p.x >= sx && p.x < sx + BUTTON_W {
                return Some(Hit::Button(Button::SendTo));
            }
        }
        // Buttons sit on the chosen side (default right, mirrored for RTL).
        let from_end = if effective_buttons_left(style.layout.buttons_left, style.rtl) {
            p.x - frame.x - style.border() - style.button_inset - BUTTON_END
        } else {
            frame.right() - style.border() - style.button_inset - BUTTON_END - p.x
        };
        if from_end < 0 {
            // In the corner, before the first button.
            return Some(Hit::TitleBar);
        }
        let button = match from_end / BUTTON_W {
            0 if style.minimize_only => Some(Button::Minimize),
            _ if style.minimize_only => None,
            0 => Some(Button::Close),
            1 => Some(Button::Maximize),
            2 if MINIMIZE_BUTTON => Some(Button::Minimize),
            _ => None,
        };
        return Some(button.map_or(Hit::TitleBar, Hit::Button));
    }
    Some(Hit::Client)
}

/// Near a corner, resize both edges even if the pointer is only on one, so
/// corners are easy to grab.
fn widen_corners(frame: Rect, p: Point, mut edges: Edges) -> Edges {
    let near_left = p.x < frame.x + CORNER;
    let near_right = p.x >= frame.right() - CORNER;
    let near_top = p.y < frame.y + CORNER;
    let near_bottom = p.y >= frame.bottom() - CORNER;
    if edges.top || edges.bottom {
        edges.left |= near_left;
        edges.right |= near_right;
    }
    if edges.left || edges.right {
        edges.top |= near_top;
        edges.bottom |= near_bottom;
    }
    edges
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Rect = Rect::new(100, 100, 600, 400);
    const NORMAL: FrameStyle = FrameStyle {
        title_bar: true,
        maximized: false,
        rtl: false,
        send_to: false,
        minimize_only: false,
        button_inset: 0,
        layout: WindowLayout::DEFAULT,
    };

    fn hit(x: i32, y: i32) -> Option<Hit> {
        hit_test(FRAME, NORMAL, Point::new(x, y))
    }

    #[test]
    fn client_area_is_inside_border_and_title_bar() {
        assert_eq!(NORMAL.client_rect(FRAME), Rect::new(101, 128, 598, 371));
        assert_eq!(NORMAL.frame_size(598, 371), (600, 400));
        let max = FrameStyle {
            maximized: true,
            ..NORMAL
        };
        assert_eq!(max.client_rect(FRAME), Rect::new(100, 128, 600, 372));
    }

    #[test]
    fn the_inset_follows_the_theme_corners() {
        let mut tokens = meridian_config::Tokens::built_in();
        tokens.window.radius_px = 6;
        assert_eq!(corner_inset(&tokens, false), 0);
        tokens.window.radius_px = 18;
        assert_eq!(corner_inset(&tokens, false), 10);
        tokens.dark.style.corners = Some("cut".into());
        tokens.dark.style.cut = Some(22);
        assert_eq!(corner_inset(&tokens, false), 22);
        // Maximized windows have square corners.
        assert_eq!(corner_inset(&tokens, true), 0);
    }

    #[test]
    fn buttons_move_in_from_cut_corners() {
        let cut = FrameStyle {
            button_inset: 22,
            ..NORMAL
        };
        // The close button now starts 22 points in from the right edge.
        let right = FRAME.right() - 1;
        assert_eq!(
            hit_test(FRAME, cut, Point::new(right - 10, 110)),
            Some(Hit::TitleBar)
        );
        assert_eq!(
            hit_test(FRAME, cut, Point::new(right - 45, 110)),
            Some(Hit::Button(Button::Close))
        );
        assert_eq!(
            hit_test(FRAME, cut, Point::new(right - 22 - 10 - 28 - 14, 110)),
            Some(Hit::Button(Button::Maximize))
        );
    }

    #[test]
    fn the_messages_window_has_only_a_minimize_button() {
        let style = FrameStyle {
            minimize_only: true,
            send_to: true,
            ..NORMAL
        };
        let at = |x: i32| hit_test(FRAME, style, Point::new(x, 110));
        // Where Close would be: Minimize; further in: just the title bar;
        // Send to desktop in the middle, like every window (your request).
        assert_eq!(at(675), Some(Hit::Button(Button::Minimize)));
        assert_eq!(at(650), Some(Hit::TitleBar));
        assert_eq!(at(610), Some(Hit::TitleBar));
        assert_eq!(at(400), Some(Hit::Button(Button::SendTo)));
        assert!(is_messages("meridian-messages"));
        assert!(!is_messages("meridian-nexus"));
    }

    #[test]
    fn send_to_button_sits_in_the_middle_when_shown() {
        let with = FrameStyle {
            send_to: true,
            ..NORMAL
        };
        let middle = Point::new(FRAME.x + FRAME.w / 2, 110);
        assert_eq!(
            hit_test(FRAME, with, middle),
            Some(Hit::Button(Button::SendTo))
        );
        assert_eq!(hit_test(FRAME, NORMAL, middle), Some(Hit::TitleBar));
        let rtl = FrameStyle { rtl: true, ..with };
        assert_eq!(
            hit_test(FRAME, rtl, middle),
            Some(Hit::Button(Button::SendTo))
        );
        // Below the title bar it is the app's area.
        let below = Point::new(FRAME.x + FRAME.w / 2, 300);
        assert_eq!(hit_test(FRAME, with, below), Some(Hit::Client));
    }

    #[test]
    fn regions() {
        assert_eq!(hit(400, 300), Some(Hit::Client));
        assert_eq!(hit(300, 110), Some(Hit::TitleBar));
        assert_eq!(hit(690, 110), Some(Hit::Button(Button::Close)));
        assert_eq!(hit(675, 110), Some(Hit::Button(Button::Close)));
        assert_eq!(hit(650, 110), Some(Hit::Button(Button::Maximize)));
        let third = if MINIMIZE_BUTTON {
            Hit::Button(Button::Minimize)
        } else {
            Hit::TitleBar
        };
        assert_eq!(hit(620, 110), Some(third));
        assert_eq!(hit(570, 110), Some(Hit::TitleBar));
        assert_eq!(hit(50, 50), None);
        assert_eq!(hit(706, 300), None);
    }

    #[test]
    fn edges_and_corners_resize() {
        let right = Edges {
            right: true,
            ..Edges::default()
        };
        assert_eq!(hit(703, 300), Some(Hit::Resize(right)));
        assert_eq!(hit(699, 300), Some(Hit::Resize(right)));
        let bottom_right = Edges {
            right: true,
            bottom: true,
            ..Edges::default()
        };
        // On the right edge but near the bottom corner: both.
        assert_eq!(hit(703, 495), Some(Hit::Resize(bottom_right)));
        let top_left = Edges {
            left: true,
            top: true,
            ..Edges::default()
        };
        assert_eq!(hit(96, 96), Some(Hit::Resize(top_left)));
    }

    #[test]
    fn maximized_windows_cannot_be_resized_by_their_edge() {
        let max = FrameStyle {
            maximized: true,
            ..NORMAL
        };
        assert_eq!(
            hit_test(FRAME, max, Point::new(100, 300)),
            Some(Hit::Client)
        );
        assert_eq!(hit_test(FRAME, max, Point::new(97, 300)), None);
        assert_eq!(
            hit_test(FRAME, max, Point::new(300, 101)),
            Some(Hit::TitleBar)
        );
    }

    #[test]
    fn right_to_left_mirrors_the_buttons() {
        let rtl = FrameStyle {
            rtl: true,
            send_to: false,
            ..NORMAL
        };
        let at = |x| hit_test(FRAME, rtl, Point::new(x, 110));
        assert_eq!(at(125), Some(Hit::Button(Button::Close)));
        assert_eq!(at(150), Some(Hit::Button(Button::Maximize)));
        let third = if MINIMIZE_BUTTON {
            Hit::Button(Button::Minimize)
        } else {
            Hit::TitleBar
        };
        assert_eq!(at(180), Some(third));
        assert_eq!(at(230), Some(Hit::TitleBar));
        assert_eq!(at(690), Some(Hit::TitleBar));
    }

    #[test]
    fn apps_drawing_their_own_title_bar() {
        let csd = FrameStyle {
            title_bar: false,
            ..NORMAL
        };
        assert_eq!(csd.client_rect(FRAME), FRAME);
        assert_eq!(
            hit_test(FRAME, csd, Point::new(300, 105)),
            Some(Hit::Client)
        );
        // They can still be resized from just outside their edge.
        assert!(matches!(
            hit_test(FRAME, csd, Point::new(97, 300)),
            Some(Hit::Resize(_))
        ));
    }
}
