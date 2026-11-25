//! Three-finger swipes (blueprint 4.5, and your answer after Milestone 14):
//! left or right changes desktop, up arranges the windows into tiles, down
//! minimizes them all.

/// How far (in touchpad points) the fingers must travel.
pub const SWIPE_DISTANCE: f64 = 120.0;

/// What a finished swipe asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwipeResult {
    /// Fingers moved left: show the desktop to the right.
    Next,
    /// Fingers moved right: show the desktop to the left.
    Previous,
    /// Fingers moved up: arrange the windows into tiles.
    Up,
    /// Fingers moved down: minimize every window.
    Down,
    None,
}

/// Adds up the movement of one swipe from start to end.
#[derive(Debug, Default)]
pub struct SwipeTracker {
    active: bool,
    dx: f64,
    dy: f64,
}

impl SwipeTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Only three-finger swipes switch desktops; others are left to apps.
    pub fn begin(&mut self, fingers: u32) -> bool {
        self.active = fingers == 3;
        self.dx = 0.0;
        self.dy = 0.0;
        self.active
    }

    pub fn update(&mut self, dx: f64, dy: f64) {
        if self.active {
            self.dx += dx;
            self.dy += dy;
        }
    }

    /// `cancelled` is true when the fingers were lifted in a way libinput
    /// reports as cancelled; then nothing happens.
    pub fn end(&mut self, cancelled: bool) -> SwipeResult {
        let was_active = std::mem::take(&mut self.active);
        if !was_active || cancelled {
            return SwipeResult::None;
        }
        // Mostly in one direction, and far enough that way.
        if self.dx.abs() >= self.dy.abs() {
            if self.dx.abs() < SWIPE_DISTANCE {
                SwipeResult::None
            } else if self.dx < 0.0 {
                SwipeResult::Next
            } else {
                SwipeResult::Previous
            }
        } else if self.dy.abs() < SWIPE_DISTANCE {
            SwipeResult::None
        } else if self.dy < 0.0 {
            // Touchpads count down as positive: negative is up.
            SwipeResult::Up
        } else {
            SwipeResult::Down
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swipe(fingers: u32, moves: &[(f64, f64)], cancelled: bool) -> SwipeResult {
        let mut t = SwipeTracker::new();
        t.begin(fingers);
        for (dx, dy) in moves {
            t.update(*dx, *dy);
        }
        t.end(cancelled)
    }

    #[test]
    fn left_and_right() {
        assert_eq!(
            swipe(3, &[(-80.0, 2.0), (-60.0, 0.0)], false),
            SwipeResult::Next
        );
        assert_eq!(
            swipe(3, &[(70.0, 0.0), (70.0, -5.0)], false),
            SwipeResult::Previous
        );
    }

    #[test]
    fn up_and_down() {
        assert_eq!(
            swipe(3, &[(5.0, -90.0), (0.0, -60.0)], false),
            SwipeResult::Up
        );
        assert_eq!(swipe(3, &[(-10.0, 140.0)], false), SwipeResult::Down);
        // Mostly up, though a little sideways too.
        assert_eq!(swipe(3, &[(-150.0, -200.0)], false), SwipeResult::Up);
    }

    #[test]
    fn too_short_does_nothing() {
        assert_eq!(swipe(3, &[(-100.0, 0.0)], false), SwipeResult::None);
        assert_eq!(swipe(3, &[(0.0, -100.0)], false), SwipeResult::None);
    }

    #[test]
    fn other_finger_counts_and_cancel_do_nothing() {
        assert_eq!(swipe(2, &[(-300.0, 0.0)], false), SwipeResult::None);
        assert_eq!(swipe(4, &[(-300.0, 0.0)], false), SwipeResult::None);
        assert_eq!(swipe(3, &[(-300.0, 0.0)], true), SwipeResult::None);
    }

    #[test]
    fn end_without_begin_does_nothing() {
        let mut t = SwipeTracker::new();
        t.update(-500.0, 0.0);
        assert_eq!(t.end(false), SwipeResult::None);
    }
}
