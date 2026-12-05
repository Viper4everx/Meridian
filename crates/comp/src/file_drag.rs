//! Dragging files out of Nexus into other apps (your answer after the
//! third-party app tests, D64). Nexus is drawn with a toolkit that can't
//! start a drag between apps, so it asks the compositor, which runs the
//! drag for it while the mouse button is still held down in Nexus.
//!
//! The app that gets the drop can ask for the files in three ways:
//! - `text/uri-list`: `file://` addresses, which most apps read;
//! - `application/vnd.portal.filetransfer`: a key from the document portal,
//!   so apps in a sandbox (Flatpak) are given the files;
//! - `text/plain`: the paths as text, for text fields.

use std::io::Write;
use std::os::fd::OwnedFd;

use smithay::input::pointer::GrabStartData;
use smithay::reexports::wayland_server::protocol::wl_data_device_manager::DndAction;
use smithay::utils::SERIAL_COUNTER;
use smithay::wayland::selection::data_device::{start_dnd, SourceMetadata};
use tracing::{info, warn};

use crate::state::Meridian;

pub const URI_LIST: &str = "text/uri-list";
pub const PORTAL: &str = "application/vnd.portal.filetransfer";
pub const TEXT: &str = "text/plain;charset=utf-8";

/// The only app allowed to start a file drag this way.
pub const NEXUS_APP: &str = "meridian-nexus";

/// The files being dragged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileDrag {
    pub paths: Vec<String>,
    /// The document portal's key, empty when there is none.
    pub key: String,
}

/// A path as a `file://` address: letters, digits and `/-._~` stay;
/// everything else (spaces, accents) is %-encoded.
pub fn file_uri(path: &str) -> String {
    let mut out = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

impl FileDrag {
    /// The kinds of data offered, best first.
    pub fn mime_types(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.key.is_empty() {
            out.push(PORTAL.to_string());
        }
        out.extend([URI_LIST.to_string(), TEXT.to_string()]);
        out
    }

    /// What the receiving app is sent for `mime`.
    pub fn data_for(&self, mime: &str) -> Option<String> {
        match mime {
            URI_LIST => Some(
                self.paths
                    .iter()
                    .map(|p| file_uri(p) + "\r\n")
                    .collect::<String>(),
            ),
            PORTAL if !self.key.is_empty() => Some(self.key.clone()),
            TEXT | "text/plain" => Some(self.paths.join("\n")),
            _ => None,
        }
    }
}

impl Meridian {
    /// Nexus asks to drag `paths`. Only while the button is still held
    /// down in a Nexus window; otherwise nothing happens.
    pub fn start_file_drag(&mut self, paths: Vec<String>, key: String) {
        let paths: Vec<String> = paths.into_iter().filter(|p| p.starts_with('/')).collect();
        if paths.is_empty() {
            return;
        }
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let Some(start): Option<GrabStartData<Meridian>> = pointer.grab_start_data() else {
            return;
        };
        let from_nexus = start
            .focus
            .as_ref()
            .and_then(|(surface, _)| self.id_for_surface(surface))
            .and_then(|id| self.managed(id))
            .is_some_and(|m| m.app == NEXUS_APP);
        if !from_nexus {
            warn!("a file drag was asked for outside Nexus; ignored");
            return;
        }
        let drag = FileDrag { paths, key };
        let metadata = SourceMetadata {
            mime_types: drag.mime_types(),
            dnd_action: DndAction::Copy,
        };
        info!(files = drag.paths.len(), "dragging files out of Nexus");
        self.file_drag = Some(drag);
        self.dragging_data = true;
        let dh = self.display_handle.clone();
        let seat = self.seat.clone();
        start_dnd(
            &dh,
            &seat,
            self,
            SERIAL_COUNTER.next_serial(),
            Some(start),
            None,
            metadata,
        );
    }

    /// The app that got the drop asks for the files.
    pub fn send_file_drag(&mut self, mime: &str, fd: OwnedFd) {
        let Some(text) = self.file_drag.as_ref().and_then(|d| d.data_for(mime)) else {
            return;
        };
        // Written on its own thread: the other app may read slowly.
        std::thread::spawn(move || {
            let mut file = std::fs::File::from(fd);
            let _ = file.write_all(text.as_bytes());
        });
    }

    /// The drag ended (dropped or cancelled).
    pub fn file_drag_ended(&mut self) {
        self.dragging_data = false;
        self.cursor_override = None;
        self.queue_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragged_files_are_offered_three_ways() {
        let drag = FileDrag {
            paths: vec![
                "/home/a/Documents/Hello from GTK.txt".into(),
                "/home/a/Pictures/b.png".into(),
            ],
            key: "1234".into(),
        };
        assert_eq!(drag.mime_types(), [PORTAL, URI_LIST, TEXT]);
        assert_eq!(
            drag.data_for(URI_LIST).as_deref(),
            Some("file:///home/a/Documents/Hello%20from%20GTK.txt\r\nfile:///home/a/Pictures/b.png\r\n")
        );
        assert_eq!(drag.data_for(PORTAL).as_deref(), Some("1234"));
        assert_eq!(
            drag.data_for(TEXT).as_deref(),
            Some("/home/a/Documents/Hello from GTK.txt\n/home/a/Pictures/b.png")
        );
        assert_eq!(drag.data_for("image/png"), None);
    }

    #[test]
    fn without_a_portal_key_only_addresses_and_text() {
        let drag = FileDrag {
            paths: vec!["/home/a/x".into()],
            key: String::new(),
        };
        assert_eq!(drag.mime_types(), [URI_LIST, TEXT]);
        assert_eq!(drag.data_for(PORTAL), None);
    }
}
