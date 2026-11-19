//! The screenshot tool's compositor side (blueprint 4.9, Milestone 9 part 6).
//!
//! Only the compositor has every window's pixels, so it takes the picture.
//! The tool itself (`meridian-shell screenshot`: the dimmed screen and the
//! Area / Window / Full screen toolbar) asks over D-Bus:
//!
//! 1. `Capture`: the compositor draws the screen under the pointer into a
//!    picture of its own (without the pointer), writes the pixels to a
//!    private file, and answers with the file, the picture's size, the
//!    screen's scale and where the windows are. The screen is "frozen" from
//!    then on, so what you pick is what you saw.
//! 2. `ScreenshotTaken`: once the picture is saved to Downloads, the
//!    compositor puts it on the clipboard and, on organization computers,
//!    records "Took a screenshot" in the audit log.
//!
//! Because the compositor does this, it works over full-screen apps too.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::Arc;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::gles::GlesRenderbuffer;
use smithay::backend::renderer::{Bind, ExportMem, Offscreen};
use smithay::utils::{Point as SPoint, Rectangle, Size, Transform};
use smithay::wayland::selection::data_device::set_data_device_selection;
use tracing::{info, warn};

use crate::clipboard::{Offer, IMAGE_TYPE};
use crate::state::Meridian;

/// Biggest screenshot put on the clipboard (a 4K screen is about 10 MB).
const MAX_CLIPBOARD: u64 = 64 * 1024 * 1024;

/// What `Capture` answers: the pixel file, its size in pixels, the screen's
/// scale, and the windows on it (x, y, width, height in screen points,
/// relative to the screen, front window first).
#[derive(Debug, Clone, Default)]
pub struct Captured {
    pub file: String,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub windows: Vec<(i32, i32, i32, i32)>,
}

/// Where the frozen screen is kept: the person's private runtime folder.
fn pixel_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("meridian-screen.rgba"))
}

impl Meridian {
    /// Draws the screen under the pointer into a picture and writes it out.
    pub fn capture_screen(&mut self) -> Result<Captured, String> {
        let output = self
            .output_at(self.pointer_location)
            .ok_or("there is no screen")?;
        let geo = self
            .space
            .output_geometry(&output)
            .ok_or("the screen has no position")?;
        let scale = output.current_scale().fractional_scale();
        let size = geo.size.to_f64().to_physical(scale).to_i32_round();
        let windows: Vec<(i32, i32, i32, i32)> = {
            let records: Vec<_> = self.layout.visible().cloned().collect();
            records
                .iter()
                .rev()
                // The window as seen: its frame, title bar included.
                .map(|r| {
                    let f = r.frame;
                    (f.x - geo.loc.x, f.y - geo.loc.y, f.w, f.h)
                })
                .filter(|(_, _, w, h)| *w > 0 && *h > 0)
                .collect()
        };

        let pixels = {
            let (backend, mut scene) = self.split();
            // The pointer is left out of screenshots.
            scene.pointer = SPoint::from((-1.0e9, -1.0e9));
            let renderer = crate::backend::renderer(backend).ok_or("not drawing yet")?;
            let elements = crate::render::output_elements(renderer, &mut scene, &output);
            let buffer_size = Size::from((size.w, size.h));
            let mut target: GlesRenderbuffer = renderer
                .create_buffer(Fourcc::Abgr8888, buffer_size)
                .map_err(|e| format!("no room to draw: {e}"))?;
            let mut framebuffer = renderer
                .bind(&mut target)
                .map_err(|e| format!("could not draw: {e}"))?;
            let mut damage = OutputDamageTracker::new(size, scale, Transform::Normal);
            damage
                .render_output(
                    renderer,
                    &mut framebuffer,
                    0,
                    &elements,
                    [0.0, 0.0, 0.0, 1.0],
                )
                .map_err(|e| format!("drawing failed: {e:?}"))?;
            let mapping = renderer
                .copy_framebuffer(
                    &framebuffer,
                    Rectangle::from_size(buffer_size),
                    Fourcc::Abgr8888,
                )
                .map_err(|e| format!("could not read the picture: {e}"))?;
            renderer
                .map_texture(&mapping)
                .map_err(|e| format!("could not read the picture: {e}"))?
                .to_vec()
        };
        // Drawing for the screenshot used the renderer: draw the screen
        // again so nothing is left half-updated.
        self.queue_redraw();

        let file = pixel_file().ok_or("no private folder")?;
        // Readable by this person only.
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&file)
            .map_err(|e| e.to_string())?;
        out.write_all(&pixels).map_err(|e| e.to_string())?;
        info!(w = size.w, h = size.h, "screen captured for a screenshot");
        Ok(Captured {
            file: file.to_string_lossy().into_owned(),
            width: size.w as u32,
            height: size.h as u32,
            scale,
            windows,
        })
    }

    /// A screenshot was saved: copy it and record it. `area` is what was
    /// taken ("area", "window" or "full screen").
    pub fn screenshot_taken(&mut self, path: &str, area: &str) {
        // The pixel file is not needed any more.
        if let Some(file) = pixel_file() {
            let _ = std::fs::remove_file(file);
        }
        let area = match area {
            "area" | "window" | "full screen" => area,
            _ => "area",
        };
        self.audit
            .send(meridian_audit::Event::Screenshot { area: area.into() });

        let path = std::path::Path::new(path);
        let is_png = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"));
        let small = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_CLIPBOARD);
        if !is_png || !small {
            return warn!("screenshot not copied: not a picture Meridian made");
        }
        let bytes: Arc<[u8]> = match std::fs::read(path) {
            Ok(b) => Arc::from(b),
            Err(err) => return warn!("screenshot not copied: {err}"),
        };
        let types = vec![IMAGE_TYPE.to_string()];
        set_data_device_selection(
            &self.display_handle,
            &self.seat,
            types.clone(),
            Offer::Image(bytes),
        );
        // X11 apps can paste it too.
        if let Some(xwm) = self.xwm.as_mut() {
            let _ = xwm.new_selection(
                smithay::wayland::selection::SelectionTarget::Clipboard,
                Some(types),
            );
        }
    }
}
