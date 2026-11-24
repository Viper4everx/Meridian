//! Moving and resizing windows with the pointer.
//!
//! A "grab" takes over the pointer from the moment a button goes down on a
//! title bar or edge until it is released. While it lasts, pointer movement
//! moves or resizes the window instead of going to apps.

use smithay::input::pointer::{
    AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
    GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent,
    GestureSwipeUpdateEvent, GrabStartData, MotionEvent, PointerGrab, PointerInnerHandle,
    RelativeMotionEvent,
};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point as SPoint};

use meridian_wm::snapping::{snap_rect, usable_drop_zone};
use meridian_wm::{DropZone, Edges, Point, Rect, WindowId};

use crate::cursor::Shape;
use crate::handlers::wm_point;
use crate::state::Meridian;

/// Rust concept: a `macro_rules!` macro writes repetitive code for us. A
/// grab must answer eight kinds of touchpad gesture; ours just pass them on.
macro_rules! forward_gestures {
    () => {
        fn gesture_swipe_begin(
            &mut self,
            data: &mut Meridian,
            handle: &mut PointerInnerHandle<'_, Meridian>,
            event: &GestureSwipeBeginEvent,
        ) {
            handle.gesture_swipe_begin(data, event)
        }
        fn gesture_swipe_update(
            &mut self,
            data: &mut Meridian,
            handle: &mut PointerInnerHandle<'_, Meridian>,
            event: &GestureSwipeUpdateEvent,
        ) {
            handle.gesture_swipe_update(data, event)
        }
        fn gesture_swipe_end(
            &mut self,
            data: &mut Meridian,
            handle: &mut PointerInnerHandle<'_, Meridian>,
            event: &GestureSwipeEndEvent,
        ) {
            handle.gesture_swipe_end(data, event)
        }
        fn gesture_pinch_begin(
            &mut self,
            data: &mut Meridian,
            handle: &mut PointerInnerHandle<'_, Meridian>,
            event: &GesturePinchBeginEvent,
        ) {
            handle.gesture_pinch_begin(data, event)
        }
        fn gesture_pinch_update(
            &mut self,
            data: &mut Meridian,
            handle: &mut PointerInnerHandle<'_, Meridian>,
            event: &GesturePinchUpdateEvent,
        ) {
            handle.gesture_pinch_update(data, event)
        }
        fn gesture_pinch_end(
            &mut self,
            data: &mut Meridian,
            handle: &mut PointerInnerHandle<'_, Meridian>,
            event: &GesturePinchEndEvent,
        ) {
            handle.gesture_pinch_end(data, event)
        }
        fn gesture_hold_begin(
            &mut self,
            data: &mut Meridian,
            handle: &mut PointerInnerHandle<'_, Meridian>,
            event: &GestureHoldBeginEvent,
        ) {
            handle.gesture_hold_begin(data, event)
        }
        fn gesture_hold_end(
            &mut self,
            data: &mut Meridian,
            handle: &mut PointerInnerHandle<'_, Meridian>,
            event: &GestureHoldEndEvent,
        ) {
            handle.gesture_hold_end(data, event)
        }
    };
}

/// A drag must travel this far before a maximized or snapped window comes
/// loose, so a simple click on its title bar does not un-maximize it.
const UNSNAP_DISTANCE: f64 = 12.0;

const BTN_LEFT: u32 = 0x110;

pub struct MoveGrab {
    start: GrabStartData<Meridian>,
    id: WindowId,
    /// Where the window was when the drag began (for the audit log).
    began_at: Rect,
    start_frame: Rect,
    start_pointer: SPoint<f64, Logical>,
    loose: bool,
}

impl MoveGrab {
    pub fn new(state: &mut Meridian, start: GrabStartData<Meridian>, id: WindowId) -> Self {
        let start_frame = state.layout.get(id).map(|r| r.frame).unwrap_or_default();
        let floating = state
            .layout
            .get(id)
            .is_some_and(|r| r.placement == meridian_wm::Placement::Floating);
        state.cursor_override = Some(Shape::Move);
        Self {
            start_pointer: start.location,
            start,
            id,
            began_at: start_frame,
            start_frame,
            loose: floating,
        }
    }
}

impl PointerGrab<Meridian> for MoveGrab {
    fn motion(
        &mut self,
        data: &mut Meridian,
        handle: &mut PointerInnerHandle<'_, Meridian>,
        _focus: Option<(WlSurface, SPoint<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        // No app gets the pointer while a window is being moved.
        handle.motion(data, None, event);
        data.pointer_location = event.location;
        let pointer = wm_point(event.location);
        let area = data.area_at(event.location);

        if !self.loose {
            let delta = event.location - self.start_pointer;
            if delta.x.hypot(delta.y) < UNSNAP_DISTANCE {
                return;
            }
            if let Ok(frame) = data.layout.unsnap_for_drag(self.id, pointer, area) {
                self.start_frame = frame;
                self.start_pointer = event.location;
                self.loose = true;
                data.apply(self.id);
            }
        }

        let delta = event.location - self.start_pointer;
        let at = Point::new(
            self.start_frame.x + delta.x.round() as i32,
            self.start_frame.y + delta.y.round() as i32,
        );
        let _ = data.layout.move_to(self.id, at, area);
        data.apply(self.id);

        // Show where the window would go if let go here.
        let min = data
            .layout
            .get(self.id)
            .map(|r| r.min_size)
            .unwrap_or_default();
        // Snapping can be turned off in Settings → Desktops & windows.
        data.snap_target = match usable_drop_zone(pointer, area, min) {
            _ if !data.snapping => None,
            DropZone::Snap(side) => Some(snap_rect(side, area)),
            DropZone::Maximize => Some(area),
            DropZone::None => None,
        };
        data.queue_redraw();
    }

    fn relative_motion(
        &mut self,
        data: &mut Meridian,
        handle: &mut PointerInnerHandle<'_, Meridian>,
        focus: Option<(WlSurface, SPoint<f64, Logical>)>,
        event: &RelativeMotionEvent,
    ) {
        handle.relative_motion(data, focus, event);
    }

    fn button(
        &mut self,
        data: &mut Meridian,
        handle: &mut PointerInnerHandle<'_, Meridian>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if !handle.current_pressed().contains(&BTN_LEFT) {
            let pointer = wm_point(handle.current_location());
            let area = data.area_at(handle.current_location());
            let min = data
                .layout
                .get(self.id)
                .map(|r| r.min_size)
                .unwrap_or_default();
            if self.loose {
                let zone = usable_drop_zone(pointer, area, min);
                if zone != DropZone::None {
                    // Snapping or maximizing remembers the window's size and
                    // place from before the drag, so "restore" brings it
                    // back there rather than to where it was dropped.
                    let _ = data
                        .layout
                        .move_to(self.id, self.start_frame.origin(), area);
                }
                match zone {
                    DropZone::Snap(side) => {
                        let _ = data.layout.snap(self.id, side, area);
                    }
                    DropZone::Maximize => {
                        let _ = data.layout.maximize(self.id, area);
                    }
                    DropZone::None => {}
                }
            }
            data.snap_target = None;
            data.apply(self.id);
            data.sync_space();
            // Snapping and maximizing were recorded by `apply`; a plain move
            // is recorded here, once, when the window is let go.
            if let Some(record) = data.layout.get(self.id) {
                if record.placement == meridian_wm::Placement::Floating
                    && record.frame != self.began_at
                {
                    if let Some(m) = data.managed(self.id) {
                        data.audit.send(meridian_audit::Event::WindowMoved {
                            app: m.app.clone(),
                            how: meridian_audit::WindowMove::Moved,
                        });
                    }
                }
            }
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn axis(
        &mut self,
        data: &mut Meridian,
        handle: &mut PointerInnerHandle<'_, Meridian>,
        details: AxisFrame,
    ) {
        handle.axis(data, details);
    }

    fn frame(&mut self, data: &mut Meridian, handle: &mut PointerInnerHandle<'_, Meridian>) {
        handle.frame(data);
    }

    forward_gestures!();

    fn start_data(&self) -> &GrabStartData<Meridian> {
        &self.start
    }

    fn unset(&mut self, data: &mut Meridian) {
        data.cursor_override = None;
        data.snap_target = None;
        data.queue_redraw();
    }
}

pub struct ResizeGrab {
    start: GrabStartData<Meridian>,
    id: WindowId,
    start_frame: Rect,
    edges: Edges,
}

impl ResizeGrab {
    /// Maximized windows are not resized by dragging (their edges are the
    /// screen's edges).
    pub fn new(
        state: &mut Meridian,
        start: GrabStartData<Meridian>,
        id: WindowId,
        edges: Edges,
    ) -> Option<Self> {
        let record = state.layout.get(id)?;
        if record.placement == meridian_wm::Placement::Maximized {
            return None;
        }
        let start_frame = record.frame;
        state.cursor_override = Some(resize_shape(edges));
        if let Some(m) = state.managed_mut(id) {
            m.resizing = Some(edges);
            if let Some(t) = m.window.toplevel() {
                t.with_pending_state(|s| {
                    s.states.set(xdg_toplevel::State::Resizing);
                });
            }
        }
        Some(Self {
            start,
            id,
            start_frame,
            edges,
        })
    }
}

/// The pointer shape for dragging these edges.
pub fn resize_shape(edges: Edges) -> Shape {
    match (edges.left || edges.right, edges.top || edges.bottom) {
        (true, true) => {
            if (edges.left && edges.top) || (edges.right && edges.bottom) {
                Shape::ResizeNwse
            } else {
                Shape::ResizeNesw
            }
        }
        (true, false) => Shape::ResizeEw,
        _ => Shape::ResizeNs,
    }
}

impl PointerGrab<Meridian> for ResizeGrab {
    fn motion(
        &mut self,
        data: &mut Meridian,
        handle: &mut PointerInnerHandle<'_, Meridian>,
        _focus: Option<(WlSurface, SPoint<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        handle.motion(data, None, event);
        data.pointer_location = event.location;
        let delta = event.location - self.start.location;
        let delta = Point::new(delta.x.round() as i32, delta.y.round() as i32);
        let _ = data
            .layout
            .resize(self.id, self.start_frame, self.edges, delta);
        data.apply(self.id);
    }

    fn relative_motion(
        &mut self,
        data: &mut Meridian,
        handle: &mut PointerInnerHandle<'_, Meridian>,
        focus: Option<(WlSurface, SPoint<f64, Logical>)>,
        event: &RelativeMotionEvent,
    ) {
        handle.relative_motion(data, focus, event);
    }

    fn button(
        &mut self,
        data: &mut Meridian,
        handle: &mut PointerInnerHandle<'_, Meridian>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);
        if !handle.current_pressed().contains(&BTN_LEFT) {
            let resized = data
                .layout
                .get(self.id)
                .is_some_and(|r| r.frame.size() != self.start_frame.size());
            if resized {
                if let Some(m) = data.managed(self.id) {
                    data.audit.send(meridian_audit::Event::WindowMoved {
                        app: m.app.clone(),
                        how: meridian_audit::WindowMove::Resized,
                    });
                }
            }
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn axis(
        &mut self,
        data: &mut Meridian,
        handle: &mut PointerInnerHandle<'_, Meridian>,
        details: AxisFrame,
    ) {
        handle.axis(data, details);
    }

    fn frame(&mut self, data: &mut Meridian, handle: &mut PointerInnerHandle<'_, Meridian>) {
        handle.frame(data);
    }

    forward_gestures!();

    fn start_data(&self) -> &GrabStartData<Meridian> {
        &self.start
    }

    fn unset(&mut self, data: &mut Meridian) {
        data.cursor_override = None;
        if let Some(m) = data.managed_mut(self.id) {
            m.resizing = None;
            if let Some(t) = m.window.toplevel() {
                t.with_pending_state(|s| {
                    s.states.unset(xdg_toplevel::State::Resizing);
                });
                if t.is_initial_configure_sent() {
                    t.send_pending_configure();
                }
            }
        }
        data.queue_redraw();
    }
}
