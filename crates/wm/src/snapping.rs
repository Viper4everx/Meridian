//! Snapping: what happens when a dragged window is let go near a screen edge.
//!
//! Blueprint 4.6: drag to the left or right edge to fill that half, drag to the
//! top to maximize. A snap that would make a window smaller than its minimum
//! is refused (blueprint section 3, rule 4).

use crate::geometry::{Point, Rect, Size};

/// How close to an edge (in points) the pointer must be to snap.
pub const EDGE_ZONE: i32 = 8;

/// Left or right half of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

/// What would happen if the window were dropped where the pointer is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropZone {
    /// Nothing special: the window stays where it was dragged.
    None,
    Snap(Side),
    Maximize,
}

/// Works out the drop zone for a pointer position inside the usable `area`
/// (the screen minus the top bar).
pub fn drop_zone(pointer: Point, area: Rect) -> DropZone {
    // The top bar sits above `area`, so "the top" includes the top bar too.
    if pointer.y < area.y + EDGE_ZONE {
        DropZone::Maximize
    } else if pointer.x < area.x + EDGE_ZONE {
        DropZone::Snap(Side::Left)
    } else if pointer.x >= area.right() - EDGE_ZONE {
        DropZone::Snap(Side::Right)
    } else {
        DropZone::None
    }
}

/// The rectangle a window snapped to `side` fills. With an odd width the
/// right half gets the extra column, so the two halves always meet exactly.
pub fn snap_rect(side: Side, area: Rect) -> Rect {
    let left_w = area.w / 2;
    match side {
        Side::Left => Rect::new(area.x, area.y, left_w, area.h),
        Side::Right => Rect::new(area.x + left_w, area.y, area.w - left_w, area.h),
    }
}

/// True if a window with minimum size `min` may be given `rect`.
pub fn fits(min: Size, rect: Rect) -> bool {
    rect.size().at_least(min)
}

/// The drop zone actually offered for a window: zones it would not fit are
/// treated as no zone, so no preview is shown and nothing changes on release.
pub fn usable_drop_zone(pointer: Point, area: Rect, min: Size) -> DropZone {
    match drop_zone(pointer, area) {
        DropZone::Snap(side) if !fits(min, snap_rect(side, area)) => DropZone::None,
        DropZone::Maximize if !fits(min, area) => DropZone::None,
        zone => zone,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect::new(0, 32, 1366, 736);

    #[test]
    fn zones_at_the_edges() {
        assert_eq!(drop_zone(Point::new(600, 0), AREA), DropZone::Maximize);
        assert_eq!(drop_zone(Point::new(600, 39), AREA), DropZone::Maximize);
        assert_eq!(drop_zone(Point::new(600, 40), AREA), DropZone::None);
        assert_eq!(
            drop_zone(Point::new(0, 300), AREA),
            DropZone::Snap(Side::Left)
        );
        assert_eq!(
            drop_zone(Point::new(7, 300), AREA),
            DropZone::Snap(Side::Left)
        );
        assert_eq!(drop_zone(Point::new(8, 300), AREA), DropZone::None);
        assert_eq!(
            drop_zone(Point::new(1365, 300), AREA),
            DropZone::Snap(Side::Right)
        );
        assert_eq!(
            drop_zone(Point::new(1358, 300), AREA),
            DropZone::Snap(Side::Right)
        );
        assert_eq!(drop_zone(Point::new(1357, 300), AREA), DropZone::None);
    }

    #[test]
    fn a_corner_prefers_maximize() {
        assert_eq!(drop_zone(Point::new(0, 0), AREA), DropZone::Maximize);
    }

    #[test]
    fn halves_meet_exactly_on_odd_widths() {
        let area = Rect::new(0, 0, 1365, 700);
        let left = snap_rect(Side::Left, area);
        let right = snap_rect(Side::Right, area);
        assert_eq!(left.right(), right.x);
        assert_eq!(left.w + right.w, area.w);
        assert_eq!(right.right(), area.right());
        assert_eq!(left.h, area.h);
    }

    #[test]
    fn halves_respect_an_offset_area() {
        let area = Rect::new(1920, 32, 1000, 500);
        assert_eq!(snap_rect(Side::Left, area), Rect::new(1920, 32, 500, 500));
        assert_eq!(snap_rect(Side::Right, area), Rect::new(2420, 32, 500, 500));
    }

    #[test]
    fn wide_minimum_refuses_half_snap_but_allows_maximize() {
        // A window needing 800 points cannot fit half of a 1366-wide screen.
        let min = Size::new(800, 400);
        assert_eq!(
            usable_drop_zone(Point::new(0, 300), AREA, min),
            DropZone::None
        );
        assert_eq!(
            usable_drop_zone(Point::new(1365, 300), AREA, min),
            DropZone::None
        );
        assert_eq!(
            usable_drop_zone(Point::new(600, 0), AREA, min),
            DropZone::Maximize
        );
    }

    #[test]
    fn small_minimum_allows_everything() {
        let min = Size::new(300, 200);
        assert_eq!(
            usable_drop_zone(Point::new(0, 300), AREA, min),
            DropZone::Snap(Side::Left)
        );
    }

    #[test]
    fn huge_minimum_refuses_even_maximize() {
        let min = Size::new(2000, 2000);
        assert_eq!(
            usable_drop_zone(Point::new(600, 0), AREA, min),
            DropZone::None
        );
    }
}
