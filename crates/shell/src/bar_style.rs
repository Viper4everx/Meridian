//! The top bar designs (decision D33, and your answers after D34): Full
//! width, Floating and Islands (rounded, rectangular or parallelogram, with
//! or without glowing edges). "Solid" became full width with the
//! see-through slider at 0 %. The sizes here are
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
        TopBarStyle::Full => (0, 0, 0, 0),
        TopBarStyle::Floating | TopBarStyle::Islands => (MARGIN_TOP, MARGIN_SIDE, 0, MARGIN_SIDE),
    }
}

/// The room windows leave free under the bar (the layer-shell "exclusive
/// zone"). Detached designs keep the same gap below as above.
pub fn exclusive_zone(style: TopBarStyle, bar_height: u32) -> i32 {
    match style {
        TopBarStyle::Full => bar_height as i32,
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

/// The width of a glowing island edge, in pixels.
pub const OUTLINE: f32 = 1.5;

/// One slanted end of an outlined parallelogram island: the island's fill
/// as [`slanted_end`], plus the edge in `edge` along the slanted side and
/// the top and bottom, so it joins the island's own top and bottom lines.
pub fn slanted_end_outlined(
    left: bool,
    height: u32,
    fill: (u8, u8, u8),
    alpha: f32,
    edge: (u8, u8, u8),
) -> Vec<u8> {
    let w = SKEW;
    let h = height as f32;
    // The slanted side's length per pixel of height, so the line keeps its
    // width when measured across the slope.
    let slope = (1.0 + (w as f32 / h).powi(2)).sqrt();
    let mut out = Vec::with_capacity((w * height * 4) as usize);
    for y in 0..height {
        for x in 0..w {
            let (mut inside, mut line) = (0u32, 0u32);
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let py = y as f32 + (sy as f32 + 0.5) / 4.0;
                    let slant = w as f32 * (1.0 - py / h);
                    // Distance inward from the slanted side.
                    let d = if left { px - slant } else { slant - px };
                    if d < 0.0 {
                        continue;
                    }
                    inside += 1;
                    if d / slope < OUTLINE || py < OUTLINE || py > h - OUTLINE {
                        line += 1;
                    }
                }
            }
            let fill_a = alpha * (inside - line) as f32 / 16.0;
            let line_a = line as f32 / 16.0;
            let a = fill_a + line_a;
            if a <= 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let mix = |f: u8, e: u8| ((f32::from(f) * fill_a + f32::from(e) * line_a) / a).round() as u8;
            out.extend_from_slice(&[
                mix(fill.0, edge.0),
                mix(fill.1, edge.1),
                mix(fill.2, edge.2),
                (a.min(1.0) * 255.0).round() as u8,
            ]);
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
        assert_eq!(bottom(TopBarStyle::Full, 32), 32.0);
    }

    #[test]
    fn shapes_have_their_corners() {
        assert!(radius(TopBarStyle::Islands, IslandShape::Rounded) > 10.0);
        assert!(radius(TopBarStyle::Islands, IslandShape::Rectangle) < 4.0);
        assert_eq!(radius(TopBarStyle::Full, IslandShape::Rounded), 0.0);
    }

    #[test]
    fn outlined_ends_draw_the_edge() {
        let h = 32;
        let px = slanted_end_outlined(true, h, (0, 0, 0), 0.5, (0, 255, 255));
        let at = |x: u32, y: u32| &px[((y * SKEW + x) * 4) as usize..((y * SKEW + x) * 4 + 4) as usize];
        // Along the bottom: the edge colour, solid.
        assert_eq!(at(SKEW - 1, h - 1)[1], 255);
        assert!(at(SKEW - 1, h - 1)[3] > 200);
        // Outside the slant (top left): nothing.
        assert_eq!(at(0, 0)[3], 0);
        // In the middle, just inside the slant: some edge colour.
        let mid = h / 2;
        let x = SKEW / 2;
        assert!(at(x, mid)[1] > 100 || at(x + 1, mid)[1] > 100);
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
