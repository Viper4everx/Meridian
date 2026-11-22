//! The top bar designs (decision D33): Full width, Floating, Solid and
//! Islands (rounded, rectangular or parallelogram). The sizes here are
//! shared by the bar and the panels that open under it.

use meridian_config::appearance::{IslandShape, TopBarStyle};

/// Gap above a floating bar or islands, and at the sides.
pub const MARGIN_TOP: i32 = 6;
pub const MARGIN_SIDE: i32 = 8;
/// How far a parallelogram's sides lean (pixels across the bar's height).
pub const SKEW: u32 = 10;

/// The bar's surface margins: (top, right, bottom, left).
pub fn margins(style: TopBarStyle) -> (i32, i32, i32, i32) {
    match style {
        TopBarStyle::Full | TopBarStyle::Solid => (0, 0, 0, 0),
        TopBarStyle::Floating | TopBarStyle::Islands => (MARGIN_TOP, MARGIN_SIDE, 0, MARGIN_SIDE),
    }
}

/// The room windows leave free under the bar (the layer-shell "exclusive
/// zone"). Detached designs keep the same gap below as above.
pub fn exclusive_zone(style: TopBarStyle, bar_height: u32) -> i32 {
    match style {
        TopBarStyle::Full | TopBarStyle::Solid => bar_height as i32,
        TopBarStyle::Floating | TopBarStyle::Islands => bar_height as i32 + MARGIN_TOP,
    }
}

/// Where the bar ends, measured from the top of the screen: panels open
/// below this.
pub fn bottom(style: TopBarStyle, bar_height: u32) -> f32 {
    (margins(style).0 + bar_height as i32) as f32
}

/// Corner radius of the bar or of each island.
pub fn radius(style: TopBarStyle, shape: IslandShape) -> f32 {
    match (style, shape) {
        (TopBarStyle::Floating, _) => 12.0,
        (TopBarStyle::Islands, IslandShape::Rounded) => 16.0,
        (TopBarStyle::Islands, IslandShape::Rectangle) => 3.0,
        _ => 0.0,
    }
}

/// One slanted end of a parallelogram island, `SKEW` wide and `height`
/// tall, as RGBA pixels in `rgba` with opacity `alpha` (0 to 1). The left
/// end's edge runs from bottom-left to top-right; the right end's the same
/// way, so the two sides are parallel. Edges are smoothed.
pub fn slanted_end(left: bool, height: u32, rgba: (u8, u8, u8), alpha: f32) -> Vec<u8> {
    let w = SKEW;
    let mut out = Vec::with_capacity((w * height * 4) as usize);
    for y in 0..height {
        for x in 0..w {
            // 4×4 samples per pixel for a smooth edge.
            let mut covered = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let py = y as f32 + (sy as f32 + 0.5) / 4.0;
                    // The edge's x at this height (0 at the bottom, w at the top).
                    let edge = w as f32 * (1.0 - py / height as f32);
                    if (left && px >= edge) || (!left && px <= edge) {
                        covered += 1;
                    }
                }
            }
            let a = (alpha * covered as f32 / 16.0 * 255.0).round() as u8;
            out.extend_from_slice(&[rgba.0, rgba.1, rgba.2, a]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detached_bars_leave_a_gap() {
        assert_eq!(margins(TopBarStyle::Full), (0, 0, 0, 0));
        assert_eq!(exclusive_zone(TopBarStyle::Full, 32), 32);
        assert_eq!(exclusive_zone(TopBarStyle::Floating, 32), 38);
        assert_eq!(bottom(TopBarStyle::Islands, 32), 38.0);
        assert_eq!(bottom(TopBarStyle::Solid, 32), 32.0);
    }

    #[test]
    fn shapes_have_their_corners() {
        assert!(radius(TopBarStyle::Islands, IslandShape::Rounded) > 10.0);
        assert!(radius(TopBarStyle::Islands, IslandShape::Rectangle) < 4.0);
        assert_eq!(radius(TopBarStyle::Full, IslandShape::Rounded), 0.0);
    }

    #[test]
    fn slanted_ends_lean_the_same_way() {
        let h = 32;
        let alpha_at = |px: &[u8], x: u32, y: u32| px[((y * SKEW + x) * 4 + 3) as usize];
        let left = slanted_end(true, h, (1, 2, 3), 1.0);
        let right = slanted_end(false, h, (1, 2, 3), 1.0);
        assert_eq!(left.len(), (SKEW * h * 4) as usize);
        // Left end: empty at the top left (the edge starts at the top
        // right corner), solid along the bottom.
        assert_eq!(alpha_at(&left, 0, 0), 0);
        // ... and solid along the bottom.
        assert!(alpha_at(&left, 0, h - 1) > 128);
        // Right end: solid at the top left, empty at the bottom right.
        assert_eq!(alpha_at(&right, 0, 0), 255);
        assert_eq!(alpha_at(&right, SKEW - 1, h - 1), 0);
        // The two edges are parallel: covered pixels per row add up to the
        // full width.
        for y in [3, 16, 28] {
            let row_sum = |px: &[u8]| {
                (0..SKEW)
                    .map(|x| u32::from(alpha_at(px, x, y)))
                    .sum::<u32>()
            };
            let total = row_sum(&left) + row_sum(&right);
            assert!(
                (total as i64 - (SKEW * 255) as i64).abs() < 40,
                "row {y}: {total}"
            );
        }
    }
}
