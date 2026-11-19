//! Clipboard history (blueprint 4.8): the last 5 copied text items, kept in
//! memory only, never anything an app marks as a password.
//!
//! On Wayland only the compositor sees every copy. When an app copies, the
//! compositor checks what kinds of content are offered, and if plain text
//! is one of them (and no password marker), reads the text on a background
//! thread and adds it here. The history is offered to the desktop menu over
//! D-Bus (desktops_bus.rs).
//!
//! X11 apps (through XWayland) share the same clipboard: copies are passed
//! between the two worlds (see the selection handlers in handlers.rs and
//! xwayland.rs).

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::sync::Arc;

use smithay::reexports::calloop::{channel, LoopHandle};
use tracing::warn;

use crate::state::Meridian;

/// How many items the history keeps.
pub const KEEP: usize = 5;
/// Longest text kept (64 KB). Longer copies are not kept at all.
pub const MAX_BYTES: usize = 64 * 1024;
/// The marker password managers and browsers put on copied passwords.
pub const PASSWORD_HINT: &str = "x-kde-passwordManagerHint";
/// The kinds of text Meridian offers when it copies an item again.
pub const TEXT_TYPES: &[&str] = &[
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "STRING",
    "TEXT",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub text: String,
    /// The app it was copied from ("brave"), or "unknown app".
    pub source: String,
}

/// The history, newest first.
#[derive(Debug, Default, Clone)]
pub struct History {
    items: VecDeque<Item>,
}

impl History {
    /// Adds a copy. A copy equal to one already listed moves it to the top;
    /// empty or overlong text is ignored. Returns whether it was kept.
    pub fn add(&mut self, text: String, source: String) -> bool {
        if text.trim().is_empty() || text.len() > MAX_BYTES {
            return false;
        }
        self.items.retain(|i| i.text != text);
        self.items.push_front(Item { text, source });
        self.items.truncate(KEEP);
        true
    }

    /// Moves an item to the top (it was copied again). Returns it.
    pub fn promote(&mut self, index: usize) -> Option<Item> {
        let item = self.items.remove(index)?;
        self.items.push_front(item.clone());
        Some(item)
    }

    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.iter()
    }
}

/// Does this copy carry the password marker?
pub fn is_password(mime_types: &[String]) -> bool {
    mime_types.iter().any(|m| m == PASSWORD_HINT)
}

/// The best plain-text kind on offer, if any.
pub fn wanted_mime(mime_types: &[String]) -> Option<&str> {
    TEXT_TYPES
        .iter()
        .find(|t| mime_types.iter().any(|m| m == *t))
        .copied()
}

/// What the compositor attaches to a clipboard it offers itself.
#[derive(Debug, Clone)]
pub enum Offer {
    /// Text copied again from the history.
    Text(Arc<str>),
    /// A copy made in an X11 app, passed on to Wayland apps.
    X11,
    /// A screenshot (PNG), copied by the screenshot tool.
    Image(Arc<[u8]>),
}

/// The kind of content a screenshot is offered as.
pub const IMAGE_TYPE: &str = "image/png";

/// Starts the reader side: copied text read on background threads arrives
/// here and is added to the history.
pub fn start(handle: &LoopHandle<'static, Meridian>, state: &mut Meridian) {
    let (sender, receiver) = channel::channel::<Item>();
    let inserted = handle.insert_source(receiver, |event, _, state| {
        if let channel::Event::Msg(item) = event {
            let source = item.source.clone();
            if state.clipboard.add(item.text, item.source) {
                state.audit.send(meridian_audit::Event::ClipboardCopied {
                    content_type: "text".into(),
                    source_app: source,
                });
                state.publish_clipboard();
            }
        }
    });
    match inserted {
        Ok(_) => state.clipboard_reader = Some(sender),
        Err(err) => warn!("clipboard history disabled: {err}"),
    }
}

/// Reads up to [`MAX_BYTES`] + 1 from the pipe on its own thread, then
/// posts the text if it was valid and short enough.
pub fn read_in_background(reader: std::io::PipeReader, source: String, to: channel::Sender<Item>) {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let limit = (MAX_BYTES + 1) as u64;
        if reader.take(limit).read_to_end(&mut bytes).is_err() || bytes.len() > MAX_BYTES {
            return;
        }
        if let Ok(text) = String::from_utf8(bytes) {
            let _ = to.send(Item { text, source });
        }
    });
}

/// Writes a picture into a pipe for an app pasting it, on its own thread.
pub fn write_bytes_in_background(bytes: Arc<[u8]>, fd: OwnedFd) {
    std::thread::spawn(move || {
        let mut file = std::fs::File::from(fd);
        let _ = file.write_all(&bytes);
    });
}

/// Writes text into a pipe for an app pasting it, on its own thread.
pub fn write_in_background(text: Arc<str>, fd: OwnedFd) {
    std::thread::spawn(move || {
        let mut file = std::fs::File::from(fd);
        let _ = file.write_all(text.as_bytes());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn keeps_five_newest_first() {
        let mut h = History::default();
        for i in 1..=7 {
            assert!(h.add(format!("item {i}"), "app".into()));
        }
        let texts: Vec<&str> = h.items().map(|i| i.text.as_str()).collect();
        assert_eq!(texts, ["item 7", "item 6", "item 5", "item 4", "item 3"]);
    }

    #[test]
    fn duplicates_move_up_and_empty_or_huge_text_is_ignored() {
        let mut h = History::default();
        h.add("a".into(), "x".into());
        h.add("b".into(), "x".into());
        h.add("a".into(), "y".into());
        let items: Vec<(&str, &str)> = h
            .items()
            .map(|i| (i.text.as_str(), i.source.as_str()))
            .collect();
        assert_eq!(items, [("a", "y"), ("b", "x")]);
        assert!(!h.add("   \n".into(), "x".into()));
        assert!(!h.add("x".repeat(MAX_BYTES + 1), "x".into()));
        assert_eq!(h.items().count(), 2);
    }

    #[test]
    fn copying_again_moves_to_the_top() {
        let mut h = History::default();
        h.add("a".into(), "x".into());
        h.add("b".into(), "x".into());
        assert_eq!(h.promote(1).map(|i| i.text), Some("a".into()));
        assert_eq!(h.items().next().map(|i| i.text.as_str()), Some("a"));
        assert_eq!(h.promote(9), None);
    }

    #[test]
    fn passwords_and_non_text_are_not_kept() {
        assert!(is_password(&s(&["text/plain", PASSWORD_HINT])));
        assert!(!is_password(&s(&["text/plain"])));
        assert_eq!(wanted_mime(&s(&["image/png"])), None);
        assert_eq!(
            wanted_mime(&s(&["text/html", "text/plain", "text/plain;charset=utf-8"])),
            Some("text/plain;charset=utf-8")
        );
        assert_eq!(wanted_mime(&s(&["UTF8_STRING"])), Some("UTF8_STRING"));
    }
}
