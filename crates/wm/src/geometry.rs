//! Points, sizes and rectangles in screen points.
//!
//! These are deliberately our own tiny types instead of Smithay's, so this
//! crate does not depend on any graphics library and can be tested alone.
//! The compositor converts at the boundary.

/// A position. `x` grows to the right, `y` grows downward, like on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// A width and height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}

/// A rectangle: top-left corner plus size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

impl Size {
    pub const fn new(w: i32, h: i32) -> Self {
        Self { w, h }
    }

    /// The larger width and the larger height of two sizes.
    pub fn max(self, other: Size) -> Size {
        Size::new(self.w.max(other.w), self.h.max(other.h))
    }

    /// The smaller width and the smaller height of two sizes.
    pub fn min(self, other: Size) -> Size {
        Size::new(self.w.min(other.w), self.h.min(other.h))
    }

    /// True if this size is at least `min` in both directions.
    pub fn at_least(self, min: Size) -> bool {
        self.w >= min.w && self.h >= min.h
    }
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn from_parts(at: Point, size: Size) -> Self {
        Self::new(at.x, at.y, size.w, size.h)
    }

    pub fn origin(self) -> Point {
        Point::new(self.x, self.y)
    }

    pub fn size(self) -> Size {
        Size::new(self.w, self.h)
    }

    /// One past the last column (x + width).
    pub fn right(self) -> i32 {
        self.x.saturating_add(self.w)
    }

    /// One past the last row (y + height).
    pub fn bottom(self) -> i32 {
        self.y.saturating_add(self.h)
    }

    pub fn center(self) -> Point {
        Point::new(self.x + self.w / 2, self.y + self.h / 2)
    }

    pub fn contains(self, p: Point) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }

    /// The same rectangle with its top-left corner at `at`.
    /// Is `other` entirely inside this rectangle?
    pub fn contains_rect(self, other: Rect) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }

    pub fn moved_to(self, at: Point) -> Rect {
        Rect::new(at.x, at.y, self.w, self.h)
    }

    /// A rectangle of `size` centered inside this one.
    pub fn centered(self, size: Size) -> Rect {
        Rect::new(
            self.x + (self.w - size.w) / 2,
            self.y + (self.h - size.h) / 2,
            size.w,
            size.h,
        )
    }

    /// Shrinks the rectangle by `by` on every side.
    pub fn inset(self, by: i32) -> Rect {
        Rect::new(
            self.x + by,
            self.y + by,
            (self.w - 2 * by).max(0),
            (self.h - 2 * by).max(0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_and_center() {
        let r = Rect::new(10, 20, 100, 50);
        assert_eq!(r.right(), 110);
        assert_eq!(r.bottom(), 70);
        assert_eq!(r.center(), Point::new(60, 45));
    }

    #[test]
    fn contains_is_half_open() {
        let r = Rect::new(0, 0, 10, 10);
        assert!(r.contains(Point::new(0, 0)));
        assert!(r.contains(Point::new(9, 9)));
        assert!(!r.contains(Point::new(10, 5)));
        assert!(!r.contains(Point::new(5, 10)));
        assert!(!r.contains(Point::new(-1, 5)));
    }

    #[test]
    fn centered_and_inset() {
        let area = Rect::new(0, 32, 1000, 600);
        assert_eq!(
            area.centered(Size::new(400, 200)),
            Rect::new(300, 232, 400, 200)
        );
        assert_eq!(Rect::new(0, 0, 10, 10).inset(2), Rect::new(2, 2, 6, 6));
        // Never negative, even when insetting too far.
        assert_eq!(Rect::new(0, 0, 3, 3).inset(5).size(), Size::new(0, 0));
    }

    #[test]
    fn size_comparisons() {
        let a = Size::new(300, 100);
        let b = Size::new(200, 400);
        assert_eq!(a.max(b), Size::new(300, 400));
        assert_eq!(a.min(b), Size::new(200, 100));
        assert!(a.at_least(Size::new(300, 100)));
        assert!(!a.at_least(Size::new(301, 1)));
    }

    #[test]
    fn edges_do_not_overflow() {
        let r = Rect::new(i32::MAX - 1, i32::MAX - 1, 100, 100);
        assert_eq!(r.right(), i32::MAX);
        assert_eq!(r.bottom(), i32::MAX);
    }
}
