//! The Super key: a tap on its own versus a combination.
//!
//! Blueprint 4.4: pressing and releasing Super alone opens the All apps
//! drawer; pressing it again closes it. Super combinations (Super+L, Super+
//! arrows) must keep working. So Super counts as a "tap" only if nothing else
//! happened while it was held, and it was let go fairly quickly (holding it
//! for a long time and letting go is not a tap).

/// A tap must be released within this many milliseconds.
pub const TAP_LIMIT_MS: u32 = 600;

/// What releasing Super means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuperEvent {
    /// Super was tapped on its own: toggle the All apps drawer.
    Tap,
    /// Super was part of a combination, held too long, or not held at all.
    None,
}

/// Rust concept: a small "state machine". The enum lists every situation the
/// key can be in, and each method moves from one situation to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum State {
    #[default]
    Up,
    /// Held since this time (milliseconds), nothing else pressed yet.
    Held { since_ms: u32 },
    /// Held, but another key or button was pressed: not a tap any more.
    Used,
}

#[derive(Debug, Default)]
pub struct SuperKey {
    state: State,
}

impl SuperKey {
    pub fn new() -> Self {
        Self::default()
    }

    /// Super went down at `now_ms`. Key repeat (a second press while held) is
    /// ignored.
    pub fn press(&mut self, now_ms: u32) {
        if self.state == State::Up {
            self.state = State::Held { since_ms: now_ms };
        }
    }

    /// Any other key, mouse button, scroll or gesture while Super is held.
    pub fn other_input(&mut self) {
        if let State::Held { .. } = self.state {
            self.state = State::Used;
        }
    }

    /// Super went up at `now_ms`.
    pub fn release(&mut self, now_ms: u32) -> SuperEvent {
        let event = match self.state {
            // `wrapping_sub` because the input clock is a u32 that wraps
            // around after about 49 days.
            State::Held { since_ms } if now_ms.wrapping_sub(since_ms) <= TAP_LIMIT_MS => {
                SuperEvent::Tap
            }
            _ => SuperEvent::None,
        };
        self.state = State::Up;
        event
    }

    /// True while Super is held down.
    pub fn is_held(&self) -> bool {
        self.state != State::Up
    }

    /// Forget everything, for example when the screen locks while Super is
    /// held (its release would never arrive).
    pub fn reset(&mut self) {
        self.state = State::Up;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_tap() {
        let mut key = SuperKey::new();
        key.press(1000);
        assert!(key.is_held());
        assert_eq!(key.release(1100), SuperEvent::Tap);
        assert!(!key.is_held());
    }

    #[test]
    fn a_combination_is_not_a_tap() {
        let mut key = SuperKey::new();
        key.press(1000);
        key.other_input(); // for example L, for Super+L
        assert_eq!(key.release(1050), SuperEvent::None);
    }

    #[test]
    fn holding_too_long_is_not_a_tap() {
        let mut key = SuperKey::new();
        key.press(1000);
        assert_eq!(key.release(1000 + TAP_LIMIT_MS + 1), SuperEvent::None);
        key.press(2000);
        assert_eq!(key.release(2000 + TAP_LIMIT_MS), SuperEvent::Tap);
    }

    #[test]
    fn key_repeat_does_not_restart_the_timer() {
        let mut key = SuperKey::new();
        key.press(1000);
        key.press(1500); // repeat while held
        assert_eq!(key.release(1700), SuperEvent::None);
    }

    #[test]
    fn other_input_without_super_changes_nothing() {
        let mut key = SuperKey::new();
        key.other_input();
        key.press(10);
        assert_eq!(key.release(20), SuperEvent::Tap);
    }

    #[test]
    fn release_without_press_is_nothing() {
        let mut key = SuperKey::new();
        assert_eq!(key.release(5), SuperEvent::None);
    }

    #[test]
    fn the_clock_wrapping_around_is_handled() {
        let mut key = SuperKey::new();
        key.press(u32::MAX - 50);
        assert_eq!(key.release(49), SuperEvent::Tap);
    }

    #[test]
    fn reset_forgets_a_held_key() {
        let mut key = SuperKey::new();
        key.press(0);
        key.reset();
        assert!(!key.is_held());
        assert_eq!(key.release(10), SuperEvent::None);
    }
}
