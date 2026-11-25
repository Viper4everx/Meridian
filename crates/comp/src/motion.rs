//! Smooth motion (the visual pass, decision D29): menus, panels, the
//! drawer, Search and notification cards fade in and slide a few points
//! into place when they open, over about 0.15 s. Drawn here, once, for
//! every program. Settings → Display → Reduce motion turns it off.

// Wayland object IDs are the usual key for per-surface data; the part of
// them that can change (whether the object is still alive) doesn't take
// part in comparing or hashing.
#![allow(clippy::mutable_key_type)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use smithay::reexports::wayland_server::backend::ObjectId;

/// How long opening takes.
pub const DURATION: Duration = Duration::from_millis(150);
/// How far (in points) a panel slides down into place.
pub const SLIDE: f64 = 8.0;

/// Which layer surfaces move when they open: the passing ones (menus,
/// panels, the drawer, Search, cards, dialogs), not the top bar, the window
/// switcher's button, the screenshot overlay or the wallpaper.
pub fn animates(namespace: &str) -> bool {
    namespace.ends_with("-panel")
        || matches!(
            namespace,
            "meridian-drawer"
                | "meridian-search"
                | "meridian-desktop-menu"
                | "meridian-notification-cards"
                | "meridian-live-notice"
                | "meridian-remote-help"
        )
}

/// Ease-out (cubic): quick at first, settling gently.
pub fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Opacity (0 to 1) and how far above its place (points) a surface is,
/// `elapsed` after it appeared.
pub fn appear(elapsed: Duration) -> (f32, f64) {
    let p = ease(elapsed.as_secs_f64() / DURATION.as_secs_f64());
    (p as f32, -SLIDE * (1.0 - p))
}

/// The surfaces opening right now. A surface's clock starts when it is
/// first drawn with a picture (its program may take a moment to send one
/// after the surface is made).
#[derive(Debug, Default)]
pub struct Motion {
    started: RefCell<HashMap<ObjectId, Option<Instant>>>,
    /// Settings → Display → Reduce motion.
    pub reduce: bool,
}

impl Motion {
    /// A surface was made.
    pub fn opened(&mut self, id: ObjectId, namespace: &str) {
        if !self.reduce && animates(namespace) {
            self.started.borrow_mut().insert(id, None);
        }
    }

    /// Opacity and offset for a surface being drawn now (fully shown if it
    /// isn't opening). Starts its clock on the first drawing.
    pub fn state(&self, id: &ObjectId, now: Instant) -> (f32, f64) {
        let mut started = self.started.borrow_mut();
        match started.get_mut(id) {
            Some(start) => appear(now.saturating_duration_since(*start.get_or_insert(now))),
            None => (1.0, 0.0),
        }
    }

    /// Forgets finished surfaces; true while something is still opening or
    /// waiting for its first picture (the screen must keep redrawing).
    pub fn tidy(&mut self, now: Instant) -> bool {
        let started = self.started.get_mut();
        started
            .retain(|_, start| start.is_none_or(|s| now.saturating_duration_since(s) < DURATION));
        started.values().any(Option::is_some)
    }

    pub fn closed(&mut self, id: &ObjectId) {
        self.started.get_mut().remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_surfaces_move() {
        assert!(animates("meridian-wifi-panel"));
        assert!(animates("meridian-drawer"));
        assert!(animates("meridian-search"));
        assert!(!animates("meridian-top-bar"));
        assert!(!animates("meridian-switcher"));
        assert!(!animates("meridian-screenshot"));
    }

    #[test]
    fn opening_fades_in_and_slides_down() {
        let (a0, y0) = appear(Duration::ZERO);
        assert_eq!(a0, 0.0);
        assert!((y0 + SLIDE).abs() < 1e-9);
        let (a_mid, y_mid) = appear(Duration::from_millis(75));
        assert!(a_mid > 0.8 && a_mid < 1.0, "{a_mid}");
        assert!(y_mid < 0.0 && y_mid > -2.0);
        assert_eq!(appear(DURATION), (1.0, 0.0));
        assert_eq!(appear(Duration::from_secs(2)), (1.0, 0.0));
    }

    #[test]
    fn eases_out() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert!(ease(0.5) > 0.5);
    }
}
