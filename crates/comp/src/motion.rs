//! Smooth motion (the visual pass, decision D29): menus, panels, the
//! drawer, Search and notification cards fade in and slide a few points
//! into place when they open, over about 0.15 s. Drawn here, once, for
//! every program. Settings → Display → Reduce motion turns it off.
//!
//! Also (your request): they fade out and slide back up when they close,
//! and windows fade in when they open. A panel's program is gone once it
//! closes, so the last picture drawn of each panel is kept (a "snapshot")
//! and that picture fades out.

// Wayland object IDs are the usual key for per-surface data; the part of
// them that can change (whether the object is still alive) doesn't take
// part in comparing or hashing.
#![allow(clippy::mutable_key_type)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use smithay::backend::renderer::element::Id;
use smithay::backend::renderer::gles::GlesTexture;
use smithay::backend::renderer::utils::SurfaceView;
use smithay::reexports::wayland_server::backend::ObjectId;
use smithay::utils::{Logical, Point, Transform};
use smithay::wayland::shell::wlr_layer::Layer;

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

/// The media shelf (D104) drops from the top bar with a gentle spring:
/// longer, further, and a touch past its place before it settles.
pub const DROP_OPEN: Duration = Duration::from_millis(420);
pub const DROP_CLOSE: Duration = Duration::from_millis(280);
pub const DROP_SLIDE: f64 = 24.0;

/// How a surface moves: like every panel, or the media shelf's drop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    Plain,
    Drop,
}

impl Curve {
    pub fn of(namespace: &str) -> Curve {
        if matches!(namespace, "meridian-media-panel" | "meridian-media-full-panel") {
            Curve::Drop
        } else {
            Curve::Plain
        }
    }

    fn opening(self) -> Duration {
        match self {
            Curve::Plain => DURATION,
            Curve::Drop => DROP_OPEN,
        }
    }

    fn closing(self) -> Duration {
        match self {
            Curve::Plain => DURATION,
            Curve::Drop => DROP_CLOSE,
        }
    }

    /// Opacity and offset `elapsed` after opening.
    pub fn appear(self, elapsed: Duration) -> (f32, f64) {
        match self {
            Curve::Plain => appear(elapsed),
            Curve::Drop => {
                let t = elapsed.as_secs_f64() / DROP_OPEN.as_secs_f64();
                // Fully seen early; the slide carries on.
                let alpha = ease((t * 2.5).min(1.0)) as f32;
                (alpha, -DROP_SLIDE * (1.0 - spring(t)))
            }
        }
    }

    /// Opacity and offset `elapsed` after closing.
    pub fn disappear(self, elapsed: Duration) -> (f32, f64) {
        match self {
            Curve::Plain => disappear(elapsed),
            Curve::Drop => {
                let t = (elapsed.as_secs_f64() / DROP_CLOSE.as_secs_f64()).clamp(0.0, 1.0);
                // Ease-in: it gathers speed going back up.
                let p = t * t;
                ((1.0 - p) as f32, -DROP_SLIDE * p)
            }
        }
    }
}

/// A soft spring (ease-out-back): from 0 to 1, a little past 1 near the
/// end, settling on 1.
pub fn spring(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    const C1: f64 = 1.2;
    const C3: f64 = C1 + 1.0;
    1.0 + C3 * (t - 1.0).powi(3) + C1 * (t - 1.0).powi(2)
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

/// Opacity (1 to 0) and how far above its place (points) a closing panel
/// is, `elapsed` after it closed: it fades out and slides back up.
pub fn disappear(elapsed: Duration) -> (f32, f64) {
    let p = ease(elapsed.as_secs_f64() / DURATION.as_secs_f64());
    ((1.0 - p) as f32, -SLIDE * p)
}

/// The last picture drawn of a panel, kept so it can fade out after its
/// program closed it.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub texture: GlesTexture,
    pub view: SurfaceView,
    pub scale: i32,
    pub transform: Transform,
    /// The panel's top-left corner on its screen.
    pub at: Point<i32, Logical>,
    /// Its screen's name.
    pub output: String,
    pub layer: Layer,
    /// Its shadow's box (x, y, width, height), if it has one.
    pub shadow: Option<(i32, i32, i32, i32)>,
    /// How it moves.
    pub curve: Curve,
}

/// A closed panel fading out.
#[derive(Debug, Clone)]
pub struct Ghost {
    pub snapshot: Snapshot,
    /// Kept the same on every frame, so only what changes is redrawn.
    pub id: Id,
    /// The closed panel's surface (its shadow is kept under this name).
    pub key: ObjectId,
    pub start: Instant,
}

/// The surfaces opening right now. A surface's clock starts when it is
/// first drawn with a picture (its program may take a moment to send one
/// after the surface is made).
#[derive(Debug, Default)]
pub struct Motion {
    started: RefCell<HashMap<ObjectId, (Option<Instant>, Curve)>>,
    /// Each open panel's last picture.
    pictures: RefCell<HashMap<ObjectId, Snapshot>>,
    /// Closed panels fading out.
    pub ghosts: Vec<Ghost>,
    /// Ghosts that finished: their shadows can be forgotten.
    pub ended: Vec<ObjectId>,
    /// Settings → Display → Reduce motion.
    pub reduce: bool,
}

impl Motion {
    /// A surface was made.
    ///
    /// A panel that opens while another is still fading out is a switch
    /// (gliding along the top bar, D103): as in GNOME the new one is shown
    /// at once and the old one goes at once, instead of two panels fading
    /// and sliding over each other.
    pub fn opened(&mut self, id: ObjectId, namespace: &str) {
        if self.reduce || !animates(namespace) {
            return;
        }
        if namespace.ends_with("-panel") && !self.ghosts.is_empty() {
            for ghost in self.ghosts.drain(..) {
                self.ended.push(ghost.key);
            }
            return;
        }
        self.started
            .borrow_mut()
            .insert(id, (None, Curve::of(namespace)));
    }


    /// A window was opened: it fades in.
    pub fn window_opened(&mut self, id: ObjectId) {
        if !self.reduce {
            self.started.get_mut().insert(id, (None, Curve::Plain));
        }
    }

    /// The picture just drawn of a panel that fades out when it closes.
    pub fn remember(&self, id: ObjectId, snapshot: Snapshot) {
        if !self.reduce {
            self.pictures.borrow_mut().insert(id, snapshot);
        }
    }

    /// Opacity and offset for a surface being drawn now (fully shown if it
    /// isn't opening). Starts its clock on the first drawing.
    pub fn state(&self, id: &ObjectId, now: Instant) -> (f32, f64) {
        let mut started = self.started.borrow_mut();
        match started.get_mut(id) {
            Some((start, curve)) => {
                curve.appear(now.saturating_duration_since(*start.get_or_insert(now)))
            }
            None => (1.0, 0.0),
        }
    }

    /// Forgets finished surfaces; true while something is still opening or
    /// waiting for its first picture (the screen must keep redrawing).
    pub fn tidy(&mut self, now: Instant) -> bool {
        let started = self.started.get_mut();
        started
            .retain(|_, (start, curve)| {
                start.is_none_or(|s| now.saturating_duration_since(s) < curve.opening())
            });
        let opening = started.values().any(|(s, _)| s.is_some());
        let ended = &mut self.ended;
        self.ghosts.retain(|g| {
            let going = now.saturating_duration_since(g.start) < g.snapshot.curve.closing();
            if !going {
                ended.push(g.key.clone());
            }
            going
        });
        opening || !self.ghosts.is_empty()
    }

    /// A surface closed. A panel's last picture starts fading out.
    pub fn closed(&mut self, id: &ObjectId) {
        self.started.get_mut().remove(id);
        if let Some(snapshot) = self.pictures.get_mut().remove(id) {
            if !self.reduce {
                self.ghosts.push(Ghost {
                    snapshot,
                    id: Id::new(),
                    key: id.clone(),
                    start: Instant::now(),
                });
            }
        }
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
    fn closing_fades_out_and_slides_up() {
        assert_eq!(disappear(Duration::ZERO), (1.0, 0.0));
        let (a_mid, y_mid) = disappear(Duration::from_millis(75));
        assert!(a_mid > 0.0 && a_mid < 0.2, "{a_mid}");
        assert!(y_mid < -6.0 && y_mid > -SLIDE);
        let (a_end, y_end) = disappear(DURATION);
        assert_eq!(a_end, 0.0);
        assert!((y_end + SLIDE).abs() < 1e-9);
    }

    #[test]
    fn the_media_shelf_springs_into_place() {
        let (a0, y0) = Curve::Drop.appear(Duration::ZERO);
        assert_eq!(a0, 0.0);
        assert!((y0 + DROP_SLIDE).abs() < 1e-9);
        // A little past its place near the end, then settled.
        let (_, y_late) = Curve::Drop.appear(Duration::from_millis(300));
        assert!(y_late > 0.0, "{y_late}");
        assert_eq!(Curve::Drop.appear(DROP_OPEN), (1.0, 0.0));
        assert_eq!(Curve::Drop.disappear(DROP_CLOSE).0, 0.0);
        assert_eq!(Curve::of("meridian-media-panel"), Curve::Drop);
        assert_eq!(Curve::of("meridian-status-panel"), Curve::Plain);
    }

    #[test]
    fn eases_out() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert!(ease(0.5) > 0.5);
    }
}
