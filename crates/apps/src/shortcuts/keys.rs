//! Reading keys: their names, and what the recorder sees.

use super::*;

/// The key's name the way the compositor names it (xkb key names, lower
/// case: "d", "right", "space", "eacute").
pub(super) fn key_name(key: &Key) -> Option<String> {
    match key {
        Key::Named(named) => {
            let name = match named {
                Named::ArrowRight => "right",
                Named::ArrowLeft => "left",
                Named::ArrowUp => "up",
                Named::ArrowDown => "down",
                Named::Space => "space",
                Named::Enter => "return",
                Named::Tab => "tab",
                Named::Home => "home",
                Named::End => "end",
                Named::PageUp => "prior",
                Named::PageDown => "next",
                Named::Insert => "insert",
                Named::Delete => "delete",
                Named::Backspace => "backspace",
                Named::F1 => "f1",
                Named::F2 => "f2",
                Named::F3 => "f3",
                Named::F4 => "f4",
                Named::F5 => "f5",
                Named::F6 => "f6",
                Named::F7 => "f7",
                Named::F8 => "f8",
                Named::F9 => "f9",
                Named::F10 => "f10",
                Named::F11 => "f11",
                Named::F12 => "f12",
                _ => return None,
            };
            Some(name.to_string())
        }
        Key::Character(c) => {
            let ch = c.chars().next()?.to_lowercase().next()?;
            let sym = xkbcommon::xkb::utf32_to_keysym(ch as u32);
            let name = xkbcommon::xkb::keysym_get_name(sym);
            (!name.is_empty() && name != "NoSymbol").then(|| name.to_ascii_lowercase())
        }
        Key::Unidentified => None,
    }
}

pub(super) fn is_modifier(key: &Key) -> bool {
    matches!(
        key,
        Key::Named(
            Named::Control
                | Named::Alt
                | Named::Shift
                | Named::Super
                | Named::Meta
                | Named::AltGraph
        )
    )
}

/// What a key press means while recording.
pub(super) fn record_event(key: &Key, mods: Modifiers) -> Option<RecordEvent> {
    if *key == Key::Named(Named::Escape) && !mods.control() && !mods.alt() {
        return Some(RecordEvent::Escape);
    }
    if is_modifier(key) {
        return Some(RecordEvent::Key(None));
    }
    let name = key_name(key)?;
    Some(RecordEvent::Key(Some(KeyCombo {
        mods: Mods {
            ctrl: mods.control(),
            alt: mods.alt(),
            shift: mods.shift(),
            logo: mods.logo(),
        },
        key: name,
    })))
}
