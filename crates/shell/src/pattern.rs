//! The theme's canvas pattern (D88): dots, a grid, notebook lines,
//! scanlines, radar rings or a starfield (D94), drawn faintly behind a
//! window's content.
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
    /// The grid's upright lines, when not `color` (Cyberpunk's pink).
    color_2: Option<Color>,
    /// The third star colour (Cosmic's cyan).
    color_3: Option<Color>,
    /// Darker edges, like an old screen (CRT Terminal).
    vignette: bool,
    size: f32,
}

/// The look's pattern, filling the space it is given.
pub fn pattern(look: Look) -> Backdrop {
    Backdrop {
        kind: look.pattern,
        color: look.pattern_color,
        color_2: look.pattern_color_2,
        color_3: look.pattern_color_3,
        vignette: look.vignette,
        size: look.pattern_size,
    }
}

/// How many rings make up the darker edges, and how dark the outermost
/// one is. Each ring is a thin frame; together they fade inwards.
const VIGNETTE_RINGS: u32 = 14;
const VIGNETTE_STEP: f32 = 0.035;

/// A dashed line (Swiss Ink's pen dividers, D88): across when
/// `horizontal`, otherwise down. Two pixels thick.
pub struct Dashes {
    color: Color,
    horizontal: bool,
}

pub fn dashes(color: Color, horizontal: bool) -> Dashes {
    Dashes { color, horizontal }
}

/// Dash and gap lengths in pixels.
const DASH: f32 = 6.0;
const GAP: f32 = 4.0;

impl<Message, Theme, Renderer: iced::advanced::Renderer> Widget<Message, Theme, Renderer>
    for Dashes
{
    fn size(&self) -> Size<Length> {
        if self.horizontal {
            Size::new(Length::Fill, Length::Fixed(2.0))
        } else {
            Size::new(Length::Fixed(2.0), Length::Fill)
        }
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let max = limits.max();
        let size = if self.horizontal {
            Size::new(max.width, 2.0)
        } else {
            Size::new(2.0, max.height)
        };
        layout::Node::new(size)
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        let length = if self.horizontal { b.width } else { b.height };
        let mut at = 0.0;
        while at < length {
            let piece = DASH.min(length - at);
            let bounds = if self.horizontal {
                Rectangle::new(iced::Point::new(b.x + at, b.y + 0.25), Size::new(piece, 1.5))
            } else {
                Rectangle::new(iced::Point::new(b.x + 0.25, b.y + at), Size::new(1.5, piece))
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    ..renderer::Quad::default()
                },
                self.color,
            );
            at += DASH + GAP;
        }
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }
}

impl<'a, Message: 'a, Theme: 'a, Renderer: iced::advanced::Renderer + 'a> From<Dashes>
    for Element<'a, Message, Theme, Renderer>
{
    fn from(d: Dashes) -> Self {
        Element::new(d)
    }
}

/// The starfield's three layers (D94): how far apart the stars are, as a
/// share of `pattern_size`, and how big they are. Each layer is a lattice
/// pushed sideways a little on every row, so the stars look scattered.
const STAR_LAYERS: [(f32, f32); 3] = [(1.0, 1.0), (61.0 / 37.0, 1.5), (83.0 / 37.0, 1.25)];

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
        Pattern::Stars => {
            for (layer, (spread, star)) in STAR_LAYERS.iter().enumerate() {
                let step = size * spread;
                let mut row = 0u32;
                let mut y = step * (0.3 + 0.2 * layer as f32);
                while y < h && out.len() < MAX_MARKS {
                    // A different sideways shift on each row and layer.
                    let shift = ((row * 7 + layer as u32 * 3) % 11) as f32 / 11.0;
                    let mut x = step * shift;
                    while x < w && out.len() < MAX_MARKS {
                        out.push((
                            Rectangle::new(
                                iced::Point::new(x0 + x, y0 + y),
                                Size::new(*star, *star),
                            ),
                            star / 2.0,
                        ));
                        x += step;
                    }
                    y += step;
                    row += 1;
                }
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

/// A star's colour from its size (one size per layer, see `STAR_LAYERS`).
fn star_colour(size: f32, first: Color, second: Option<Color>, third: Option<Color>) -> Color {
    if (size - STAR_LAYERS[1].1).abs() < 0.01 {
        second.unwrap_or(first)
    } else if (size - STAR_LAYERS[2].1).abs() < 0.01 {
        third.or(second).unwrap_or(first)
    } else {
        first
    }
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
        let area = layout.bounds();
        let Some(visible) = area.intersection(viewport) else {
            return;
        };
        if self.vignette {
            // Thin frames, darkest at the edge, fading inwards.
            let dark = self.color_2.unwrap_or(Color::BLACK);
            let step = (area.width.min(area.height) / 2.0 / VIGNETTE_RINGS as f32).max(1.0);
            for i in 0..VIGNETTE_RINGS {
                let inset = i as f32 * step;
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle::new(
                            iced::Point::new(area.x + inset, area.y + inset),
                            Size::new(
                                (area.width - 2.0 * inset).max(0.0),
                                (area.height - 2.0 * inset).max(0.0),
                            ),
                        ),
                        border: Border {
                            color: Color {
                                a: VIGNETTE_STEP * (VIGNETTE_RINGS - i) as f32 / 2.0,
                                ..dark
                            },
                            width: step,
                            radius: 0.0.into(),
                        },
                        ..renderer::Quad::default()
                    },
                    Color::TRANSPARENT,
                );
            }
        }
        if self.kind == Pattern::None || self.color.a <= 0.0 {
            return;
        }
        for (rect, radius) in marks(self.kind, area, self.size) {
            if rect.intersection(&visible).is_none() {
                continue;
            }
            // Upright grid lines in the second colour (Cyberpunk, D88);
            // the starfield's layers in its three colours, told apart by
            // their size (D94).
            let colour = match self.color_2 {
                Some(c2) if self.kind == Pattern::Grid && rect.width <= 1.0 && rect.height > 1.0 => {
                    c2
                }
                _ if self.kind == Pattern::Stars => star_colour(
                    rect.width,
                    self.color,
                    self.color_2,
                    self.color_3,
                ),
                _ => self.color,
            };
            let (background, border) = if radius < 0.0 {
                // A ring: only the outline.
                (
                    Color::TRANSPARENT,
                    Border {
                        color: colour,
                        width: 1.0,
                        radius: (-radius).into(),
                    },
                )
            } else {
                (
                    colour,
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
        let stars = marks(Pattern::Stars, area(), 37.0);
        assert!(!stars.is_empty());
        // Three sizes, one per layer, all inside the area.
        for (r, _) in &stars {
            assert!(STAR_LAYERS.iter().any(|(_, s)| (r.width - s).abs() < 0.01));
            assert!(r.x >= 0.0 && r.y >= 0.0);
        }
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
