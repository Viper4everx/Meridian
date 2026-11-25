//! What a Flatpak app can reach outside its sandbox, in plain words (each
//! app's page in App Center). Read from the `permissions` part of Flathub's
//! summary of the app (the same rules as the app's own Flatpak metadata).

use serde_json::Value;

/// One line on the app page. `important` lines are shown first and marked:
/// they let the app reach your files, devices or other programs widely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permission {
    pub text: String,
    pub important: bool,
}

fn list<'a>(v: &'a Value, key: &str) -> Vec<&'a str> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

/// A folder name for people: "xdg-download" → "Downloads".
fn folder(name: &str) -> Option<&'static str> {
    Some(match name {
        "xdg-download" => "Downloads",
        "xdg-documents" => "Documents",
        "xdg-music" => "Music",
        "xdg-pictures" => "Pictures",
        "xdg-videos" => "Videos",
        "xdg-desktop" => "Desktop",
        "xdg-public-share" => "Public",
        "xdg-templates" => "Templates",
        _ => return None,
    })
}

/// The app's permissions in plain words, important ones first. An app
/// with none of note gets one reassuring line.
pub fn plain_words(permissions: &Value) -> Vec<Permission> {
    let mut out: Vec<Permission> = Vec::new();
    let mut add = |text: String, important: bool| {
        if !out.iter().any(|p| p.text == text) {
            out.push(Permission { text, important });
        }
    };
    let shared = list(permissions, "shared");
    let sockets = list(permissions, "sockets");
    let devices = list(permissions, "devices");
    let filesystems = list(permissions, "filesystems");

    for f in &filesystems {
        let (path, mode) = f.split_once(':').unwrap_or((f, "rw"));
        let read_only = mode == "ro";
        let verb = if read_only { "read" } else { "read and change" };
        match path {
            "host" => add(format!("Can {verb} all files on the computer"), true),
            "host-os" | "host-etc" => add("Can read the computer's system files".into(), true),
            "home" | "~" => add(format!("Can {verb} all your files"), true),
            p => {
                if let Some(name) = folder(p) {
                    add(format!("Can {verb} your {name} folder"), false);
                } else if let Some(rest) = p.strip_prefix("~/") {
                    if !rest.starts_with('.') {
                        add(format!("Can {verb} the folder ~/{rest}"), false);
                    }
                }
            }
        }
    }
    if devices.contains(&"all") {
        add(
            "Can use all devices, such as the camera and microphone".into(),
            true,
        );
    }
    if sockets.contains(&"system-bus") || sockets.contains(&"session-bus") {
        add("Can talk to every other program and service".into(), true);
    }
    let session_talk: Vec<&str> = permissions
        .get("session-bus")
        .map(|b| list(b, "talk"))
        .unwrap_or_default();
    if session_talk.contains(&"org.freedesktop.Flatpak") {
        add("Can run programs outside its sandbox".into(), true);
    }
    if sockets.contains(&"ssh-auth") {
        add("Can use your SSH keys".into(), true);
    }
    if sockets.contains(&"x11") {
        add(
            "Uses the older X11 display system, which lets it see other windows".into(),
            true,
        );
    }
    if shared.contains(&"network") {
        add("Can use the internet".into(), false);
    }
    if sockets.contains(&"pulseaudio") {
        add("Can play sound and use the microphone".into(), false);
    }
    if session_talk.contains(&"org.freedesktop.secrets") {
        add("Can use your saved passwords".into(), false);
    }
    if sockets.contains(&"cups") {
        add("Can print".into(), false);
    }
    if sockets.contains(&"pcsc") {
        add("Can use smart cards".into(), false);
    }
    if devices.contains(&"input") {
        add("Can use game controllers".into(), false);
    }
    if out.is_empty() {
        out.push(Permission {
            text: "No special permissions: it stays in its own sandbox".into(),
            important: false,
        });
    }
    out.sort_by_key(|p| !p.important);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(v: &Value) -> Vec<(String, bool)> {
        plain_words(v)
            .into_iter()
            .map(|p| (p.text, p.important))
            .collect()
    }

    #[test]
    fn a_calculator_only_uses_the_internet() {
        let v: Value = serde_json::from_str(
            r#"{"session-bus":null,"sockets":["fallback-x11","wayland"],"devices":["dri"],"filesystems":null,"shared":["ipc","network"]}"#,
        )
        .unwrap_or_default();
        assert_eq!(texts(&v), vec![("Can use the internet".into(), false)]);
    }

    #[test]
    fn a_browser_lists_more_with_important_ones_first() {
        let v: Value = serde_json::from_str(
            r#"{"filesystems":["xdg-config/gtk-3.0:ro","xdg-download","/run/udev:ro"],"sockets":["x11","wayland","pulseaudio","cups","pcsc"],"shared":["network","ipc"],"devices":["all"]}"#,
        )
        .unwrap_or_default();
        let t = texts(&v);
        assert_eq!(
            t[0],
            (
                "Can use all devices, such as the camera and microphone".into(),
                true
            )
        );
        assert!(t.contains(&("Can read and change your Downloads folder".into(), false)));
        assert!(t.contains(&("Can print".into(), false)));
        let first_plain = t.iter().position(|(_, i)| !i).unwrap_or(0);
        assert!(t[first_plain..].iter().all(|(_, i)| !i));
    }

    #[test]
    fn home_and_read_only_folders() {
        let v: Value =
            serde_json::from_str(r#"{"filesystems":["home","xdg-pictures:ro","~/Games"]}"#)
                .unwrap_or_default();
        let t = texts(&v);
        assert_eq!(t[0], ("Can read and change all your files".into(), true));
        assert!(t.contains(&("Can read your Pictures folder".into(), false)));
        assert!(t.contains(&("Can read and change the folder ~/Games".into(), false)));
    }

    #[test]
    fn nothing_special() {
        let v: Value = serde_json::from_str(r#"{"sockets":["wayland"]}"#).unwrap_or_default();
        assert_eq!(
            texts(&v),
            vec![(
                "No special permissions: it stays in its own sandbox".into(),
                false
            )]
        );
    }
}
