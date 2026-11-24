//! The frame around the whole screen during remote help (blueprint section
//! 8, Milestone 13): thin orange while IT is viewing, red while IT is
//! controlling, grey and dashed while you have hidden your screen. Drawn
//! above everything, the lock screen included, so it is never hidden.
//!
//! The compositor learns the session's phase from the remote help service
//! (desktops_bus.rs listens on the system bus).

use smithay::backend::renderer::element::solid::SolidColorBuffer;
use smithay::utils::{Logical, Point, Size};

use meridian_remote::Phase;

/// How thick the frame is (logical pixels).
pub const THICKNESS: i32 = 3;
/// Dashes while paused: drawn, then a gap.
const DASH: i32 = 16;
const GAP: i32 = 10;

/// The frame's pieces for a screen `w` × `h`: (x, y, width, height).
/// Solid: four bars along the edges. Dashed: short pieces along each edge.
pub fn pieces(w: i32, h: i32, dashed: bool) -> Vec<(i32, i32, i32, i32)> {
    let t = THICKNESS;
    if w <= 2 * t || h <= 2 * t {
        return Vec::new();
    }
    if !dashed {
        return vec![
            (0, 0, w, t),
            (0, h - t, w, t),
            (0, t, t, h - 2 * t),
            (w - t, t, t, h - 2 * t),
        ];
    }
    let mut out = Vec::new();
    let mut x = 0;
    while x < w {
        let len = DASH.min(w - x);
        out.push((x, 0, len, t));
        out.push((x, h - t, len, t));
        x += DASH + GAP;
    }
    let mut y = t + GAP;
    while y < h - t {
        let len = DASH.min(h - t - y);
        out.push((0, y, t, len));
        out.push((w - t, y, t, len));
        y += DASH + GAP;
    }
    out
}

/// What the renderer needs: the phase, and the coloured pieces made once
/// per phase and screen size (kept, so unchanged frames cost nothing).
#[derive(Debug, Default)]
pub struct RemoteFrame {
    pub phase: Option<Phase>,
    made: Option<(Phase, (i32, i32))>,
    buffers: Vec<(SolidColorBuffer, Point<i32, Logical>)>,
}

impl RemoteFrame {
    /// The pieces for a screen of `size`, or none when no frame is shown.
    pub fn for_screen(
        &mut self,
        size: Size<i32, Logical>,
    ) -> &[(SolidColorBuffer, Point<i32, Logical>)] {
        let Some(phase) = self.phase else {
            self.buffers.clear();
            self.made = None;
            return &self.buffers;
        };
        let Some(look) = phase.indicator() else {
            self.buffers.clear();
            self.made = None;
            return &self.buffers;
        };
        let key = (phase, (size.w, size.h));
        if self.made != Some(key) {
            let (r, g, b) = look.rgb;
            let colour = [
                f32::from(r) / 255.0,
                f32::from(g) / 255.0,
                f32::from(b) / 255.0,
                1.0,
            ];
            self.buffers = pieces(size.w, size.h, look.dashed)
                .into_iter()
                .map(|(x, y, w, h)| {
                    (
                        SolidColorBuffer::new(Size::from((w, h)), colour),
                        Point::from((x, y)),
                    )
                })
                .collect();
            self.made = Some(key);
        }
        &self.buffers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_solid_frame_is_four_bars_that_do_not_overlap() {
        let p = pieces(1280, 800, false);
        assert_eq!(p.len(), 4);
        let area: i32 = p.iter().map(|(_, _, w, h)| w * h).sum();
        let t = THICKNESS;
        assert_eq!(area, 2 * 1280 * t + 2 * (800 - 2 * t) * t);
        // Everything stays on screen.
        assert!(p
            .iter()
            .all(|&(x, y, w, h)| x >= 0 && y >= 0 && x + w <= 1280 && y + h <= 800));
    }

    #[test]
    fn a_dashed_frame_has_gaps_and_stays_on_screen() {
        let p = pieces(1280, 800, true);
        assert!(p.len() > 20);
        assert!(p.iter().all(|&(x, y, w, h)| x >= 0
            && y >= 0
            && x + w <= 1280
            && y + h <= 800
            && w > 0
            && h > 0));
        let top: i32 = p
            .iter()
            .filter(|&&(_, y, _, _)| y == 0)
            .map(|&(_, _, w, _)| w)
            .sum();
        assert!(top < 1280, "gaps along the top");
    }

    #[test]
    fn tiny_screens_get_no_frame() {
        assert!(pieces(4, 4, false).is_empty());
    }
}
