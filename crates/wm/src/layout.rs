//! Where every window is, on which desktop, and which one has focus.
//!
//! All rectangles here are window *frames*: the whole window including
//! Meridian's title bar. The compositor works out the app's own area inside.

use crate::error::WmError;
use crate::geometry::{Point, Rect, Size};
use crate::snapping::{fits, snap_rect, Side};

/// The smallest frame Meridian allows for any window, even if the app asks
/// for less. Large enough for a title bar with its buttons and a few words.
pub const MIN_FRAME: Size = Size::new(240, 140);

/// How much of a window's title bar must stay on screen when it is dragged,
/// so it can always be grabbed again.
pub const KEEP_VISIBLE: i32 = 64;

/// New windows open a little lower and to the right of the previous one, so
/// they never hide each other exactly.
const CASCADE_STEP: i32 = 28;

/// Desktops are numbered 1 to 9, as on the top bar pills.
pub type DesktopIndex = u8;
pub const DEFAULT_DESKTOPS: u8 = 3;
pub const MAX_DESKTOPS: u8 = 9;

/// A window's identity. The compositor keeps a map from these to its own
/// window objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(u64);

impl WindowId {
    /// The number behind the id, for passing to other programs (the Send to
    /// desktop menu).
    pub fn raw(self) -> u64 {
        self.0
    }

    pub fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

/// How a window is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Floating,
    Snapped(Side),
    Maximized,
    /// The whole screen, top bar included, no title bar (a video, a game,
    /// a presentation). The app asks for it (Milestone 9).
    FullScreen,
}

/// One window as the rules see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowRecord {
    pub id: WindowId,
    pub desktop: DesktopIndex,
    pub frame: Rect,
    /// The floating rectangle to go back to after maximizing or snapping.
    pub restore: Rect,
    pub placement: Placement,
    /// The larger of the app's own minimum and [`MIN_FRAME`].
    pub min_size: Size,
    pub minimized: bool,
    /// The window this one belongs to (a dialog's main window). A dialog
    /// always stays above its window, on the same desktop.
    pub parent: Option<WindowId>,
    /// While full screen: the placement to go back to.
    pub before_full_screen: Option<Placement>,
}

/// Which edges a resize moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Edges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

#[derive(Debug)]
pub struct Layout {
    /// Every window, bottom of the pile first, top last.
    windows: Vec<WindowRecord>,
    desktops: u8,
    current: DesktopIndex,
    next_id: u64,
    cascade: i32,
    /// "Show desktop": the desktop and the windows it hid, bottom first.
    shown: Option<(DesktopIndex, Vec<WindowId>)>,
}

impl Layout {
    pub fn new(desktops: u8) -> Result<Self, WmError> {
        check_count(desktops)?;
        Ok(Self {
            windows: Vec::new(),
            desktops,
            current: 1,
            next_id: 1,
            cascade: 0,
            shown: None,
        })
    }

    pub fn desktop_count(&self) -> u8 {
        self.desktops
    }

    pub fn current_desktop(&self) -> DesktopIndex {
        self.current
    }

    pub fn get(&self, id: WindowId) -> Option<&WindowRecord> {
        self.windows.iter().find(|w| w.id == id)
    }

    fn get_mut(&mut self, id: WindowId) -> Result<&mut WindowRecord, WmError> {
        self.windows
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or(WmError::NoSuchWindow)
    }

    /// Windows on the current desktop that are not minimized, bottom first.
    pub fn visible(&self) -> impl Iterator<Item = &WindowRecord> {
        let current = self.current;
        self.windows
            .iter()
            .filter(move |w| w.desktop == current && !w.minimized)
    }

    /// The window with keyboard focus: the top visible window.
    pub fn focused(&self) -> Option<WindowId> {
        self.visible().last().map(|w| w.id)
    }

    /// The windows the window switcher lists on `desktop`: in the order they
    /// were opened, minimized ones included, dialogs left out (they come
    /// with their window).
    pub fn listed_on(&self, desktop: DesktopIndex) -> Vec<WindowId> {
        let mut ids: Vec<WindowId> = self
            .windows
            .iter()
            .filter(|w| w.desktop == desktop && w.parent.is_none())
            .map(|w| w.id)
            .collect();
        ids.sort_by_key(|id| id.0);
        ids
    }

    /// Scrolling over the switcher's button: brings the next (`step` > 0) or
    /// previous listed window of the current desktop to the front, wrapping
    /// around. Returns it, or None when nothing is listed.
    pub fn cycle(&mut self, step: i32) -> Option<WindowId> {
        let listed = self.listed_on(self.current);
        if listed.is_empty() {
            return None;
        }
        // Where we are: the focused window, or its main window if a dialog
        // has the focus.
        let mut here = self.focused();
        for _ in 0..self.windows.len() {
            match here.and_then(|id| self.get(id)).and_then(|w| w.parent) {
                Some(parent) => here = Some(parent),
                None => break,
            }
        }
        let len = listed.len() as i32;
        let next = match here.and_then(|h| listed.iter().position(|id| *id == h)) {
            Some(i) => (i as i32 + step.signum()).rem_euclid(len) as usize,
            None if step >= 0 => 0,
            None => listed.len() - 1,
        };
        let id = listed[next];
        self.focus(id).ok()?;
        Some(id)
    }

    /// How many windows each desktop holds, for "Move to desktop" menus.
    pub fn count_on(&self, desktop: DesktopIndex) -> usize {
        self.windows.iter().filter(|w| w.desktop == desktop).count()
    }

    /// A new window opens on the current desktop, on top, with focus.
    ///
    /// `min` is the app's own minimum, `preferred` the size it asks for, and
    /// `area` the usable part of the screen. A window that cannot fit opens
    /// maximized rather than squeezed (blueprint section 3, rule 5).
    pub fn add_window(&mut self, min: Size, preferred: Size, area: Rect) -> WindowId {
        // A new window ends "Show desktop": the hidden windows come back
        // (there is no other way back to them until the window switcher).
        self.show_windows();
        let id = WindowId(self.next_id);
        self.next_id += 1;
        let min_size = min.max(MIN_FRAME);

        // Never larger than 90% of the area unless the minimum demands it.
        let limit = Size::new(area.w * 9 / 10, area.h * 9 / 10);
        let size = preferred.min(limit).max(min_size);
        let fits_area = fits(min_size, area);

        let mut frame = area.centered(size);
        frame.x += self.cascade;
        frame.y += self.cascade;
        self.cascade = (self.cascade + CASCADE_STEP) % (CASCADE_STEP * 6);
        frame = fit_inside(frame, area);

        let (placement, frame) = if !fits_area || size.w > area.w || size.h > area.h {
            (Placement::Maximized, area)
        } else {
            (Placement::Floating, frame)
        };
        self.windows.push(WindowRecord {
            id,
            desktop: self.current,
            frame,
            restore: area.centered(size.min(area.size())),
            placement,
            min_size,
            minimized: false,
            parent: None,
            before_full_screen: None,
        });
        id
    }

    /// Removes a window. Its dialogs now belong to its own parent, if any.
    pub fn remove_window(&mut self, id: WindowId) {
        let parent = self.get(id).and_then(|w| w.parent);
        self.windows.retain(|w| w.id != id);
        for w in &mut self.windows {
            if w.parent == Some(id) {
                w.parent = parent;
            }
        }
    }

    /// Records that `id` is a dialog of `parent` (or of nothing). The dialog
    /// moves to its window's desktop and above it. A parent that is
    /// unknown, or that would make a loop, is ignored.
    pub fn set_parent(&mut self, id: WindowId, parent: Option<WindowId>) -> Result<(), WmError> {
        self.get(id).ok_or(WmError::NoSuchWindow)?;
        let parent = parent.filter(|&p| self.get(p).is_some() && !self.is_within(p, id));
        if self.get(id).is_some_and(|w| w.parent == parent) {
            return Ok(());
        }
        let desktop = parent.and_then(|p| self.get(p)).map(|p| p.desktop);
        let w = self.get_mut(id)?;
        w.parent = parent;
        if let Some(desktop) = desktop {
            w.desktop = desktop;
        }
        if let Some(p) = parent {
            let parent_at = self.windows.iter().position(|w| w.id == p);
            let at = self.windows.iter().position(|w| w.id == id);
            if let (Some(parent_at), Some(at)) = (parent_at, at) {
                if at < parent_at {
                    // Below its window: lift it (and its own dialogs) up.
                    let record = self.windows.remove(at);
                    self.windows.insert(parent_at, record);
                    self.raise_dialogs_of(id);
                }
            }
        }
        Ok(())
    }

    /// True if `id` is `ancestor` or one of its dialogs (at any depth).
    fn is_within(&self, id: WindowId, ancestor: WindowId) -> bool {
        let mut at = Some(id);
        // The depth limit guards against a loop, which set_parent prevents.
        for _ in 0..=self.windows.len() {
            match at {
                Some(w) if w == ancestor => return true,
                Some(w) => at = self.get(w).and_then(|r| r.parent),
                None => return false,
            }
        }
        false
    }

    /// Moves the dialogs of `id` (and theirs) above it, keeping their order.
    fn raise_dialogs_of(&mut self, id: WindowId) {
        let dialogs: Vec<WindowId> = self
            .windows
            .iter()
            .map(|w| w.id)
            .filter(|&w| w != id && self.is_within(w, id))
            .collect();
        if dialogs.is_empty() {
            return;
        }
        let (mut lifted, rest): (Vec<WindowRecord>, Vec<WindowRecord>) = self
            .windows
            .drain(..)
            .partition(|w| dialogs.contains(&w.id));
        self.windows = rest;
        let at = self
            .windows
            .iter()
            .position(|w| w.id == id)
            .map_or(self.windows.len(), |i| i + 1);
        for (offset, mut d) in lifted.drain(..).enumerate() {
            d.minimized = false;
            self.windows.insert(at + offset, d);
        }
    }

    /// The app changed its minimum size. The window grows if it is now too
    /// small; it never shrinks here.
    pub fn set_min_size(&mut self, id: WindowId, min: Size) -> Result<(), WmError> {
        let w = self.get_mut(id)?;
        w.min_size = min.max(MIN_FRAME);
        if !w.frame.size().at_least(w.min_size) {
            let size = w.frame.size().max(w.min_size);
            w.frame = Rect::from_parts(w.frame.origin(), size);
        }
        Ok(())
    }

    /// Brings a window to the top and gives it focus. A window on another
    /// desktop brings that desktop into view (for example when a background
    /// app asks for attention and the person clicks it).
    pub fn focus(&mut self, id: WindowId) -> Result<(), WmError> {
        self.show_windows();
        let index = self
            .windows
            .iter()
            .position(|w| w.id == id)
            .ok_or(WmError::NoSuchWindow)?;
        let mut record = self.windows.remove(index);
        record.minimized = false;
        self.current = record.desktop;
        self.windows.push(record);
        // Its dialogs come along, above it: the top one gets the focus.
        self.raise_dialogs_of(id);
        Ok(())
    }

    pub fn minimize(&mut self, id: WindowId) -> Result<(), WmError> {
        self.get_mut(id)?.minimized = true;
        Ok(())
    }

    pub fn switch_desktop(&mut self, to: DesktopIndex) -> Result<(), WmError> {
        if !(1..=self.desktops).contains(&to) {
            return Err(WmError::NoSuchDesktop(to));
        }
        self.show_windows();
        self.current = to;
        Ok(())
    }

    /// The next desktop to the right, stopping at the last one.
    pub fn next_desktop(&mut self) {
        self.show_windows();
        self.current = (self.current + 1).min(self.desktops);
    }

    /// The next desktop to the left, stopping at the first one.
    pub fn previous_desktop(&mut self) {
        self.show_windows();
        self.current = self.current.saturating_sub(1).max(1);
    }

    /// "Show desktop": hides every window on the current desktop. Returns
    /// false if there was nothing to hide.
    pub fn show_desktop(&mut self) -> bool {
        let hidden: Vec<WindowId> = self.visible().map(|w| w.id).collect();
        if hidden.is_empty() {
            return false;
        }
        for id in &hidden {
            if let Ok(w) = self.get_mut(*id) {
                w.minimized = true;
            }
        }
        self.shown = Some((self.current, hidden));
        true
    }

    /// "Show windows": brings back exactly the windows "Show desktop" hid,
    /// in their stacking order. Does nothing otherwise.
    pub fn show_windows(&mut self) {
        let Some((_, hidden)) = self.shown.take() else {
            return;
        };
        for id in hidden {
            if let Ok(w) = self.get_mut(id) {
                w.minimized = false;
            }
        }
    }

    /// Is the current desktop showing its empty desktop ("Show windows")?
    pub fn desktop_shown(&self) -> bool {
        self.shown.as_ref().is_some_and(|(d, _)| *d == self.current)
    }

    /// "Arrange windows": tiles the current desktop's windows (see
    /// [`crate::arrange`]). They become floating windows in their cells.
    pub fn arrange(&mut self, area: Rect) {
        self.show_windows();
        let ids: Vec<WindowId> = self.visible().map(|w| w.id).collect();
        let mins: Vec<Size> = ids
            .iter()
            .filter_map(|id| self.get(*id).map(|w| w.min_size))
            .collect();
        let cells = crate::arrange::arrangement(&mins, area, crate::arrange::GAP);
        for (id, cell) in ids.into_iter().zip(cells) {
            if let Ok(w) = self.get_mut(id) {
                w.placement = Placement::Floating;
                w.frame = cell;
                w.restore = cell;
            }
        }
    }

    /// Moves a window to another desktop. It keeps its place on screen.
    pub fn send_to_desktop(&mut self, id: WindowId, to: DesktopIndex) -> Result<(), WmError> {
        if !(1..=self.desktops).contains(&to) {
            return Err(WmError::NoSuchDesktop(to));
        }
        self.get_mut(id)?.desktop = to;
        // Dialogs go with their window.
        let dialogs: Vec<WindowId> = self
            .windows
            .iter()
            .map(|w| w.id)
            .filter(|&w| w != id && self.is_within(w, id))
            .collect();
        for w in &mut self.windows {
            if dialogs.contains(&w.id) {
                w.desktop = to;
            }
        }
        Ok(())
    }

    /// Changes the number of desktops (Settings, 1 to 9). Windows on removed
    /// desktops move to the last remaining one, so no window is ever lost.
    pub fn set_desktop_count(&mut self, count: u8) -> Result<(), WmError> {
        check_count(count)?;
        for w in &mut self.windows {
            w.desktop = w.desktop.min(count);
        }
        self.desktops = count;
        self.current = self.current.min(count);
        Ok(())
    }

    /// Moves a floating window so its top-left corner is at `at`, keeping
    /// enough of the title bar on screen to grab it again.
    pub fn move_to(&mut self, id: WindowId, at: Point, area: Rect) -> Result<(), WmError> {
        let w = self.get_mut(id)?;
        let moved = keep_on_screen(w.frame.moved_to(at), area);
        w.frame = moved;
        w.restore = moved;
        w.placement = Placement::Floating;
        Ok(())
    }

    /// Called when someone starts dragging a maximized or snapped window: it
    /// goes back to its floating size, placed so the pointer keeps holding the
    /// title bar at the same relative spot. Returns the new frame.
    pub fn unsnap_for_drag(
        &mut self,
        id: WindowId,
        pointer: Point,
        area: Rect,
    ) -> Result<Rect, WmError> {
        let w = self.get_mut(id)?;
        if w.placement == Placement::Floating {
            return Ok(w.frame);
        }
        let old = w.frame;
        let size = w.restore.size();
        // Same fraction across the title bar as before.
        let fraction = if old.w > 0 {
            f64::from(pointer.x - old.x) / f64::from(old.w)
        } else {
            0.5
        };
        let x = pointer.x - (fraction * f64::from(size.w)).round() as i32;
        let y = pointer.y - (pointer.y - old.y).min(size.h - 1);
        w.frame = keep_on_screen(Rect::from_parts(Point::new(x, y), size), area);
        w.placement = Placement::Floating;
        Ok(w.frame)
    }

    /// Resizes a window from `start` by `delta` on the given edges, never
    /// below its minimum. Returns the new frame.
    pub fn resize(
        &mut self,
        id: WindowId,
        start: Rect,
        edges: Edges,
        delta: Point,
    ) -> Result<Rect, WmError> {
        let w = self.get_mut(id)?;
        let frame = resize_rect(start, edges, delta, w.min_size);
        w.frame = frame;
        w.restore = frame;
        w.placement = Placement::Floating;
        Ok(frame)
    }

    /// The app settled on its own size (apps may round sizes, or refuse
    /// some). The frame takes that size; the edges named in `anchor` (the
    /// ones being dragged) move, the opposite ones stay put. With no anchor
    /// the top-left corner stays put. Placement is unchanged.
    ///
    /// A floating window that was entirely on screen stays entirely on
    /// screen (moved up or left if the app made it bigger), as long as it
    /// fits; one that someone dragged partly off screen is left alone.
    pub fn settle_size(
        &mut self,
        id: WindowId,
        size: Size,
        anchor: Edges,
        area: Rect,
    ) -> Result<Rect, WmError> {
        let w = self.get_mut(id)?;
        let old = w.frame;
        let x = if anchor.left {
            old.right() - size.w
        } else {
            old.x
        };
        let y = if anchor.top {
            old.bottom() - size.h
        } else {
            old.y
        };
        w.frame = Rect::new(x, y, size.w, size.h);
        if w.placement == Placement::Floating {
            if area.contains_rect(old) {
                w.frame = fit_inside(w.frame, area);
            }
            w.restore = w.frame;
        }
        Ok(w.frame)
    }

    /// Maximizes a floating or snapped window; restores a maximized one.
    pub fn toggle_maximize(&mut self, id: WindowId, area: Rect) -> Result<(), WmError> {
        let placement = self.get_mut(id)?.placement;
        if placement == Placement::Maximized {
            self.restore(id, area)
        } else {
            self.maximize(id, area)
        }
    }

    pub fn maximize(&mut self, id: WindowId, area: Rect) -> Result<(), WmError> {
        let w = self.get_mut(id)?;
        if w.placement == Placement::Floating {
            w.restore = w.frame;
        }
        w.frame = area;
        w.placement = Placement::Maximized;
        Ok(())
    }

    /// The app asked for the whole screen (`screen`: the screen itself,
    /// not the area left by the top bar).
    pub fn full_screen(&mut self, id: WindowId, screen: Rect) -> Result<(), WmError> {
        let w = self.get_mut(id)?;
        if w.placement == Placement::FullScreen {
            return Ok(());
        }
        if w.placement == Placement::Floating {
            w.restore = w.frame;
        }
        w.before_full_screen = Some(w.placement);
        w.frame = screen;
        w.placement = Placement::FullScreen;
        w.minimized = false;
        Ok(())
    }

    /// Back from full screen to what the window was before: floating,
    /// maximized or snapped (`area`: the screen minus the top bar).
    pub fn leave_full_screen(&mut self, id: WindowId, area: Rect) -> Result<(), WmError> {
        let w = self.get_mut(id)?;
        if w.placement != Placement::FullScreen {
            return Ok(());
        }
        let (placement, frame) = match w.before_full_screen.take() {
            Some(Placement::Maximized) => (Placement::Maximized, area),
            Some(Placement::Snapped(side)) if fits(w.min_size, snap_rect(side, area)) => {
                (Placement::Snapped(side), snap_rect(side, area))
            }
            _ => (Placement::Floating, keep_on_screen(w.restore, area)),
        };
        w.placement = placement;
        w.frame = frame;
        Ok(())
    }

    /// The full-screen window in front, if the window in front is one.
    pub fn full_screen_in_front(&self) -> Option<WindowId> {
        self.visible()
            .last()
            .filter(|w| w.placement == Placement::FullScreen)
            .map(|w| w.id)
    }

    /// Back to the floating rectangle remembered before maximizing/snapping.
    pub fn restore(&mut self, id: WindowId, area: Rect) -> Result<(), WmError> {
        let w = self.get_mut(id)?;
        if w.placement != Placement::Floating {
            w.frame = keep_on_screen(w.restore, area);
            w.placement = Placement::Floating;
        }
        Ok(())
    }

    /// Fills the left or right half, unless that would make the window
    /// smaller than its minimum; then nothing changes and an error explains.
    pub fn snap(&mut self, id: WindowId, side: Side, area: Rect) -> Result<(), WmError> {
        let target = snap_rect(side, area);
        let w = self.get_mut(id)?;
        if !fits(w.min_size, target) {
            return Err(WmError::TooSmall {
                needed: w.min_size,
                available: target.size(),
            });
        }
        if w.placement == Placement::Floating {
            w.restore = w.frame;
        }
        w.frame = target;
        w.placement = Placement::Snapped(side);
        Ok(())
    }

    /// The screen area changed (resolution, monitor unplugged): maximized and
    /// snapped windows follow it; floating windows are kept reachable.
    pub fn area_changed(&mut self, area: Rect) {
        for w in &mut self.windows {
            w.frame = match w.placement {
                Placement::Maximized => area,
                Placement::Snapped(side) if fits(w.min_size, snap_rect(side, area)) => {
                    snap_rect(side, area)
                }
                Placement::Snapped(_) => {
                    w.placement = Placement::Maximized;
                    area
                }
                Placement::Floating => keep_on_screen(w.frame, area),
                // Follows the screen itself; the compositor sees to it.
                Placement::FullScreen => w.frame,
            };
        }
    }
}

impl Layout {
    /// The screen got smaller in points (a bigger scaling, the visual
    /// pass): like [`Layout::area_changed`], but floating windows are also
    /// made to fit entirely: shrunk if too big (never below their minimum
    /// size) and moved inside.
    pub fn fit_all(&mut self, area: Rect) {
        self.area_changed(area);
        for w in &mut self.windows {
            if w.placement == Placement::Floating {
                let width = w.frame.w.min(area.w).max(w.min_size.w);
                let height = w.frame.h.min(area.h).max(w.min_size.h);
                let sized = Rect::new(w.frame.x, w.frame.y, width, height);
                w.frame = fit_inside(sized, area);
            }
        }
    }
}

fn check_count(count: u8) -> Result<(), WmError> {
    if (1..=MAX_DESKTOPS).contains(&count) {
        Ok(())
    } else {
        Err(WmError::BadDesktopCount(count))
    }
}

/// Moves `frame` so its title bar stays reachable inside `area`: the top edge
/// never goes above the area (or below its bottom), and at least
/// [`KEEP_VISIBLE`] points stay on screen horizontally.
/// Moves `frame` the least needed to be entirely inside `area`. A frame
/// bigger than the area keeps its top-left corner in the area's top-left, so
/// the title bar is always reachable.
pub fn fit_inside(frame: Rect, area: Rect) -> Rect {
    let x = frame.x.min(area.right() - frame.w).max(area.x);
    let y = frame.y.min(area.bottom() - frame.h).max(area.y);
    frame.moved_to(Point::new(x, y))
}

pub fn keep_on_screen(frame: Rect, area: Rect) -> Rect {
    let min_x = area.x - frame.w + KEEP_VISIBLE;
    let max_x = area.right() - KEEP_VISIBLE;
    let max_y = area.bottom() - KEEP_VISIBLE.min(frame.h);
    let x = frame.x.clamp(min_x.min(max_x), max_x.max(min_x));
    let y = frame.y.clamp(area.y, max_y.max(area.y));
    frame.moved_to(Point::new(x, y))
}

/// The pure arithmetic of resizing: moving the chosen edges by `delta`, but
/// never below `min`. When a left or top edge hits the minimum, the opposite
/// edge stays put (the window does not slide).
pub fn resize_rect(start: Rect, edges: Edges, delta: Point, min: Size) -> Rect {
    let mut left = start.x;
    let mut top = start.y;
    let mut right = start.right();
    let mut bottom = start.bottom();
    if edges.left {
        left = (left + delta.x).min(right - min.w);
    }
    if edges.right {
        right = (right + delta.x).max(left + min.w);
    }
    if edges.top {
        top = (top + delta.y).min(bottom - min.h);
    }
    if edges.bottom {
        bottom = (bottom + delta.y).max(top + min.h);
    }
    Rect::new(left, top, right - left, bottom - top)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1366×768 laptop screen minus a 32-point top bar.
    const AREA: Rect = Rect::new(0, 32, 1366, 736);

    fn layout() -> Layout {
        Layout::new(DEFAULT_DESKTOPS).unwrap_or_else(|e| panic!("{e}"))
    }

    fn open(l: &mut Layout, w: i32, h: i32) -> WindowId {
        l.add_window(Size::new(0, 0), Size::new(w, h), AREA)
    }

    #[test]
    fn the_switcher_lists_windows_in_opening_order_without_dialogs() {
        let mut l = layout();
        let a = open(&mut l, 600, 400);
        let b = open(&mut l, 600, 400);
        let dialog = open(&mut l, 300, 200);
        let c = open(&mut l, 600, 400);
        assert!(l.set_parent(dialog, Some(b)).is_ok());
        assert!(l.minimize(a).is_ok());
        // Clicking changes the stacking order, not the list.
        assert!(l.focus(b).is_ok());
        assert_eq!(l.listed_on(1), vec![a, b, c]);
        assert!(l.send_to_desktop(c, 2).is_ok());
        assert_eq!(l.listed_on(1), vec![a, b]);
        assert_eq!(l.listed_on(2), vec![c]);
    }

    #[test]
    fn after_scaling_up_windows_fit_the_screen() {
        let mut l = layout();
        let big = l.add_window(Size::new(400, 300), Size::new(1200, 700), AREA);
        assert!(l.move_to(big, Point::new(150, 40), AREA).is_ok());
        let max = open(&mut l, 600, 400);
        assert!(l.maximize(max, AREA).is_ok());
        // 125 %: the screen is now 1093 × 582 points below the bar.
        let small = Rect::new(0, 26, 1093, 588);
        l.fit_all(small);
        let f = l.get(big).map(|w| w.frame).unwrap_or_default();
        assert!(f.w <= small.w && f.h <= small.h, "{f:?}");
        assert!(f.x >= small.x && f.right() <= small.right(), "{f:?}");
        assert!(f.y >= small.y && f.bottom() <= small.bottom(), "{f:?}");
        assert_eq!(l.get(max).map(|w| w.frame), Some(small));
    }

    #[test]
    fn fitting_never_goes_below_the_minimum_size() {
        let mut l = layout();
        let w = l.add_window(Size::new(800, 500), Size::new(900, 600), AREA);
        l.fit_all(Rect::new(0, 26, 700, 400));
        let f = l.get(w).map(|w| w.frame).unwrap_or_default();
        assert_eq!((f.w, f.h), (800, 500));
        assert_eq!((f.x, f.y), (0, 26), "top-left kept reachable");
    }

    #[test]
    fn scrolling_cycles_through_the_list_and_wraps() {
        let mut l = layout();
        let a = open(&mut l, 600, 400);
        let b = open(&mut l, 600, 400);
        let c = open(&mut l, 600, 400);
        assert_eq!(l.focused(), Some(c));
        assert_eq!(l.cycle(1), Some(a), "wraps from the last to the first");
        assert_eq!(l.focused(), Some(a));
        assert_eq!(l.cycle(1), Some(b));
        assert_eq!(l.cycle(-1), Some(a));
        assert_eq!(l.cycle(-1), Some(c));
        // A minimized window comes back when scrolled to.
        assert!(l.minimize(a).is_ok());
        assert_eq!(l.cycle(1), Some(a));
        assert_eq!(l.get(a).map(|w| w.minimized), Some(false));
        // With a dialog focused, scrolling counts from its window.
        let dialog = open(&mut l, 300, 200);
        assert!(l.set_parent(dialog, Some(a)).is_ok());
        assert_eq!(l.cycle(1), Some(b));
        let mut empty = layout();
        assert_eq!(empty.cycle(1), None);
    }

    fn order(l: &Layout) -> Vec<WindowId> {
        l.visible().map(|w| w.id).collect()
    }

    #[test]
    fn a_dialog_opened_before_its_window_ends_up_above_it() {
        // VLC: the dialog appears first, then the main window on top.
        let mut l = layout();
        let dialog = open(&mut l, 400, 300);
        let main = open(&mut l, 600, 400);
        assert_eq!(l.focused(), Some(main));
        assert!(l.set_parent(dialog, Some(main)).is_ok());
        assert_eq!(order(&l), vec![main, dialog]);
        assert_eq!(l.focused(), Some(dialog));
    }

    #[test]
    fn clicking_a_window_brings_its_dialog_along_on_top() {
        let mut l = layout();
        let main = open(&mut l, 600, 400);
        let dialog = open(&mut l, 400, 300);
        let other = open(&mut l, 600, 400);
        assert!(l.set_parent(dialog, Some(main)).is_ok());
        assert_eq!(order(&l), vec![main, dialog, other]);
        assert!(l.focus(main).is_ok());
        assert_eq!(order(&l), vec![other, main, dialog]);
        assert_eq!(l.focused(), Some(dialog));
    }

    #[test]
    fn dialogs_follow_their_window_and_survive_it() {
        let mut l = layout();
        let main = open(&mut l, 600, 400);
        let dialog = open(&mut l, 400, 300);
        let inner = open(&mut l, 300, 200);
        assert!(l.set_parent(dialog, Some(main)).is_ok());
        assert!(l.set_parent(inner, Some(dialog)).is_ok());
        assert!(l.send_to_desktop(main, 2).is_ok());
        for id in [main, dialog, inner] {
            assert_eq!(l.get(id).map(|w| w.desktop), Some(2));
        }
        // Closing the middle one: its dialog now belongs to the main window.
        l.remove_window(dialog);
        assert_eq!(l.get(inner).and_then(|w| w.parent), Some(main));
    }

    #[test]
    fn parent_loops_and_unknown_parents_are_ignored() {
        let mut l = layout();
        let a = open(&mut l, 600, 400);
        let b = open(&mut l, 400, 300);
        assert!(l.set_parent(b, Some(a)).is_ok());
        assert!(l.set_parent(a, Some(b)).is_ok());
        assert_eq!(l.get(a).and_then(|w| w.parent), None);
        assert!(l.set_parent(a, Some(a)).is_ok());
        assert_eq!(l.get(a).and_then(|w| w.parent), None);
        assert!(l.set_parent(a, Some(WindowId::from_raw(999))).is_ok());
        assert_eq!(l.get(a).and_then(|w| w.parent), None);
        assert!(l.set_parent(WindowId::from_raw(999), Some(a)).is_err());
    }

    #[test]
    fn desktop_count_limits() {
        assert!(Layout::new(0).is_err());
        assert!(Layout::new(10).is_err());
        assert!(Layout::new(1).is_ok());
        assert!(Layout::new(9).is_ok());
    }

    #[test]
    fn new_windows_open_centered_on_top_with_focus() {
        let mut l = layout();
        let a = open(&mut l, 600, 400);
        let rec = l.get(a).cloned().unwrap_or_else(|| panic!("missing"));
        assert_eq!(rec.placement, Placement::Floating);
        assert_eq!(rec.frame.size(), Size::new(600, 400));
        assert!(AREA.contains(rec.frame.origin()));
        let b = open(&mut l, 600, 400);
        assert_eq!(l.focused(), Some(b));
        // Cascaded, so not exactly on top of the first.
        assert_ne!(l.get(a).map(|r| r.frame), l.get(b).map(|r| r.frame));
    }

    #[test]
    fn huge_requests_are_limited_to_the_screen() {
        let mut l = layout();
        let id = open(&mut l, 5000, 5000);
        let frame = l.get(id).map(|r| r.frame).unwrap_or_default();
        assert!(frame.w <= AREA.w && frame.h <= AREA.h);
    }

    #[test]
    fn a_window_that_cannot_fit_opens_maximized() {
        let mut l = layout();
        let id = l.add_window(Size::new(1500, 900), Size::new(1500, 900), AREA);
        let rec = l.get(id).cloned().unwrap_or_else(|| panic!("missing"));
        assert_eq!(rec.placement, Placement::Maximized);
        assert_eq!(rec.frame, AREA);
    }

    #[test]
    fn tiny_requests_get_meridians_minimum() {
        let mut l = layout();
        let id = open(&mut l, 10, 10);
        let rec = l.get(id).cloned().unwrap_or_else(|| panic!("missing"));
        assert_eq!(rec.frame.size(), MIN_FRAME);
        assert_eq!(rec.min_size, MIN_FRAME);
    }

    #[test]
    fn focus_follows_clicks_and_closing() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        let b = open(&mut l, 400, 300);
        assert_eq!(l.focus(a), Ok(()));
        assert_eq!(l.focused(), Some(a));
        l.remove_window(a);
        assert_eq!(l.focused(), Some(b));
        l.remove_window(b);
        assert_eq!(l.focused(), None);
        assert_eq!(l.focus(a), Err(WmError::NoSuchWindow));
    }

    #[test]
    fn desktops_show_only_their_windows() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        assert_eq!(l.switch_desktop(2), Ok(()));
        assert_eq!(l.visible().count(), 0);
        let b = open(&mut l, 400, 300);
        assert_eq!(l.get(b).map(|r| r.desktop), Some(2));
        assert_eq!(l.focused(), Some(b));
        assert_eq!(l.switch_desktop(1), Ok(()));
        assert_eq!(l.focused(), Some(a));
        assert_eq!(l.switch_desktop(4), Err(WmError::NoSuchDesktop(4)));
        assert_eq!(l.switch_desktop(0), Err(WmError::NoSuchDesktop(0)));
    }

    #[test]
    fn next_and_previous_stop_at_the_ends() {
        let mut l = layout();
        l.previous_desktop();
        assert_eq!(l.current_desktop(), 1);
        l.next_desktop();
        l.next_desktop();
        l.next_desktop();
        assert_eq!(l.current_desktop(), 3);
    }

    #[test]
    fn sending_a_window_away() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        let b = open(&mut l, 400, 300);
        assert_eq!(l.send_to_desktop(b, 3), Ok(()));
        assert_eq!(l.focused(), Some(a));
        assert_eq!(l.count_on(3), 1);
        assert_eq!(l.send_to_desktop(a, 9), Err(WmError::NoSuchDesktop(9)));
    }

    #[test]
    fn focusing_a_window_elsewhere_goes_to_its_desktop() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        assert_eq!(l.send_to_desktop(a, 2), Ok(()));
        assert_eq!(l.focus(a), Ok(()));
        assert_eq!(l.current_desktop(), 2);
    }

    #[test]
    fn fewer_desktops_never_lose_windows() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        assert_eq!(l.send_to_desktop(a, 3), Ok(()));
        assert_eq!(l.switch_desktop(3), Ok(()));
        assert_eq!(l.set_desktop_count(2), Ok(()));
        assert_eq!(l.get(a).map(|r| r.desktop), Some(2));
        assert_eq!(l.current_desktop(), 2);
        assert_eq!(l.set_desktop_count(0), Err(WmError::BadDesktopCount(0)));
    }

    #[test]
    fn maximize_and_restore_round_trip() {
        let mut l = layout();
        let a = open(&mut l, 500, 300);
        let before = l.get(a).map(|r| r.frame).unwrap_or_default();
        assert_eq!(l.toggle_maximize(a, AREA), Ok(()));
        assert_eq!(l.get(a).map(|r| r.frame), Some(AREA));
        assert_eq!(l.toggle_maximize(a, AREA), Ok(()));
        assert_eq!(l.get(a).map(|r| r.frame), Some(before));
    }

    #[test]
    fn snapping_and_restoring() {
        let mut l = layout();
        let a = open(&mut l, 500, 300);
        let before = l.get(a).map(|r| r.frame).unwrap_or_default();
        assert_eq!(l.snap(a, Side::Left, AREA), Ok(()));
        assert_eq!(l.get(a).map(|r| r.frame), Some(Rect::new(0, 32, 683, 736)));
        assert_eq!(l.restore(a, AREA), Ok(()));
        assert_eq!(l.get(a).map(|r| r.frame), Some(before));
    }

    #[test]
    fn snapping_refuses_to_squeeze() {
        let mut l = layout();
        let a = l.add_window(Size::new(800, 300), Size::new(900, 400), AREA);
        let before = l.get(a).cloned().unwrap_or_else(|| panic!("missing"));
        assert!(matches!(
            l.snap(a, Side::Right, AREA),
            Err(WmError::TooSmall { .. })
        ));
        assert_eq!(l.get(a), Some(&before));
    }

    #[test]
    fn resizing_stops_at_the_minimum_without_sliding() {
        let min = Size::new(300, 200);
        let start = Rect::new(100, 100, 400, 300);
        let all = Edges {
            left: true,
            right: false,
            top: true,
            bottom: false,
        };
        // Drag the top-left corner far right/down: the window shrinks to its
        // minimum and its bottom-right corner stays where it was.
        let r = resize_rect(start, all, Point::new(500, 500), min);
        assert_eq!(r.size(), min);
        assert_eq!((r.right(), r.bottom()), (500, 400));
        // Growing works normally.
        let grow = Edges {
            right: true,
            bottom: true,
            ..Edges::default()
        };
        assert_eq!(
            resize_rect(start, grow, Point::new(50, 20), min),
            Rect::new(100, 100, 450, 320)
        );
        // Shrinking from the right also stops at the minimum.
        assert_eq!(
            resize_rect(start, grow, Point::new(-1000, -1000), min).size(),
            min
        );
    }

    #[test]
    fn resize_through_layout_uses_the_windows_minimum() {
        let mut l = layout();
        let a = l.add_window(Size::new(500, 400), Size::new(600, 450), AREA);
        let start = l.get(a).map(|r| r.frame).unwrap_or_default();
        let edges = Edges {
            right: true,
            bottom: true,
            ..Edges::default()
        };
        let r = l.resize(a, start, edges, Point::new(-400, -400));
        assert_eq!(r.map(|r| r.size()), Ok(Size::new(500, 400)));
    }

    #[test]
    fn settling_keeps_the_opposite_edges_still() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        let start = l.get(a).map(|r| r.frame).unwrap_or_default();
        // Resizing from the left: the right edge must not move.
        let left = Edges {
            left: true,
            ..Edges::default()
        };
        let f = l
            .settle_size(a, Size::new(450, 300), left, AREA)
            .unwrap_or_default();
        assert_eq!(f.right(), start.right());
        assert_eq!(f.y, start.y);
        // No anchor: the top-left corner stays.
        let f = l
            .settle_size(a, Size::new(380, 280), Edges::default(), AREA)
            .unwrap_or_default();
        assert_eq!((f.x, f.y), (start.right() - 450, start.y));
        assert_eq!(f.size(), Size::new(380, 280));
        assert_eq!(
            l.settle_size(WindowId(999), Size::new(1, 1), left, AREA),
            Err(WmError::NoSuchWindow)
        );
    }

    #[test]
    fn new_windows_open_entirely_on_screen() {
        let mut l = layout();
        // Big windows, many times, so the cascade reaches its furthest step.
        for _ in 0..8 {
            let id = open(&mut l, AREA.w * 9 / 10, AREA.h * 9 / 10);
            let frame = l.get(id).map(|r| r.frame).unwrap_or_default();
            assert!(AREA.contains_rect(frame), "{frame:?} leaves {AREA:?}");
        }
    }

    #[test]
    fn an_app_growing_its_window_stays_on_screen() {
        let mut l = layout();
        let id = open(&mut l, 400, 300);
        // The app decides it wants to be almost as tall as the screen.
        let f = l
            .settle_size(id, Size::new(1000, AREA.h - 10), Edges::default(), AREA)
            .unwrap_or_default();
        assert!(AREA.contains_rect(f), "{f:?}");
        // A window someone dragged half off screen is left where it is.
        let _ = l.move_to(id, Point::new(AREA.right() - 100, 100), AREA);
        let before = l.get(id).map(|r| r.frame).unwrap_or_default();
        let f = l
            .settle_size(
                id,
                Size::new(before.w + 20, before.h),
                Edges::default(),
                AREA,
            )
            .unwrap_or_default();
        assert_eq!(f.x, before.x);
    }

    #[test]
    fn fit_inside_moves_the_least_and_favours_the_title_bar() {
        let area = Rect::new(0, 0, 1000, 800);
        assert_eq!(
            fit_inside(Rect::new(900, 700, 200, 200), area),
            Rect::new(800, 600, 200, 200)
        );
        assert_eq!(
            fit_inside(Rect::new(10, 10, 200, 200), area),
            Rect::new(10, 10, 200, 200)
        );
        // Too big: top-left corner at the area's top-left.
        assert_eq!(
            fit_inside(Rect::new(50, 50, 1200, 900), area),
            Rect::new(0, 0, 1200, 900)
        );
    }

    #[test]
    fn dragging_keeps_the_title_bar_reachable() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        assert_eq!(l.move_to(a, Point::new(-2000, -2000), AREA), Ok(()));
        let f = l.get(a).map(|r| r.frame).unwrap_or_default();
        assert_eq!(f.y, AREA.y);
        assert_eq!(f.right(), AREA.x + KEEP_VISIBLE);
        assert_eq!(l.move_to(a, Point::new(5000, 5000), AREA), Ok(()));
        let f = l.get(a).map(|r| r.frame).unwrap_or_default();
        assert_eq!(f.x, AREA.right() - KEEP_VISIBLE);
        assert_eq!(f.y, AREA.bottom() - KEEP_VISIBLE);
    }

    #[test]
    fn dragging_a_maximized_window_keeps_the_pointer_on_its_title_bar() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        assert_eq!(l.maximize(a, AREA), Ok(()));
        // Grab the title bar three quarters of the way across.
        let pointer = Point::new(AREA.x + AREA.w * 3 / 4, AREA.y + 10);
        let f = l.unsnap_for_drag(a, pointer, AREA).unwrap_or_default();
        assert_eq!(f.size(), Size::new(400, 300));
        assert_eq!(pointer.x - f.x, 300);
        assert_eq!(pointer.y - f.y, 10);
        assert_eq!(l.get(a).map(|r| r.placement), Some(Placement::Floating));
    }

    #[test]
    fn minimum_size_changes_grow_the_window() {
        let mut l = layout();
        let a = open(&mut l, 300, 200);
        assert_eq!(l.set_min_size(a, Size::new(500, 100)), Ok(()));
        let r = l.get(a).cloned().unwrap_or_else(|| panic!("missing"));
        assert_eq!(r.frame.size(), Size::new(500, 200));
        assert_eq!(r.min_size, Size::new(500, MIN_FRAME.h));
    }

    #[test]
    fn show_desktop_hides_and_brings_back_only_this_desktop() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        let b = open(&mut l, 400, 300);
        let _ = l.send_to_desktop(b, 2);
        let c = open(&mut l, 400, 300);
        assert!(l.show_desktop());
        assert!(l.desktop_shown());
        assert_eq!(l.visible().count(), 0);
        // Desktop 2's window was not touched.
        assert_eq!(l.get(b).map(|w| w.minimized), Some(false));
        l.show_windows();
        assert!(!l.desktop_shown());
        let order: Vec<WindowId> = l.visible().map(|w| w.id).collect();
        assert_eq!(order, vec![a, c]);
        // Nothing to hide: stays off.
        let mut empty = layout();
        assert!(!empty.show_desktop());
        assert!(!empty.desktop_shown());
    }

    #[test]
    fn opening_or_switching_ends_show_desktop() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        assert!(l.show_desktop());
        let b = open(&mut l, 400, 300);
        assert!(!l.desktop_shown());
        assert_eq!(l.visible().count(), 2);
        assert_eq!(l.focused(), Some(b));
        assert!(l.show_desktop());
        l.next_desktop();
        assert_eq!(l.get(a).map(|w| w.minimized), Some(false));
    }

    #[test]
    fn arrange_tiles_the_current_desktop() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        let b = open(&mut l, 400, 300);
        let _ = l.maximize(b, AREA);
        l.arrange(AREA);
        let (fa, fb) = (
            l.get(a).map(|w| w.frame).unwrap_or_default(),
            l.get(b).map(|w| w.frame).unwrap_or_default(),
        );
        assert_eq!(l.get(b).map(|w| w.placement), Some(Placement::Floating));
        assert_eq!(fa.y, fb.y);
        assert!(fa.right() <= fb.x || fb.right() <= fa.x);
        assert!(AREA.contains_rect(fa) && AREA.contains_rect(fb));
    }

    #[test]
    fn minimized_windows_lose_focus_and_come_back() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        let b = open(&mut l, 400, 300);
        assert_eq!(l.minimize(b), Ok(()));
        assert_eq!(l.focused(), Some(a));
        assert_eq!(l.focus(b), Ok(()));
        assert_eq!(l.focused(), Some(b));
    }

    #[test]
    fn a_smaller_screen_keeps_everything_usable() {
        let mut l = layout();
        let a = open(&mut l, 400, 300);
        let b = open(&mut l, 400, 300);
        assert_eq!(l.maximize(a, AREA), Ok(()));
        assert_eq!(l.move_to(b, Point::new(1200, 600), AREA), Ok(()));
        let small = Rect::new(0, 32, 800, 568);
        l.area_changed(small);
        assert_eq!(l.get(a).map(|r| r.frame), Some(small));
        let fb = l.get(b).map(|r| r.frame).unwrap_or_default();
        assert!(fb.x <= small.right() - KEEP_VISIBLE);
        assert!(fb.y <= small.bottom() - KEEP_VISIBLE);
    }

    #[test]
    fn a_snapped_window_that_no_longer_fits_becomes_maximized() {
        let mut l = layout();
        let a = l.add_window(Size::new(600, 300), Size::new(600, 300), AREA);
        assert_eq!(l.snap(a, Side::Left, AREA), Ok(()));
        let small = Rect::new(0, 32, 1000, 600);
        l.area_changed(small);
        assert_eq!(l.get(a).map(|r| r.placement), Some(Placement::Maximized));
    }

    #[test]
    fn full_screen_covers_the_screen_and_goes_back() {
        let screen = Rect::new(0, 0, 1280, 800);
        let area = Rect::new(0, 32, 1280, 768);
        let mut l = Layout::new(1).unwrap_or_else(|_| unreachable!());
        let a = l.add_window(Size::new(600, 400), Size::new(100, 100), area);
        let floating = l.get(a).map(|r| r.frame);
        l.full_screen(a, screen).unwrap_or_default();
        let r = l.get(a).cloned().unwrap_or_else(|| unreachable!());
        assert_eq!((r.placement, r.frame), (Placement::FullScreen, screen));
        assert_eq!(l.full_screen_in_front(), Some(a));
        // Asking twice changes nothing.
        l.full_screen(a, screen).unwrap_or_default();
        l.leave_full_screen(a, area).unwrap_or_default();
        let r = l.get(a).cloned().unwrap_or_else(|| unreachable!());
        assert_eq!(
            (r.placement, Some(r.frame)),
            (Placement::Floating, floating)
        );
        assert_eq!(l.full_screen_in_front(), None);

        // A maximized window goes back to maximized.
        l.maximize(a, area).unwrap_or_default();
        l.full_screen(a, screen).unwrap_or_default();
        l.leave_full_screen(a, area).unwrap_or_default();
        assert_eq!(l.get(a).map(|r| r.placement), Some(Placement::Maximized));
    }

    #[test]
    fn only_the_window_in_front_counts_as_full_screen_in_front() {
        let screen = Rect::new(0, 0, 1280, 800);
        let area = Rect::new(0, 32, 1280, 768);
        let mut l = Layout::new(1).unwrap_or_else(|_| unreachable!());
        let video = l.add_window(Size::new(600, 400), Size::new(100, 100), area);
        l.full_screen(video, screen).unwrap_or_default();
        let _note = l.add_window(Size::new(300, 200), Size::new(100, 100), area);
        assert_eq!(l.full_screen_in_front(), None);
    }
}
