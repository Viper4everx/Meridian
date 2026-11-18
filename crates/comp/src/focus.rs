//! Who gets the keyboard.
//!
//! Usually an app's Wayland surface. X11 apps (VLC) need one more step: the
//! X11 side must also be told which of its windows has the focus, or the
//! keys go to whichever X11 window happens to be under the pointer, or
//! nowhere. Smithay's `X11Surface` does both steps, so the keyboard focus is
//! one or the other.

use std::borrow::Cow;

use smithay::backend::input::KeyState;
use smithay::input::keyboard::{KeyboardTarget, KeysymHandle, ModifiersState};
use smithay::input::Seat;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Serial};
use smithay::wayland::seat::WaylandFocus;
use smithay::xwayland::X11Surface;

use crate::state::Meridian;

#[derive(Debug, Clone, PartialEq)]
pub enum KeyFocus {
    /// A Wayland app, the lock screen or a panel.
    Surface(WlSurface),
    /// An X11 app's window.
    X11(X11Surface),
}

/// The Wayland surface behind it (X11 windows have one too, through
/// XWayland), for copy and paste.
impl WaylandFocus for KeyFocus {
    fn wl_surface(&self) -> Option<Cow<'_, WlSurface>> {
        match self {
            Self::Surface(s) => Some(Cow::Borrowed(s)),
            Self::X11(x) => x.wl_surface().map(Cow::Owned),
        }
    }
}

impl IsAlive for KeyFocus {
    fn alive(&self) -> bool {
        match self {
            Self::Surface(s) => s.alive(),
            Self::X11(x) => x.alive(),
        }
    }
}

impl KeyboardTarget<Meridian> for KeyFocus {
    fn enter(
        &self,
        seat: &Seat<Meridian>,
        data: &mut Meridian,
        keys: Vec<KeysymHandle<'_>>,
        serial: Serial,
    ) {
        match self {
            Self::Surface(s) => KeyboardTarget::enter(s, seat, data, keys, serial),
            Self::X11(x) => KeyboardTarget::enter(x, seat, data, keys, serial),
        }
    }

    fn leave(&self, seat: &Seat<Meridian>, data: &mut Meridian, serial: Serial) {
        match self {
            Self::Surface(s) => KeyboardTarget::leave(s, seat, data, serial),
            Self::X11(x) => KeyboardTarget::leave(x, seat, data, serial),
        }
    }

    fn key(
        &self,
        seat: &Seat<Meridian>,
        data: &mut Meridian,
        key: KeysymHandle<'_>,
        state: KeyState,
        serial: Serial,
        time: u32,
    ) {
        match self {
            Self::Surface(s) => KeyboardTarget::key(s, seat, data, key, state, serial, time),
            Self::X11(x) => KeyboardTarget::key(x, seat, data, key, state, serial, time),
        }
    }

    fn modifiers(
        &self,
        seat: &Seat<Meridian>,
        data: &mut Meridian,
        modifiers: ModifiersState,
        serial: Serial,
    ) {
        match self {
            Self::Surface(s) => KeyboardTarget::modifiers(s, seat, data, modifiers, serial),
            Self::X11(x) => KeyboardTarget::modifiers(x, seat, data, modifiers, serial),
        }
    }
}
