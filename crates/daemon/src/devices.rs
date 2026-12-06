//! IT's USB and Bluetooth rules for the whole computer (D72), on
//! organization computers. Nexus and the Bluetooth panel already follow
//! them; this makes every other program follow them too.
//!
//! - **USB storage** (`[security] usb_storage`): a udev rule, the kernel's
//!   own device rules. "block" switches off the storage part of USB
//!   devices (a keyboard in the same device keeps working); "read-only"
//!   makes USB disks and memory cards refuse writing, whatever program
//!   tries.
//! - **Bluetooth** (the limit in `meridian_config::device_rules`): devices
//!   of other kinds are blocked in the Bluetooth service (BlueZ), which
//!   then refuses to connect them. When IT lifts the limit, the devices
//!   Meridian blocked are unblocked.
//!
//! The rules are read when the service starts (like the other `[audit]`
//! and `[security]` system settings).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use meridian_config::device_rules::{self, BluetoothKind, UsbRule};
use tracing::{info, warn};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

/// udev reads rules from here; /run is emptied at every start-up, so the
/// rule is always the current one.
const USB_RULES: &str = "/run/udev/rules.d/70-meridian-usb.rules";
/// Bluetooth devices Meridian blocked, one address per line.
const BLOCKED_FILE: &str = "bluetooth-blocked";

/// The udev rule for IT's USB rule; `None` when everything is allowed.
pub fn usb_rules(rule: UsbRule) -> Option<String> {
    match rule {
        UsbRule::Allow => None,
        UsbRule::Block => Some(
            "# Meridian (D72): IT blocks USB storage. The storage part of every USB\n\
             # device is switched off; other parts (a keyboard) keep working.\n\
             ACTION!=\"remove\", SUBSYSTEM==\"usb\", ENV{DEVTYPE}==\"usb_interface\", \
             ATTR{bInterfaceClass}==\"08\", ATTR{authorized}=\"0\"\n"
                .to_string(),
        ),
        UsbRule::ReadOnly => Some(
            "# Meridian (D72): IT allows USB storage for reading only. USB disks and\n\
             # memory cards refuse writing, whatever program tries.\n\
             ACTION!=\"remove\", SUBSYSTEM==\"block\", ENV{ID_BUS}==\"usb\", \
             RUN+=\"/usr/sbin/blockdev --setro $devnode\"\n\
             ACTION!=\"remove\", SUBSYSTEM==\"block\", SUBSYSTEMS==\"mmc\", \
             RUN+=\"/usr/sbin/blockdev --setro $devnode\"\n"
                .to_string(),
        ),
    }
}

/// Writes (or removes) the USB rule and applies it to devices already
/// plugged in.
pub async fn apply_usb_rule() {
    let rule = UsbRule::current();
    let path = Path::new(USB_RULES);
    match usb_rules(rule) {
        Some(text) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = std::fs::write(path, text) {
                warn!(%e, "could not write the USB rule");
                return;
            }
            info!(?rule, "USB storage rule applied for the whole computer");
        }
        None => {
            if std::fs::remove_file(path).is_err() {
                return; // Nothing was there: nothing to undo.
            }
            info!("USB storage rule removed");
        }
    }
    for args in [
        &["control", "--reload"][..],
        &["trigger", "--action=change", "--subsystem-match=usb"],
        &["trigger", "--action=change", "--subsystem-match=block"],
    ] {
        let _ = tokio::process::Command::new("udevadm")
            .args(args)
            .status()
            .await;
    }
}

type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

/// One Bluetooth device as BlueZ describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtDevice {
    pub path: String,
    pub address: String,
    pub icon: String,
    pub blocked: bool,
}

fn devices(objects: &Objects) -> Vec<BtDevice> {
    objects
        .iter()
        .filter_map(|(path, ifaces)| {
            let props = ifaces.get("org.bluez.Device1")?;
            let text = |k: &str| match props.get(k).map(|v| &**v) {
                Some(Value::Str(s)) => s.to_string(),
                _ => String::new(),
            };
            Some(BtDevice {
                path: path.to_string(),
                address: text("Address"),
                icon: text("Icon"),
                blocked: matches!(props.get("Blocked").map(|v| &**v), Some(Value::Bool(true))),
            })
        })
        .collect()
}

/// What to do: devices to block (not allowed, not blocked yet) and, when
/// the limit is gone, devices Meridian blocked earlier to unblock.
pub fn plan<'a>(
    found: &'a [BtDevice],
    limit: Option<&[BluetoothKind]>,
    ours: &[String],
) -> (Vec<&'a BtDevice>, Vec<&'a BtDevice>) {
    match limit {
        Some(kinds) => (
            found
                .iter()
                .filter(|d| !d.blocked && !device_rules::bluetooth_allowed(&d.icon, kinds))
                .collect(),
            Vec::new(),
        ),
        None => (
            Vec::new(),
            found
                .iter()
                .filter(|d| d.blocked && ours.contains(&d.address))
                .collect(),
        ),
    }
}

async fn set_blocked(conn: &zbus::Connection, path: &str, blocked: bool) -> zbus::Result<()> {
    conn.call_method(
        Some("org.bluez"),
        path,
        Some("org.freedesktop.DBus.Properties"),
        "Set",
        &("org.bluez.Device1", "Blocked", Value::from(blocked)),
    )
    .await
    .map(|_| ())
}

fn read_ours(file: &Path) -> Vec<String> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// Keeps Bluetooth within IT's limit: checks every few seconds (BlueZ
/// may start later, and devices appear while people search).
pub async fn keep_bluetooth_limited(conn: zbus::Connection, state_dir: PathBuf) {
    let limit = device_rules::current_bluetooth_limit();
    let file = state_dir.join(BLOCKED_FILE);
    let mut ours = read_ours(&file);
    if limit.is_none() && ours.is_empty() {
        return; // No limit, nothing of ours to undo.
    }
    if let Some(kinds) = &limit {
        info!(
            ?kinds,
            "Bluetooth limited to these kinds for the whole computer"
        );
    }
    loop {
        let reply = conn
            .call_method(
                Some("org.bluez"),
                "/",
                Some("org.freedesktop.DBus.ObjectManager"),
                "GetManagedObjects",
                &(),
            )
            .await;
        if let Ok(objects) = reply.and_then(|r| r.body().deserialize::<Objects>()) {
            let found = devices(&objects);
            let (block, unblock) = plan(&found, limit.as_deref(), &ours);
            let mut changed = false;
            for d in block {
                match set_blocked(&conn, &d.path, true).await {
                    Ok(()) => {
                        info!(address = %d.address, icon = %d.icon, "Bluetooth device blocked (IT's limit)");
                        if !ours.contains(&d.address) {
                            ours.push(d.address.clone());
                            changed = true;
                        }
                    }
                    Err(e) => warn!(%e, "could not block a Bluetooth device"),
                }
            }
            for d in unblock {
                if set_blocked(&conn, &d.path, false).await.is_ok() {
                    info!(address = %d.address, "Bluetooth device unblocked (limit lifted)");
                }
            }
            if limit.is_none() {
                // Done once BlueZ answered; devices it has forgotten
                // need nothing.
                let _ = std::fs::remove_file(&file);
                return;
            }
            if changed {
                let _ = std::fs::write(&file, ours.join("\n"));
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_rules_match_it() {
        assert_eq!(usb_rules(UsbRule::Allow), None);
        let block = usb_rules(UsbRule::Block).unwrap_or_default();
        assert!(block.contains("ATTR{bInterfaceClass}==\"08\", ATTR{authorized}=\"0\""));
        let read = usb_rules(UsbRule::ReadOnly).unwrap_or_default();
        assert!(read.contains("ENV{ID_BUS}==\"usb\""));
        assert!(read.contains("SUBSYSTEMS==\"mmc\""));
        assert!(read.contains("blockdev --setro"));
    }

    fn dev(address: &str, icon: &str, blocked: bool) -> BtDevice {
        BtDevice {
            path: format!("/org/bluez/hci0/dev_{address}"),
            address: address.into(),
            icon: icon.into(),
            blocked,
        }
    }

    #[test]
    fn bluetooth_plan_blocks_others_and_undoes_only_ours() {
        let found = vec![
            dev("A", "audio-headphones", false),
            dev("B", "phone", false),
            dev("C", "computer", true),
            dev("D", "phone", true),
        ];
        let (block, unblock) = plan(&found, Some(&[BluetoothKind::Audio]), &[]);
        assert_eq!(
            block.iter().map(|d| d.address.as_str()).collect::<Vec<_>>(),
            ["B"]
        );
        assert!(unblock.is_empty());
        // Limit lifted: only what Meridian blocked is unblocked (D was
        // blocked by the person, so it stays).
        let (block, unblock) = plan(&found, None, &["C".to_string()]);
        assert!(block.is_empty());
        assert_eq!(
            unblock
                .iter()
                .map(|d| d.address.as_str())
                .collect::<Vec<_>>(),
            ["C"]
        );
    }
}
