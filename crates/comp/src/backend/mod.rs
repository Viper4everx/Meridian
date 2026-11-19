//! Backends: how the compositor reaches the screen, keyboard and mouse.
//!
//! * `udev`: real hardware. Draws on the screens through the graphics card
//!   (DRM/KMS), reads keyboards and touchpads (libinput), and asks the system
//!   for permission to use them (libseat/logind). This is the normal session.
//! * `winit`: a window inside another desktop, for development only.

pub mod udev;
pub mod winit;

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::ImportDma;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;

use crate::state::Meridian;

pub enum Backend {
    /// Before the backend is set up.
    Starting,
    Winit(winit::WinitData),
    Udev(udev::UdevData),
}

/// Asks for the screens to be redrawn soon.
pub fn queue_redraw(state: &mut Meridian) {
    match &mut state.backend {
        Backend::Starting => {}
        Backend::Winit(data) => data.request_redraw(),
        Backend::Udev(_) => udev::queue_redraw(state),
    }
}

/// Lets the GPU start reading an app's new picture early.
pub fn early_import(state: &mut Meridian, surface: &WlSurface) {
    if let Backend::Udev(data) = &mut state.backend {
        data.early_import(surface);
    }
}

/// Checks that the GPU can use a buffer an app wants to share with it.
pub fn import_dmabuf(state: &mut Meridian, dmabuf: &Dmabuf) -> bool {
    renderer(&mut state.backend).is_some_and(|r| r.import_dmabuf(dmabuf, None).is_ok())
}

/// The renderer, once the backend is running.
pub fn renderer(backend: &mut Backend) -> Option<&mut GlesRenderer> {
    match backend {
        Backend::Starting => None,
        Backend::Winit(data) => Some(data.backend.renderer()),
        Backend::Udev(data) => data.renderer.as_mut(),
    }
}

/// Ctrl+Alt+F1…F12: switch to a text console (real hardware only).
pub fn switch_vt(state: &mut Meridian, vt: i32) {
    if let Backend::Udev(data) = &mut state.backend {
        data.switch_vt(vt);
    }
}
