//! The theme's canvas pattern (D88): dots, a grid, notebook lines,
//! scanlines or radar rings, drawn faintly behind a window's content.
//!
//! Each mark is a small filled rectangle (a dot is a rectangle with round
//! corners), so no drawing library is needed. Put it under the content with
//! `stack![pattern(look), content]`.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Tree};
use iced::advanced::{renderer, Widget};
use iced::{mouse, Border, Color, Element, Length, Rectangle, Size};

use crate::style::{Look, Pattern};

/// The most marks drawn: keeps a huge window from slowing drawing down.
const MAX_MARKS: usize = 6000;

pub struct Backdrop {
    kind: Pattern,
    color: Color,
    size: f32,
}

/// The look's pattern, filling the space it is given.
pub fn pattern(look: Look) -> Backdrop {
    Backdrop {
        kind: look.pattern,
        color: look.pattern_color,
        size: look.pattern_size,
    }
}

/// The rectangles (and their corner radius) that make up `kind` in
/// `area`, `size` apart. Kept apart from drawing so it can be tested.
pub fn marks(kind: Pattern, area: Rectangle, size: f32) -> Vec<(Rectangle, f32)> {
    let mut out = Vec::new();
    let size = size.max(2.0);
    let (x0, y0, w, h) = (area.x, area.y, area.width, area.height);
    let full = |out: &mut Vec<(Rectangle, f32)>, r: Rectangle| {
        if out.len() < MAX_MARKS {
            out.push((r, 0.0));
        }
    };
    match kind {
        Pattern::None => {}
        Pattern::Dots => {
            let dot = if size >= 18.0 { 3.0 } else { 2.0 };
            let mut y = size / 2.0;
            while y < h && out.len() < MAX_MARKS {
                let mut x = size / 2.0;
                while x < w && out.len() < MAX_MARKS {
                    out.push((
                        Rectangle::new(
                            iced::Point::new(x0 + x - dot / 2.0, y0 + y - dot / 2.0),
                            Size::new(dot, dot),
                        ),
                        dot / 2.0,
                    ));
                    x += size;
                }
                y += size;
            }
        }
        Pattern::Grid => {
            let mut x = size;
            while x < w {
                full(&mut out, Rectangle::new(iced::Point::new(x0 + x, y0), Size::new(1.0, h)));
                x += size;
            }
            let mut y = size;
            while y < h {
                full(&mut out, Rectangle::new(iced::Point::new(x0, y0 + y), Size::new(w, 1.0)));
                y += size;
            }
        }
        Pattern::Ruled | Pattern::Scanlines => {
            let mut y = size;
            while y < h {
                full(&mut out, Rectangle::new(iced::Point::new(x0, y0 + y), Size::new(w, 1.0)));
                y += size;
            }
        }
        Pattern::Radar => {
            // A cross through the middle and two rings.
            let (cx, cy) = (x0 + w / 2.0, y0 + h / 2.0);
            full(&mut out, Rectangle::new(iced::Point::new(cx, y0), Size::new(1.0, h)));
            full(&mut out, Rectangle::new(iced::Point::new(x0, cy), Size::new(w, 1.0)));
            for ring in [size, size * 1.7] {
                if ring * 2.0 < w.min(h) {
                    out.push((
                        Rectangle::new(
                            iced::Point::new(cx - ring, cy - ring),
                            Size::new(ring * 2.0, ring * 2.0),
                        ),
                        // A negative radius marks an outline (see draw).
                        -ring,
                    ));
                }
            }
        }
    }
    out
}

impl<Message, Theme, Renderer: iced::advanced::Renderer> Widget<Message, Theme, Renderer>
    for Backdrop
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if self.kind == Pattern::None || self.color.a <= 0.0 {
            return;
        }
        let area = layout.bounds();
        let Some(visible) = area.intersection(viewport) else {
            return;
        };
        for (rect, radius) in marks(self.kind, area, self.size) {
            if rect.intersection(&visible).is_none() {
                continue;
            }
            let (background, border) = if radius < 0.0 {
                // A ring: only the outline.
                (
                    Color::TRANSPARENT,
                    Border {
                        color: self.color,
                        width: 1.0,
                        radius: (-radius).into(),
                    },
                )
            } else {
                (
                    self.color,
                    Border {
                        radius: radius.into(),
                        ..Border::default()
                    },
                )
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: rect,
                    border,
                    ..renderer::Quad::default()
                },
                background,
            );
        }
        if self.kind == Pattern::Ruled {
            // Paper's red margin rule.
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle::new(
                        iced::Point::new(area.x + 28.0, area.y),
                        Size::new(1.0, area.height),
                    ),
                    ..renderer::Quad::default()
                },
                Color::from_rgba8(0xB9, 0x1C, 0x1C, 0.22),
            );
        }
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }
}

impl<'a, Message: 'a, Theme: 'a, Renderer: iced::advanced::Renderer + 'a> From<Backdrop>
    for Element<'a, Message, Theme, Renderer>
{
    fn from(b: Backdrop) -> Self {
        Element::new(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Rectangle {
        Rectangle::new(iced::Point::ORIGIN, Size::new(160.0, 96.0))
    }

    #[test]
    fn dots_fill_the_area_size_apart() {
        let m = marks(Pattern::Dots, area(), 16.0);
        assert_eq!(m.len(), 10 * 6);
        assert!(m.iter().all(|(r, radius)| *radius > 0.0 && r.width == 2.0));
    }

    #[test]
    fn grid_and_lines() {
        assert_eq!(marks(Pattern::Grid, area(), 16.0).len(), 9 + 5);
        assert_eq!(marks(Pattern::Scanlines, area(), 3.0).len(), 31);
        assert!(marks(Pattern::None, area(), 16.0).is_empty());
    }

    #[test]
    fn radar_has_a_cross_and_rings_that_fit() {
        let m = marks(Pattern::Radar, area(), 30.0);
        assert_eq!(m.iter().filter(|(_, r)| *r < 0.0).count(), 1);
        assert_eq!(m.len(), 3);
    }

    #[test]
    fn huge_windows_are_capped() {
        let big = Rectangle::new(iced::Point::ORIGIN, Size::new(8000.0, 8000.0));
        assert!(marks(Pattern::Dots, big, 2.0).len() <= MAX_MARKS);
    }
}
