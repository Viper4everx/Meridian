//! The top bar designs (decision D33, and your answers after D34): Full
//! width, Floating and Islands (rounded, rectangular or parallelogram, with
//! or without glowing edges). "Solid" became full width with the
//! see-through slider at 0 %. The sizes here are
//! shared by the bar and the panels that open under it.

use meridian_config::appearance::{IslandShape, TopBarStyle};

/// Gap above a floating bar or islands, and at the sides.
pub const MARGIN_TOP: i32 = 6;
pub const MARGIN_SIDE: i32 = 8;
/// How far a parallelogram's sides lean (pixels across the bar's height):
/// steep, like your picture (about 30 pixels over 40).
pub const SKEW: u32 = 24;
/// The gap between neighbouring parallelogram islands, measured across the
/// bar (your request: close together, like your picture).
pub const JOINT_GAP: u32 = 10;
/// Width of the straight end pieces: the outer sides of the first and last
/// islands are upright, flush with the screen's sides (your picture).
pub const STRAIGHT: u32 = 3;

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

/// A slanted desktop pill (Mecha Cockpit, D88): a parallelogram `w` × `h`
/// whose top leans `skew` pixels right of its bottom, in `fill`, with an
/// optional 1 px `edge`. RGBA pixels, smoothed edges.
pub fn slanted_pill(
    w: u32,
    h: u32,
    skew: f32,
    fill: (u8, u8, u8),
    edge: Option<(u8, u8, u8)>,
) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    let hf = h as f32;
    // The sloped sides' length per pixel of height (keeps the edge 1 px).
    let slope = (1.0 + (skew / hf).powi(2)).sqrt();
    for y in 0..h {
        for x in 0..w {
            let (mut inside, mut line) = (0u32, 0u32);
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let py = y as f32 + (sy as f32 + 0.5) / 4.0;
                    // The left side runs from (0, h) up to (skew, 0).
                    let left = skew * (1.0 - py / hf);
                    let d_left = px - left;
                    let d_right = (w as f32 - skew + left) - px;
                    if d_left < 0.0 || d_right < 0.0 {
                        continue;
                    }
                    inside += 1;
                    if d_left.min(d_right) / slope < 1.0 || py < 1.0 || py > hf - 1.0 {
                        line += 1;
                    }
                }
            }
            let edge_rgb = edge.unwrap_or(fill);
            let fill_part = if edge.is_some() { inside - line } else { inside };
            let line_part = if edge.is_some() { line } else { 0 };
            let a = (fill_part + line_part) as f32 / 16.0;
            if a <= 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let mix = |f: u8, e: u8| {
                ((f32::from(f) * fill_part as f32 + f32::from(e) * line_part as f32)
                    / (fill_part + line_part) as f32)
                    .round() as u8
            };
            out.extend_from_slice(&[
                mix(fill.0, edge_rgb.0),
                mix(fill.1, edge_rgb.1),
                mix(fill.2, edge_rgb.2),
                (a * 255.0).round() as u8,
            ]);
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
            let mix =
                |f: u8, e: u8| ((f32::from(f) * fill_a + f32::from(e) * line_a) / a).round() as u8;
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

/// One side of a [`slanted_joint`]: the island's fill, its opacity, and its
/// outline colour if it has one.
#[derive(Debug, Clone, Copy)]
pub struct Side {
    pub fill: (u8, u8, u8),
    pub alpha: f32,
    pub edge: Option<(u8, u8, u8)>,
}

/// The piece between two neighbouring parallelogram islands,
/// `SKEW + JOINT_GAP` wide: the end of the island on the left, an even
/// slanted gap, and the start of the island on the right. Drawn as one
/// piece so the islands can sit close (two separate end pieces side by side
/// left a gap as wide as the slant).
pub fn slanted_joint(height: u32, left: Side, right: Side) -> Vec<u8> {
    let w = SKEW + JOINT_GAP;
    let h = height as f32;
    let gap = JOINT_GAP as f32;
    let slope = (1.0 + (SKEW as f32 / h).powi(2)).sqrt();
    let mut out = Vec::with_capacity((w * height * 4) as usize);
    for y in 0..height {
        for x in 0..w {
            // Coverage of each island's fill and outline in this pixel.
            let mut cover = [[0u32; 2]; 2]; // [side][fill, line]
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) / 4.0;
                    let py = y as f32 + (sy as f32 + 0.5) / 4.0;
                    // The left island's slanted side, leaning like "/".
                    let slant = SKEW as f32 * (1.0 - py / h);
                    let (side, d) = if px <= slant {
                        (0, slant - px)
                    } else if px >= slant + gap {
                        (1, px - slant - gap)
                    } else {
                        continue;
                    };
                    let has_edge = [left.edge, right.edge][side].is_some();
                    let on_line =
                        has_edge && (d / slope < OUTLINE || py < OUTLINE || py > h - OUTLINE);
                    cover[side][usize::from(on_line)] += 1;
                }
            }
            let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for (i, s) in [left, right].iter().enumerate() {
                let fill_a = s.alpha * cover[i][0] as f32 / 16.0;
                let line_a = cover[i][1] as f32 / 16.0;
                let e = s.edge.unwrap_or(s.fill);
                for (weight, c) in [(fill_a, s.fill), (line_a, e)] {
                    r += f32::from(c.0) * weight;
                    g += f32::from(c.1) * weight;
                    b += f32::from(c.2) * weight;
                    a += weight;
                }
            }
            if a <= 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                out.extend_from_slice(&[
                    (r / a).round() as u8,
                    (g / a).round() as u8,
                    (b / a).round() as u8,
                    (a.min(1.0) * 255.0).round() as u8,
                ]);
            }
        }
    }
    out
}

/// The upright end of the first or last parallelogram island, `STRAIGHT`
/// wide: the fill, and with `edge` the outline down its outer side and
/// along the top and bottom.
pub fn straight_end(
    left: bool,
    height: u32,
    fill: (u8, u8, u8),
    alpha: f32,
    edge: Option<(u8, u8, u8)>,
) -> Vec<u8> {
    let mut out = Vec::with_capacity((STRAIGHT * height * 4) as usize);
    let h = height as f32;
    for y in 0..height {
        for x in 0..STRAIGHT {
            // How much of this pixel the outline covers (edges smoothed).
            let line = edge.map_or(0.0, |_| {
                let from_side = if left {
                    x as f32
                } else {
                    (STRAIGHT - 1 - x) as f32
                };
                let side = (OUTLINE - from_side).clamp(0.0, 1.0);
                let top = (OUTLINE - y as f32).clamp(0.0, 1.0);
                let bottom = (OUTLINE - (h - 1.0 - y as f32)).clamp(0.0, 1.0);
                side.max(top).max(bottom)
            });
            let fill_a = alpha * (1.0 - line);
            let a = fill_a + line;
            let e = edge.unwrap_or(fill);
            let mix =
                |f: u8, g: u8| ((f32::from(f) * fill_a + f32::from(g) * line) / a).round() as u8;
            out.extend_from_slice(&[
                mix(fill.0, e.0),
                mix(fill.1, e.1),
                mix(fill.2, e.2),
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
    fn joints_leave_an_even_slanted_gap() {
        let h = 32;
        let w = SKEW + JOINT_GAP;
        let side = |edge| Side {
            fill: (10, 10, 10),
            alpha: 1.0,
            edge,
        };
        let px = slanted_joint(h, side(None), side(None));
        assert_eq!(px.len(), (w * h * 4) as usize);
        let alpha = |x: u32, y: u32| px[((y * w + x) * 4 + 3) as usize];
        for y in [2, 16, 29] {
            let empty = (0..w).filter(|&x| alpha(x, y) == 0).count() as u32;
            // The gap is the same width on every row.
            assert!(
                (JOINT_GAP - 2..=JOINT_GAP).contains(&empty),
                "row {y}: {empty}"
            );
        }
        // Top left is the left island, bottom right the right one; the
        // gap runs diagonally between them.
        assert_eq!(alpha(0, 0), 255);
        assert_eq!(alpha(w - 1, h - 1), 255);
        // With outlines: each side's own colour along its slant.
        let cyan = Some((0, 255, 255));
        let purple = Some((177, 92, 255));
        let px = slanted_joint(h, side(cyan), side(purple));
        let rgb = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            (px[i], px[i + 1], px[i + 2])
        };
        assert_eq!(rgb(0, 0), (0, 255, 255));
        assert_eq!(rgb(w - 1, h - 1), (177, 92, 255));
    }

    #[test]
    fn straight_ends_are_upright() {
        let h = 32;
        let px = straight_end(true, h, (0, 0, 0), 0.5, Some((0, 255, 255)));
        let at = |x: u32, y: u32| px[((y * STRAIGHT + x) * 4 + 1) as usize];
        // The outer column is the edge colour all the way down.
        assert!((0..h).all(|y| at(0, y) == 255));
        // Inside, half-way down: the fill.
        assert_eq!(at(STRAIGHT - 1, h / 2), 0);
        // Without an outline: only the fill.
        let plain = straight_end(false, h, (9, 9, 9), 1.0, None);
        assert!(plain.chunks(4).all(|p| p == [9, 9, 9, 255]));
    }

    #[test]
    fn outlined_ends_draw_the_edge() {
        let h = 32;
        let px = slanted_end_outlined(true, h, (0, 0, 0), 0.5, (0, 255, 255));
        let at =
            |x: u32, y: u32| &px[((y * SKEW + x) * 4) as usize..((y * SKEW + x) * 4 + 4) as usize];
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
