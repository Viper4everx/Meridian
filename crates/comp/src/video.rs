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

/// Where the panel asked for the film: a box in the panel's own points,
/// or its whole screen. Kept as asked, and placed each time the screen is
/// drawn, from wherever the panel is then (it may not be on screen yet
/// when it asks).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Request {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// The whole screen (step 7), not a box in the panel.
    pub full: bool,
    /// Picture-in-picture (step 7): a small picture in the screen's
    /// corner, shown without the panel (a click on it opens the panel).
    pub pip: bool,
}

/// The picture-in-picture box: its size and its gap from the corner.
pub const PIP: (i32, i32) = (360, 203);
const PIP_GAP: i32 = 16;

/// Where the corner picture goes on a screen (the screen's points).
pub fn pip_box(screen: Size<i32, Logical>) -> Rectangle<i32, Logical> {
    Rectangle::new(
        (screen.w - PIP.0 - PIP_GAP, screen.h - PIP.1 - PIP_GAP).into(),
        PIP.into(),
    )
}

#[derive(Debug, Default)]
pub struct Video {
    pub window: Option<Window>,
    pub request: Option<Request>,
    /// The picture's size, as last told to the player.
    pub size: Option<Size<i32, Logical>>,
    /// The screen the corner picture is on.
    pub pip_output: Option<String>,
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

/// The film's box on a screen: from the panel's box there (`panel`, in
/// the screen's points) or the whole screen (`screen`).
pub fn place(
    request: Request,
    panel: Rectangle<i32, Logical>,
    screen: Size<i32, Logical>,
) -> Rectangle<i32, Logical> {
    if request.full {
        Rectangle::new((0, 0).into(), screen)
    } else {
        Rectangle::new(
            (panel.loc.x + request.x, panel.loc.y + request.y).into(),
            (request.width.max(1), request.height.max(1)).into(),
        )
    }
}

impl Video {
    /// The film window's surface is this one.
    pub fn is(&self, surface: &WlSurface) -> bool {
        self.window
            .as_ref()
            .and_then(|w| w.toplevel())
            .is_some_and(|t| t.wl_surface() == surface)
    }

    /// The size the player should draw at (a small one while hidden).
    pub fn wanted_size(&self) -> Size<i32, Logical> {
        self.size.unwrap_or((640, 360).into())
    }

    /// Tells the player the size its picture should be.
    pub fn configure(&self) {
        let Some(toplevel) = self.window.as_ref().and_then(|w| w.toplevel()) else {
            return;
        };
        let size = self.wanted_size();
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
        let request = Request {
            x,
            y,
            width,
            height,
            full,
            pip: false,
        };
        // The size: the box, or the screen the panel is on (else the
        // first one).
        let size = if full {
            let screens: Vec<_> = self.space.outputs().cloned().collect();
            let with_panel = screens.iter().find(|o| {
                smithay::desktop::layer_map_for_output(o)
                    .layers()
                    .any(|l| l.namespace() == PANEL)
            });
            with_panel
                .or(screens.first())
                .and_then(|o| self.space.output_geometry(o))
                .map_or((1280, 800).into(), |g| g.size)
        } else {
            (width.max(1), height.max(1)).into()
        };
        self.video.request = Some(request);
        if self.video.size != Some(size) {
            self.video.size = Some(size);
            self.video.configure();
        }
        self.queue_redraw();
    }

    /// The film in the corner of the screen the pointer is on, without
    /// the panel (picture-in-picture).
    pub fn set_video_pip(&mut self) {
        let pointer = self.pointer_location;
        let output = self
            .space
            .outputs()
            .find(|o| {
                self.space
                    .output_geometry(o)
                    .is_some_and(|g| g.to_f64().contains(pointer))
            })
            .or_else(|| self.space.outputs().next())
            .map(|o| o.name());
        self.video.pip_output = output;
        self.video.request = Some(Request {
            x: 0,
            y: 0,
            width: PIP.0,
            height: PIP.1,
            full: false,
            pip: true,
        });
        let size = Size::from(PIP);
        if self.video.size != Some(size) {
            self.video.size = Some(size);
            self.video.configure();
        }
        self.queue_redraw();
    }

    /// The corner picture's box on the whole desktop, while it shows.
    pub fn pip_area(&self) -> Option<Rectangle<i32, Logical>> {
        if !self.video.request.is_some_and(|r| r.pip) || self.video.window.is_none() {
            return None;
        }
        let name = self.video.pip_output.as_deref()?;
        let output = self.space.outputs().find(|o| o.name() == name)?;
        let geo = self.space.output_geometry(output)?;
        let local = pip_box(geo.size);
        Some(Rectangle::new(geo.loc + local.loc, local.size))
    }

    /// A click on the corner picture: the media panel opens again (the
    /// panels helper, D92), which puts the film back in it.
    pub fn pip_clicked(&mut self) {
        use std::io::Write;
        let socket = std::env::var_os("XDG_RUNTIME_DIR")
            .map(|d| std::path::PathBuf::from(d).join("meridian-panels.sock"));
        if let Some(Ok(mut stream)) = socket.map(std::os::unix::net::UnixStream::connect) {
            let _ = stream.write_all(b"media-full\n");
        }
    }

    /// The film is not drawn (the panel closed); its sound carries on.
    pub fn set_video_hidden(&mut self) {
        if self.video.request.take().is_some() {
            self.queue_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_film_goes_in_the_panel_or_on_the_whole_screen() {
        let panel = Rectangle::new((0, 32).into(), (1280, 768).into());
        let screen = Size::from((1280, 800));
        let mut asked = Request {
            x: 310,
            y: 40,
            width: 660,
            height: 324,
            full: false,
            pip: false,
        };
        assert_eq!(
            place(asked, panel, screen),
            Rectangle::new((310, 72).into(), (660, 324).into())
        );
        asked.full = true;
        assert_eq!(place(asked, panel, screen), Rectangle::new((0, 0).into(), screen));
        assert_eq!(Video::default().wanted_size(), Size::from((640, 360)));
    }
}
