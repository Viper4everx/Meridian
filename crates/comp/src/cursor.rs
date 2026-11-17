//! Mouse pointers, drawn by Meridian (blueprint section 3: no stock icon
//! sets). Apps ask for a pointer by name ("text", "ew-resize", …) through the
//! cursor-shape protocol, and the compositor uses the same names itself for
//! frame edges.
//!
//! Each pointer is a white shape with a dark outline, so it shows on light and
//! dark backgrounds alike. They are drawn once per size and kept.

use std::collections::HashMap;

use smithay::input::pointer::CursorIcon;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

/// Pointer size in points (the usual default on Linux).
pub const SIZE: i32 = 24;

/// The pointer shapes Meridian draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    Arrow,
    Text,
    ResizeEw,
    ResizeNs,
    ResizeNwse,
    ResizeNesw,
    Move,
    NotAllowed,
    Wait,
    Crosshair,
}

impl Shape {
    /// The closest Meridian shape for a standard pointer name.
    pub fn for_icon(icon: CursorIcon) -> Shape {
        use CursorIcon as C;
        match icon {
            C::Text | C::VerticalText => Shape::Text,
            C::EResize | C::WResize | C::EwResize | C::ColResize => Shape::ResizeEw,
            C::NResize | C::SResize | C::NsResize | C::RowResize => Shape::ResizeNs,
            C::NwResize | C::SeResize | C::NwseResize => Shape::ResizeNwse,
            C::NeResize | C::SwResize | C::NeswResize => Shape::ResizeNesw,
            C::Move | C::AllScroll | C::Grab | C::Grabbing => Shape::Move,
            C::NotAllowed | C::NoDrop => Shape::NotAllowed,
            C::Wait | C::Progress => Shape::Wait,
            C::Crosshair | C::Cell => Shape::Crosshair,
            _ => Shape::Arrow,
        }
    }

    /// The pixel inside the picture that points (the "hotspot"), at scale 1.
    pub fn hotspot(self) -> (i32, i32) {
        match self {
            Shape::Arrow => (4, 3),
            _ => (SIZE / 2, SIZE / 2),
        }
    }
}

/// A drawn pointer: premultiplied RGBA pixels, square of `SIZE * scale`.
#[derive(Debug, Clone)]
pub struct CursorImage {
    pub pixels: Vec<u8>,
    pub size: i32,
}

#[derive(Debug, Default)]
pub struct Cursors {
    cache: HashMap<(Shape, i32), CursorImage>,
}

impl Cursors {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&mut self, shape: Shape, scale: i32) -> Option<&CursorImage> {
        let scale = scale.clamp(1, 4);
        // Rust concept: the "entry" API looks the key up once, and inserts
        // only if it is missing.
        match self.cache.entry((shape, scale)) {
            std::collections::hash_map::Entry::Occupied(e) => Some(e.into_mut()),
            std::collections::hash_map::Entry::Vacant(e) => Some(e.insert(draw(shape, scale)?)),
        }
    }
}

fn draw(shape: Shape, scale: i32) -> Option<CursorImage> {
    let px = SIZE * scale;
    let mut pixmap = Pixmap::new(px as u32, px as u32)?;
    let s = scale as f32;
    let path = outline(shape, s)?;

    let mut white = Paint::default();
    white.set_color_rgba8(0xFA, 0xFA, 0xFB, 0xFF);
    white.anti_alias = true;
    let mut dark = Paint::default();
    dark.set_color_rgba8(0x1C, 0x1D, 0x20, 0xFF);
    dark.anti_alias = true;

    let filled = matches!(shape, Shape::Arrow);
    if filled {
        // A white arrow with a dark rim.
        pixmap.fill_path(
            &path,
            &white,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        let rim = Stroke {
            width: 1.3 * s,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &dark, &rim, Transform::identity(), None);
    } else {
        // Line shapes: a wide dark stroke under a narrower white one.
        let under = Stroke {
            width: 4.2 * s,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        let over = Stroke {
            width: 1.8 * s,
            ..under.clone()
        };
        pixmap.stroke_path(&path, &dark, &under, Transform::identity(), None);
        pixmap.stroke_path(&path, &white, &over, Transform::identity(), None);
    }

    Some(CursorImage {
        pixels: pixmap.take(),
        size: px,
    })
}

/// The shapes, on a 24 × 24 grid.
fn outline(shape: Shape, s: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let p = |v: f32| v * s;
    // A double-headed arrow from (x1, y1) to (x2, y2).
    let double_arrow = |pb: &mut PathBuilder, x1: f32, y1: f32, x2: f32, y2: f32| {
        let (dx, dy) = (x2 - x1, y2 - y1);
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let (ux, uy) = (dx / len, dy / len);
        let (nx, ny) = (-uy, ux);
        let head = 3.5;
        pb.move_to(p(x1), p(y1));
        pb.line_to(p(x2), p(y2));
        for (tx, ty, sign) in [(x1, y1, 1.0), (x2, y2, -1.0)] {
            pb.move_to(
                p(tx + sign * ux * head + nx * head),
                p(ty + sign * uy * head + ny * head),
            );
            pb.line_to(p(tx), p(ty));
            pb.line_to(
                p(tx + sign * ux * head - nx * head),
                p(ty + sign * uy * head - ny * head),
            );
        }
    };
    match shape {
        Shape::Arrow => {
            pb.move_to(p(4.0), p(3.0));
            pb.line_to(p(4.0), p(19.0));
            pb.line_to(p(8.2), p(15.2));
            pb.line_to(p(11.0), p(21.0));
            pb.line_to(p(13.6), p(19.8));
            pb.line_to(p(10.9), p(14.2));
            pb.line_to(p(16.5), p(14.2));
            pb.close();
        }
        Shape::Text => {
            pb.move_to(p(12.0), p(5.0));
            pb.line_to(p(12.0), p(19.0));
            pb.move_to(p(9.0), p(5.0));
            pb.line_to(p(15.0), p(5.0));
            pb.move_to(p(9.0), p(19.0));
            pb.line_to(p(15.0), p(19.0));
        }
        Shape::ResizeEw => double_arrow(&mut pb, 4.0, 12.0, 20.0, 12.0),
        Shape::ResizeNs => double_arrow(&mut pb, 12.0, 4.0, 12.0, 20.0),
        Shape::ResizeNwse => double_arrow(&mut pb, 6.0, 6.0, 18.0, 18.0),
        Shape::ResizeNesw => double_arrow(&mut pb, 18.0, 6.0, 6.0, 18.0),
        Shape::Move => {
            double_arrow(&mut pb, 4.0, 12.0, 20.0, 12.0);
            double_arrow(&mut pb, 12.0, 4.0, 12.0, 20.0);
        }
        Shape::NotAllowed => {
            pb.push_circle(p(12.0), p(12.0), p(7.0));
            pb.move_to(p(7.0), p(7.0));
            pb.line_to(p(17.0), p(17.0));
        }
        Shape::Wait => {
            pb.push_circle(p(12.0), p(12.0), p(7.0));
            pb.move_to(p(12.0), p(7.5));
            pb.line_to(p(12.0), p(12.0));
            pb.line_to(p(15.0), p(14.0));
        }
        Shape::Crosshair => {
            pb.move_to(p(12.0), p(4.0));
            pb.line_to(p(12.0), p(20.0));
            pb.move_to(p(4.0), p(12.0));
            pb.line_to(p(20.0), p(12.0));
        }
    }
    pb.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_draws_at_every_scale() {
        let mut cursors = Cursors::new();
        for shape in [
            Shape::Arrow,
            Shape::Text,
            Shape::ResizeEw,
            Shape::ResizeNs,
            Shape::ResizeNwse,
            Shape::ResizeNesw,
            Shape::Move,
            Shape::NotAllowed,
            Shape::Wait,
            Shape::Crosshair,
        ] {
            for scale in 1..=2 {
                let image = cursors
                    .get(shape, scale)
                    .unwrap_or_else(|| panic!("{shape:?} at {scale}"));
                assert_eq!(image.size, SIZE * scale);
                assert_eq!(image.pixels.len(), (image.size * image.size * 4) as usize);
                // Something visible was drawn.
                assert!(image.pixels.chunks(4).any(|p| p[3] == 255), "{shape:?}");
            }
        }
    }

    #[test]
    fn names_map_to_shapes() {
        assert_eq!(Shape::for_icon(CursorIcon::Text), Shape::Text);
        assert_eq!(Shape::for_icon(CursorIcon::NwseResize), Shape::ResizeNwse);
        assert_eq!(Shape::for_icon(CursorIcon::Default), Shape::Arrow);
        assert_eq!(Shape::for_icon(CursorIcon::Help), Shape::Arrow);
    }
}
