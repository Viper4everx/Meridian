//! The desktop pills' state: which is current, how many, and which are
//! pulsing because a window just arrived. Pure logic, tested below.

use std::time::{Duration, Instant};

/// How long a pulse lasts.
pub const PULSE: Duration = Duration::from_millis(900);

#[derive(Debug, Clone)]
pub struct Pills {
    pub current: u8,
    pub count: u8,
    pulses: Vec<(u8, Instant)>,
}

impl Default for Pills {
    /// Until the compositor answers: three desktops, the first showing.
    fn default() -> Self {
        Self {
            current: 1,
            count: 3,
            pulses: Vec::new(),
        }
    }
}

impl Pills {
    pub fn set(&mut self, current: u8, count: u8) {
        self.count = count.clamp(1, 9);
        self.current = current.clamp(1, self.count);
        let count = self.count;
        self.pulses.retain(|(d, _)| *d <= count);
    }

    /// A window arrived on `desktop`: its pill pulses.
    pub fn arrived(&mut self, desktop: u8, now: Instant) {
        if (1..=self.count).contains(&desktop) {
            self.pulses.retain(|(d, _)| *d != desktop);
            self.pulses.push((desktop, now));
        }
    }

    /// How strongly a pill glows right now, 0 to 1: rises and falls once.
    pub fn glow(&self, desktop: u8, now: Instant) -> f32 {
        self.pulses
            .iter()
            .filter(|(d, _)| *d == desktop)
            .map(|(_, start)| {
                let t = now.saturating_duration_since(*start).as_secs_f32() / PULSE.as_secs_f32();
                if t < 1.0 {
                    (t * std::f32::consts::PI).sin()
                } else {
                    0.0
                }
            })
            .fold(0.0, f32::max)
    }

    /// Is any pill still pulsing? Forgets pulses that have ended.
    pub fn animating(&mut self, now: Instant) -> bool {
        self.pulses
            .retain(|(_, start)| now.saturating_duration_since(*start) < PULSE);
        !self.pulses.is_empty()
    }

    /// The pills in screen order: 1, 2, 3... (reversed for right-to-left
    /// languages), each with whether it is the current one.
    pub fn in_order(&self, rtl: bool) -> Vec<(u8, bool)> {
        let mut pills: Vec<(u8, bool)> = (1..=self.count).map(|d| (d, d == self.current)).collect();
        if rtl {
            pills.reverse();
        }
        pills
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_compositor() {
        let mut p = Pills::default();
        p.set(2, 4);
        assert_eq!(
            p.in_order(false),
            vec![(1, false), (2, true), (3, false), (4, false)]
        );
        assert_eq!(p.in_order(true).first(), Some(&(4, false)));
        // Fewer desktops than the current number: stays in range.
        p.set(4, 2);
        assert_eq!((p.current, p.count), (2, 2));
    }

    #[test]
    fn a_pulse_rises_falls_and_ends() {
        let mut p = Pills::default();
        let start = Instant::now();
        p.arrived(2, start);
        assert!(p.glow(2, start) < 0.05);
        assert!(p.glow(2, start + PULSE / 2) > 0.95);
        assert_eq!(p.glow(1, start + PULSE / 2), 0.0);
        assert!(p.animating(start + PULSE / 2));
        assert!(!p.animating(start + PULSE));
        assert_eq!(p.glow(2, start + PULSE), 0.0);
    }

    #[test]
    fn pulses_for_missing_desktops_are_ignored() {
        let mut p = Pills::default();
        let now = Instant::now();
        p.arrived(7, now);
        assert!(!p.animating(now));
        p.arrived(3, now);
        p.set(1, 2);
        assert!(!p.animating(now));
    }
}
