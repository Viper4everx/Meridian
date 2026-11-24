//! Storage Devices in Nexus's sidebar (your answer, decision D35): USB
//! sticks, memory cards, portable drives and players, while plugged in.
//! They come from udisks2, the standard Linux drive service (not part of
//! GNOME), which also opens (mounts) and ejects them.
//!
//! IT's USB rule (`[security] usb_storage`: allow, read-only or block) is
//! followed when opening; see [`Rule`].

use std::collections::HashMap;
use std::path::PathBuf;

use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const BUS: &str = "org.freedesktop.UDisks2";
const FS: &str = "org.freedesktop.UDisks2.Filesystem";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";

/// One storage device that can be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// udisks' name for its file system (used to open and eject it).
    pub object: String,
    pub drive: String,
    /// "SanDisk Ultra" or the device's own label.
    pub name: String,
    pub bytes: u64,
    /// Where it is open, if it is.
    pub mounted: Option<PathBuf>,
}

impl Device {
    /// The name with its size, for the sidebar and the audit log.
    pub fn title(&self) -> String {
        if self.bytes == 0 {
            self.name.clone()
        } else {
            format!("{}, {}", self.name, super::files::human_size(self.bytes))
        }
    }
}

/// IT's rule for USB storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Allow,
    ReadOnly,
    Block,
}

impl Rule {
    /// From the setting's text ("allow", "read-only", "block"); anything
    /// unknown is read-only, the careful choice.
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            None | Some("allow") => Rule::Allow,
            Some("block") => Rule::Block,
            _ => Rule::ReadOnly,
        }
    }

    /// IT's rule on this computer (personal computers always allow).
    pub fn current() -> Self {
        let (purpose, _) =
            meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
        if !purpose.is_organization() {
            return Rule::Allow;
        }
        let layers = meridian_config::settings::Layers::load(
            &meridian_config::settings::SettingsDirs::installed(true),
            purpose,
        );
        let value = layers
            .get("security", "usb_storage")
            .and_then(|e| e.value.as_str().map(str::to_string));
        Rule::parse(value.as_deref())
    }
}

/// What udisks says about one file system, reduced to what matters here.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Raw {
    pub object: String,
    pub drive: String,
    pub hint_ignore: bool,
    pub label: String,
    pub bytes: u64,
    pub mount_points: Vec<PathBuf>,
    pub removable: bool,
    pub bus: String,
    pub vendor: String,
    pub model: String,
}

/// Which file systems are storage devices people plug in: on a removable
/// drive or one on USB, a card reader or FireWire, and not hidden.
pub fn choose(raw: Vec<Raw>) -> Vec<Device> {
    let mut out: Vec<Device> = raw
        .into_iter()
        .filter(|r| !r.hint_ignore)
        // Never the stick or disc Meridian itself is running from (live
        // mode): ejecting it would pull the system away.
        .filter(|r| {
            !r.mount_points
                .iter()
                .any(|m| m.starts_with("/run/live") || m.starts_with("/lib/live"))
        })
        .filter(|r| r.removable || matches!(r.bus.as_str(), "usb" | "sdio" | "ieee1394"))
        .map(|r| {
            let made = format!("{} {}", r.vendor.trim(), r.model.trim())
                .trim()
                .to_string();
            let name = if !r.label.trim().is_empty() {
                r.label.trim().to_string()
            } else if !made.is_empty() {
                made
            } else {
                "Storage device".to_string()
            };
            Device {
                object: r.object,
                drive: r.drive,
                name,
                bytes: r.bytes,
                mounted: r.mount_points.into_iter().next(),
            }
        })
        .collect();
    out.sort_by(|a, b| a.object.cmp(&b.object));
    out
}

type Props = HashMap<String, OwnedValue>;

fn get<'a>(p: &'a Props, key: &str) -> Option<&'a Value<'a>> {
    p.get(key).map(|v| &**v)
}

fn bool_of(p: &Props, key: &str) -> bool {
    matches!(get(p, key), Some(Value::Bool(true)))
}

fn u64_of(p: &Props, key: &str) -> u64 {
    match get(p, key) {
        Some(Value::U64(n)) => *n,
        _ => 0,
    }
}

fn str_of(p: &Props, key: &str) -> String {
    match get(p, key) {
        Some(Value::Str(s)) => s.to_string(),
        Some(Value::ObjectPath(o)) => o.to_string(),
        _ => String::new(),
    }
}

/// Byte strings ending in a 0, as udisks sends paths.
fn paths_of(p: &Props, key: &str) -> Vec<PathBuf> {
    let Some(Value::Array(list)) = get(p, key) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|item| match item {
            Value::Array(bytes) => {
                let raw: Vec<u8> = bytes
                    .iter()
                    .filter_map(|b| match b {
                        Value::U8(b) => Some(*b),
                        _ => None,
                    })
                    .take_while(|b| *b != 0)
                    .collect();
                use std::os::unix::ffi::OsStringExt;
                Some(PathBuf::from(std::ffi::OsString::from_vec(raw)))
            }
            _ => None,
        })
        .collect()
}

/// Every storage device plugged in now. Empty if udisks isn't running.
pub async fn list() -> Vec<Device> {
    let Ok(conn) = zbus::Connection::system().await else {
        return Vec::new();
    };
    let reply = conn
        .call_method(
            Some(BUS),
            "/org/freedesktop/UDisks2",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .await;
    let Ok(reply) = reply else { return Vec::new() };
    let Ok(objects) = reply
        .body()
        .deserialize::<HashMap<OwnedObjectPath, HashMap<String, Props>>>()
    else {
        return Vec::new();
    };
    let empty = Props::new();
    let raw = objects
        .iter()
        .filter_map(|(path, ifaces)| {
            let fs = ifaces.get(FS)?;
            let block = ifaces.get(BLOCK)?;
            let drive_path = str_of(block, "Drive");
            let drive = objects
                .iter()
                .find(|(p, _)| p.as_str() == drive_path)
                .and_then(|(_, i)| i.get(DRIVE))
                .unwrap_or(&empty);
            Some(Raw {
                object: path.to_string(),
                drive: drive_path,
                hint_ignore: bool_of(block, "HintIgnore")
                    || bool_of(block, "HintSystem") && !bool_of(drive, "Removable"),
                label: str_of(block, "IdLabel"),
                bytes: u64_of(block, "Size"),
                mount_points: paths_of(fs, "MountPoints"),
                removable: bool_of(drive, "Removable") || bool_of(drive, "MediaRemovable"),
                bus: str_of(drive, "ConnectionBus"),
                vendor: str_of(drive, "Vendor"),
                model: str_of(drive, "Model"),
            })
        })
        .collect();
    choose(raw)
}

/// Opens a device (read-only if `read_only`); answers where.
pub async fn mount(device: &Device, read_only: bool) -> Result<PathBuf, String> {
    let conn = zbus::Connection::system()
        .await
        .map_err(|e| e.to_string())?;
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    if read_only {
        options.insert("options", Value::from("ro"));
    }
    let reply = conn
        .call_method(
            Some(BUS),
            device.object.as_str(),
            Some(FS),
            "Mount",
            &(options,),
        )
        .await
        .map_err(|e| e.to_string())?;
    let path: String = reply.body().deserialize().map_err(|e| e.to_string())?;
    Ok(PathBuf::from(path))
}

/// Closes a device and switches it off, so it is safe to unplug.
pub async fn eject(device: &Device) -> Result<(), String> {
    let conn = zbus::Connection::system()
        .await
        .map_err(|e| e.to_string())?;
    let none: HashMap<&str, Value<'_>> = HashMap::new();
    if device.mounted.is_some() {
        conn.call_method(
            Some(BUS),
            device.object.as_str(),
            Some(FS),
            "Unmount",
            &(&none,),
        )
        .await
        .map_err(|_| "Something on it is still open. Close it and try again.".to_string())?;
    }
    if !device.drive.is_empty() && device.drive != "/" {
        // Not every device can be switched off; it is safe once closed.
        let _ = conn
            .call_method(
                Some(BUS),
                device.drive.as_str(),
                Some(DRIVE),
                "PowerOff",
                &(&none,),
            )
            .await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(object: &str) -> Raw {
        Raw {
            object: object.into(),
            ..Raw::default()
        }
    }

    #[test]
    fn only_devices_people_plug_in_are_listed() {
        let stick = Raw {
            bus: "usb".into(),
            vendor: "SanDisk".into(),
            model: "Ultra ".into(),
            bytes: 32_000_000_000,
            ..raw("/sdb1")
        };
        let card = Raw {
            removable: true,
            label: "CAMERA".into(),
            mount_points: vec!["/media/a/CAMERA".into()],
            ..raw("/mmc1")
        };
        let internal = Raw {
            bus: "sata".into(),
            ..raw("/sda1")
        };
        let hidden = Raw {
            bus: "usb".into(),
            hint_ignore: true,
            ..raw("/sdc1")
        };
        let live = Raw {
            bus: "usb".into(),
            mount_points: vec!["/run/live/medium".into()],
            ..raw("/sdd1")
        };
        let found = choose(vec![stick, card, internal, hidden, live]);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "CAMERA");
        assert_eq!(found[0].mounted, Some("/media/a/CAMERA".into()));
        assert_eq!(found[1].title(), "SanDisk Ultra, 32 GB");
        let nameless = choose(vec![Raw {
            removable: true,
            ..raw("/x")
        }]);
        assert_eq!(nameless[0].name, "Storage device");
    }

    #[test]
    fn it_rules_read_carefully() {
        assert_eq!(Rule::parse(None), Rule::Allow);
        assert_eq!(Rule::parse(Some("allow")), Rule::Allow);
        assert_eq!(Rule::parse(Some("read-only")), Rule::ReadOnly);
        assert_eq!(Rule::parse(Some("block")), Rule::Block);
        assert_eq!(Rule::parse(Some("whatever")), Rule::ReadOnly);
    }
}
