//! Colour sums: the colour wheel, hex codes.

use super::*;

/// Hue (0..360), saturation and value (0..1) to a colour.
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let to = |u: f32| ((u + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (to(r), to(g), to(b))
}

/// A colour to hue, saturation and value.
pub fn rgb_to_hsv((r, g, b): (u8, u8, u8)) -> (f32, f32, f32) {
    let (r, g, b) = (
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

/// The point on a wheel `size` pixels across: hue by angle, saturation by
/// distance from the centre. None outside the wheel.
pub fn wheel_pick(x: f32, y: f32, size: f32) -> Option<(f32, f32)> {
    let r = size / 2.0;
    let (dx, dy) = (x - r, y - r);
    let dist = (dx * dx + dy * dy).sqrt();
    if dist > r {
        return None;
    }
    let hue = dy.atan2(dx).to_degrees().rem_euclid(360.0);
    Some((hue, (dist / r).min(1.0)))
}

/// Where a hue and saturation sit on the wheel (the marker).
pub fn wheel_spot(h: f32, s: f32, size: f32) -> (f32, f32) {
    let r = size / 2.0;
    let a = h.to_radians();
    (r + a.cos() * s * r, r + a.sin() * s * r)
}

/// The wheel's picture at brightness `v`, as RGBA.
pub fn wheel_pixels(size: u32, v: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            match wheel_pick(x as f32 + 0.5, y as f32 + 0.5, size as f32) {
                Some((h, s)) => {
                    let (r, g, b) = hsv_to_rgb(h, s, v);
                    out.extend_from_slice(&[r, g, b, 255]);
                }
                None => out.extend_from_slice(&[0, 0, 0, 0]),
            }
        }
    }
    out
}

/// "#a1b2c3" or "A1B2C3" to a colour.
pub fn parse_hex(text: &str) -> Option<(u8, u8, u8)> {
    let t = text.trim().trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).ok();
    Some((v(0)?, v(2)?, v(4)?))
}

pub(super) fn hex((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub(super) fn iced(c: meridian_config::Color) -> Color {
    Color::from_rgb8(c.r, c.g, c.b)
}
