//! IT's rules for USB storage and Bluetooth devices, read the same way by
//! Nexus, the Wi-Fi and Bluetooth panel and meridian-daemon, which enforces
//! them for the whole computer (D72). Personal computers have no limits.

use crate::settings::{Layers, SettingsDirs, Source};
use crate::Purpose;

/// IT's rule for USB storage (`[security] usb_storage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsbRule {
    Allow,
    ReadOnly,
    Block,
}

impl UsbRule {
    /// From the setting's text ("allow", "read-only", "block"); anything
    /// unknown is read-only, the careful choice.
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            None | Some("allow") => UsbRule::Allow,
            Some("block") => UsbRule::Block,
            _ => UsbRule::ReadOnly,
        }
    }

    /// The rule in these settings (personal computers always allow).
    pub fn from_layers(layers: &Layers, purpose: Purpose) -> Self {
        if !purpose.is_organization() {
            return UsbRule::Allow;
        }
        let value = layers
            .get("security", "usb_storage")
            .and_then(|e| e.value.as_str().map(str::to_string));
        UsbRule::parse(value.as_deref())
    }

    /// IT's rule on this computer.
    pub fn current() -> Self {
        let (purpose, _) = crate::read_purpose(std::path::Path::new(crate::PURPOSE_FILE));
        let layers = Layers::load(&SettingsDirs::installed(false), purpose);
        UsbRule::from_layers(&layers, purpose)
    }
}

/// The kinds of Bluetooth device IT can allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BluetoothKind {
    Audio,
    Mouse,
    Keyboard,
    HearingAid,
}

impl BluetoothKind {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "audio" => Some(Self::Audio),
            "mouse" => Some(Self::Mouse),
            "keyboard" => Some(Self::Keyboard),
            "hearing-aid" => Some(Self::HearingAid),
            _ => None,
        }
    }
}

/// The Bluetooth limit on this computer: `None` = no limit, else the kinds
/// that may connect. On organization computers it is on when IT sets
/// `[bluetooth] limit_kinds = true` or sets the list
/// `[security] bluetooth_device_classes` in a policy file.
pub fn bluetooth_limit(layers: &Layers, purpose: Purpose) -> Option<Vec<BluetoothKind>> {
    if !purpose.is_organization() {
        return None;
    }
    let switched_on = layers
        .get("bluetooth", "limit_kinds")
        .and_then(|e| e.value.as_bool())
        .unwrap_or(false);
    let list = layers.get("security", "bluetooth_device_classes");
    let listed_by_it = list.as_ref().is_some_and(|e| e.source == Source::Policy);
    if !switched_on && !listed_by_it {
        return None;
    }
    let kinds = list
        .and_then(|e| e.value.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|v| v.as_str().and_then(BluetoothKind::parse))
        .collect();
    Some(kinds)
}

/// The Bluetooth limit on this computer (see [`bluetooth_limit`]).
pub fn current_bluetooth_limit() -> Option<Vec<BluetoothKind>> {
    let (purpose, _) = crate::read_purpose(std::path::Path::new(crate::PURPOSE_FILE));
    let layers = Layers::load(&SettingsDirs::installed(false), purpose);
    bluetooth_limit(&layers, purpose)
}

/// Whether a device may be used under the limit, from BlueZ's icon name
/// ("audio-headphones", "input-mouse"...). Hearing aids show as audio
/// devices. Unknown devices are refused.
pub fn bluetooth_allowed(icon: &str, kinds: &[BluetoothKind]) -> bool {
    let kind = if icon.starts_with("audio-") {
        if kinds.contains(&BluetoothKind::HearingAid) && icon == "audio-headset" {
            return true;
        }
        BluetoothKind::Audio
    } else if icon == "input-mouse" || icon == "input-tablet" {
        BluetoothKind::Mouse
    } else if icon == "input-keyboard" {
        BluetoothKind::Keyboard
    } else {
        return false;
    };
    kinds.contains(&kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings with this policy file, in a fresh folder (removed after).
    struct Dir(std::path::PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn layers(policy: &str) -> (Dir, Layers) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "meridian-device-rules-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let defaults = dir.join("defaults");
        let pol = dir.join("policy");
        let _ = std::fs::create_dir_all(&defaults);
        let _ = std::fs::create_dir_all(&pol);
        let _ = std::fs::write(
            defaults.join("security.toml"),
            "usb_storage = \"allow\"\nbluetooth_device_classes = [\"audio\", \"mouse\", \"keyboard\", \"hearing-aid\"]\n",
        )
        ;
        let _ = std::fs::write(defaults.join("bluetooth.toml"), "limit_kinds = false\n");
        let _ = std::fs::write(pol.join("10.toml"), policy);
        let dirs = SettingsDirs {
            defaults,
            policy: pol,
            user: None,
        };
        let l = Layers::load(&dirs, Purpose::Organization);
        (Dir(dir), l)
    }

    #[test]
    fn usb_rules_read_carefully() {
        assert_eq!(UsbRule::parse(None), UsbRule::Allow);
        assert_eq!(UsbRule::parse(Some("allow")), UsbRule::Allow);
        assert_eq!(UsbRule::parse(Some("read-only")), UsbRule::ReadOnly);
        assert_eq!(UsbRule::parse(Some("block")), UsbRule::Block);
        assert_eq!(UsbRule::parse(Some("whatever")), UsbRule::ReadOnly);
        let (_d, l) = layers("[security]\nusb_storage = \"block\"\n");
        assert_eq!(
            UsbRule::from_layers(&l, Purpose::Organization),
            UsbRule::Block
        );
        assert_eq!(UsbRule::from_layers(&l, Purpose::Personal), UsbRule::Allow);
    }

    #[test]
    fn bluetooth_is_limited_only_when_it_says_so() {
        let (_d, none) = layers("");
        assert_eq!(bluetooth_limit(&none, Purpose::Organization), None);
        let (_d, list) = layers("[security]\nbluetooth_device_classes = [\"audio\"]\n");
        assert_eq!(
            bluetooth_limit(&list, Purpose::Organization),
            Some(vec![BluetoothKind::Audio])
        );
        assert_eq!(bluetooth_limit(&list, Purpose::Personal), None);
        let (_d, switch) = layers("[bluetooth]\nlimit_kinds = true\n");
        assert_eq!(
            bluetooth_limit(&switch, Purpose::Organization).map(|k| k.len()),
            Some(4)
        );
    }

    #[test]
    fn only_allowed_kinds_may_connect() {
        let audio_mouse = [BluetoothKind::Audio, BluetoothKind::Mouse];
        assert!(bluetooth_allowed("audio-headphones", &audio_mouse));
        assert!(bluetooth_allowed("input-mouse", &audio_mouse));
        assert!(!bluetooth_allowed("input-keyboard", &audio_mouse));
        assert!(!bluetooth_allowed("phone", &audio_mouse));
        assert!(!bluetooth_allowed("computer", &audio_mouse));
        assert!(!bluetooth_allowed("", &audio_mouse));
        assert!(bluetooth_allowed(
            "audio-headset",
            &[BluetoothKind::HearingAid]
        ));
    }
}
