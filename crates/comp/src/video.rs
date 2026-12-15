//! Films in the media panel (D105, step 5). The desktop's player (mpv)
//! draws a film into a window of its own, named "meridian-video". That
//! window is never an ordinary window: it is not on a desktop, not in the
//! switcher, never takes the keyboard or the pointer. The media panel says
//! where the picture belongs (`VideoArea` on D-Bus, in the panel's own
//! points), and it is drawn there, just under the panels and above
//! everything else, so the panel's controls lie over it. Without an area
//! (the panel closed) it is not drawn; the film's sound carries on.
//!
//! Full screen (step 7) is the same with the whole screen as the area,
//! above the top bar.

use smithay::desktop::Window;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Rectangle, Size};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::{ToplevelSurface, XdgToplevelSurfaceData};

/// The film window's app name (mpv's `--wayland-app-id`).
pub const APP_ID: &str = "meridian-video";

/// The media panel's layer name, which the area is measured from.
pub const PANEL: &str = "meridian-media-full-panel";

/// Where the film is shown: on which screen, and the box on it (the
/// screen's own points, from its top left).
#[derive(Debug, Clone, PartialEq)]
pub struct Area {
    pub output: String,
    pub rect: Rectangle<i32, Logical>,
    /// The whole screen (step 7), not a box in the panel.
    pub full: bool,
}

#[derive(Debug, Default)]
pub struct Video {
    pub window: Option<Window>,
    pub area: Option<Area>,
}

/// Whether a new window is the film window.
pub fn is_video(toplevel: &ToplevelSurface) -> bool {
    with_states(toplevel.wl_surface(), |states| {
        states
            .data_map
            .get::<XdgToplevelSurfaceData>()
            .and_then(|d| d.lock().ok().and_then(|d| d.app_id.clone()))
    })
    .as_deref()
        == Some(APP_ID)
}

impl Video {
    /// The film window's surface is this one.
    pub fn is(&self, surface: &WlSurface) -> bool {
        self.window
            .as_ref()
            .and_then(|w| w.toplevel())
            .is_some_and(|t| t.wl_surface() == surface)
    }

    /// Tells the player the size its picture should be (the area's, or a
    /// small one while hidden).
    pub fn configure(&self) {
        let Some(toplevel) = self.window.as_ref().and_then(|w| w.toplevel()) else {
            return;
        };
        let size: Size<i32, Logical> = self
            .area
            .as_ref()
            .map_or((640, 360).into(), |a| a.rect.size);
        toplevel.with_pending_state(|state| {
            state.size = Some(size);
        });
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
    }
}

impl crate::state::Meridian {
    /// The media panel shows its film at (x, y, width, height) in its own
    /// points, or on its whole screen.
    pub fn set_video_area(&mut self, x: i32, y: i32, width: i32, height: i32, full: bool) {
        let mut found = None;
        for output in self.space.outputs() {
            let map = smithay::desktop::layer_map_for_output(output);
            let panel = map
                .layers()
                .find(|l| l.namespace() == PANEL)
                .and_then(|l| map.layer_geometry(l));
            if let Some(geo) = panel {
                let rect = if full {
                    let size = self
                        .space
                        .output_geometry(output)
                        .map_or(geo.size, |g| g.size);
                    Rectangle::new((0, 0).into(), size)
                } else {
                    Rectangle::new(
                        (geo.loc.x + x, geo.loc.y + y).into(),
                        (width.max(1), height.max(1)).into(),
                    )
                };
                found = Some(Area {
                    output: output.name(),
                    rect,
                    full,
                });
                break;
            }
        }
        if self.video.area != found {
            self.video.area = found;
            self.video.configure();
            self.queue_redraw();
        }
    }

    /// The film is not drawn (the panel closed); its sound carries on.
    pub fn set_video_hidden(&mut self) {
        if self.video.area.take().is_some() {
            self.queue_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_area_is_a_screen_and_a_box() {
        let a = Area {
            output: "eDP-1".into(),
            rect: Rectangle::new((310, 72).into(), (660, 324).into()),
            full: false,
        };
        assert_eq!(a.rect.size, Size::from((660, 324)));
        assert_eq!(Video::default().area, None);
    }
}
