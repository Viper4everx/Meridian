//! Wi-Fi, Bluetooth and Airplane mode for the Wi-Fi panel (Milestone 9
//! part 3), through NetworkManager's `nmcli` and BlueZ's `bluetoothctl`.
//! The readers and the Airplane mode rules are plain logic, tested below.

use std::path::PathBuf;

// ------------------------------------------------------------------ Wi-Fi

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub ssid: String,
    /// 0 to 100.
    pub signal: u8,
    pub secured: bool,
    pub connected: bool,
    /// Saved before: connects without asking for the password.
    pub known: bool,
    /// nmcli's security words ("WPA2", "WPA2 WPA3", "WPA2 802.1X").
    pub security: String,
}

/// How a password network is set up: WPA2 (and mixed) networks use
/// "wpa-psk", WPA3-only ones "sae". Enterprise networks (802.1X, a user
/// name and password) are not supported by the panel yet: None.
pub fn key_mgmt(security: &str) -> Option<&'static str> {
    let words: Vec<&str> = security.split_whitespace().collect();
    if words.iter().any(|w| w.contains("802.1X")) {
        return None;
    }
    let wpa2 = words
        .iter()
        .any(|w| *w == "WPA1" || *w == "WPA2" || *w == "WPA");
    if !wpa2 && words.contains(&"WPA3") {
        Some("sae")
    } else {
        Some("wpa-psk")
    }
}

impl Network {
    /// 0 to 3 bars, like the bar's symbol.
    pub fn bars(&self) -> u8 {
        match self.signal {
            0..=24 => 0,
            25..=49 => 1,
            50..=74 => 2,
            _ => 3,
        }
    }
}

/// Splits one line of `nmcli -t` output: fields are separated by `:`, and a
/// `:` or `\` inside a field is written `\:` or `\\`.
pub fn split_terse(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    if let Some(f) = fields.last_mut() {
                        f.push(next);
                    }
                }
            }
            ':' => fields.push(String::new()),
            c => {
                if let Some(f) = fields.last_mut() {
                    f.push(c);
                }
            }
        }
    }
    fields
}

/// Reads `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY device wifi list`.
/// Hidden networks (no name) are left out; the same name seen on several
/// access points is listed once, with the best signal. Connected first,
/// then by signal.
pub fn parse_networks(text: &str, known: &[String]) -> Vec<Network> {
    let mut out: Vec<Network> = Vec::new();
    for line in text.lines() {
        let f = split_terse(line);
        if f.len() < 4 || f[1].is_empty() {
            continue;
        }
        let net = Network {
            ssid: f[1].clone(),
            signal: f[2].parse().unwrap_or(0),
            secured: !f[3].is_empty() && f[3] != "--",
            connected: f[0] == "*",
            known: known.contains(&f[1]),
            security: if f[3] == "--" {
                String::new()
            } else {
                f[3].clone()
            },
        };
        match out.iter_mut().find(|n| n.ssid == net.ssid) {
            Some(n) => {
                n.connected |= net.connected;
                n.signal = n.signal.max(net.signal);
            }
            None => out.push(net),
        }
    }
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then(b.signal.cmp(&a.signal)));
    out
}

/// Names of saved Wi-Fi connections, from
/// `nmcli -t -f NAME,TYPE connection show`.
pub fn parse_known(text: &str) -> Vec<String> {
    text.lines()
        .map(split_terse)
        .filter(|f| f.len() >= 2 && f[1] == "802-11-wireless")
        .map(|f| f[0].clone())
        .collect()
}

/// The computer has a Wi-Fi adapter: `nmcli -t -f TYPE device` lists "wifi".
pub fn has_wifi(devices: &str) -> bool {
    devices.lines().any(|l| l.trim() == "wifi")
}

/// The file `nmcli` reads the password from (never on the command line,
/// where other programs could see it).
pub fn password_file_text(password: &str) -> String {
    format!("802-11-wireless-security.psk:{password}\n")
}

// -------------------------------------------------------------- Bluetooth

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtDevice {
    pub address: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    /// BlueZ's kind, like "audio-headset" or "input-mouse" (may be empty).
    pub icon: String,
}

/// Reads `bluetoothctl devices [Paired|Connected]`: "Device AA:BB:… Name".
pub fn parse_bt_devices(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix("Device ")?;
            let (addr, name) = rest.split_once(' ').unwrap_or((rest, ""));
            (addr.len() == 17).then(|| (addr.to_string(), name.trim().to_string()))
        })
        .collect()
}

/// From `bluetoothctl show`: is there an adapter, and is it on?
pub fn parse_bt_show(text: &str) -> (bool, bool) {
    let present = text.lines().any(|l| l.starts_with("Controller "));
    let powered = text.lines().any(|l| l.trim() == "Powered: yes");
    (present, present && powered)
}

/// From `bluetoothctl info ADDRESS`: the "Icon:" line.
pub fn parse_bt_icon(text: &str) -> String {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("Icon:").map(|v| v.trim().to_string()))
        .unwrap_or_default()
}

/// Blueprint 4.10: when IT limits Bluetooth, only audio (headphones, speakers,
/// hearing aids), mice and keyboards.
pub fn allowed_when_limited(icon: &str) -> bool {
    icon.starts_with("audio-") || icon == "input-mouse" || icon == "input-keyboard"
}

// --------------------------------------------------------- Airplane mode

/// What was on before Airplane mode, to put back exactly that afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Before {
    pub wifi: bool,
    pub bluetooth: bool,
}

/// What the radios should be switched to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Radios {
    pub wifi: bool,
    pub bluetooth: bool,
}

/// Airplane mode's state: `Some(before)` while on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Airplane {
    pub before: Option<Before>,
}

impl Airplane {
    pub fn on(&self) -> bool {
        self.before.is_some()
    }

    /// The Airplane tile was pressed with the radios as they are now.
    /// Returns what to switch the radios to.
    pub fn toggle(&mut self, now: Radios) -> Radios {
        match self.before.take() {
            None => {
                self.before = Some(Before {
                    wifi: now.wifi,
                    bluetooth: now.bluetooth,
                });
                Radios {
                    wifi: false,
                    bluetooth: false,
                }
            }
            Some(b) => Radios {
                wifi: b.wifi,
                bluetooth: b.bluetooth,
            },
        }
    }

    /// Wi-Fi or Bluetooth was turned on by hand during Airplane mode:
    /// Airplane mode ends there (nothing else is turned back on).
    pub fn radio_turned_on(&mut self) {
        self.before = None;
    }

    pub fn to_text(self) -> String {
        match self.before {
            None => String::new(),
            Some(b) => format!("wifi = {}\nbluetooth = {}\n", b.wifi, b.bluetooth),
        }
    }

    pub fn from_text(text: &str) -> Self {
        let get = |k: &str| {
            text.lines().find_map(|l| {
                let (key, v) = l.split_once('=')?;
                (key.trim() == k).then(|| v.trim() == "true")
            })
        };
        match (get("wifi"), get("bluetooth")) {
            (Some(wifi), Some(bluetooth)) => Self {
                before: Some(Before { wifi, bluetooth }),
            },
            _ => Self::default(),
        }
    }
}

/// Kept across restarts: ~/.local/state/meridian/airplane.toml (exists only
/// while Airplane mode is on).
pub fn airplane_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(base.join("meridian/airplane.toml"))
}

pub fn load_airplane() -> Airplane {
    airplane_file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| Airplane::from_text(&t))
        .unwrap_or_default()
}

pub fn save_airplane(a: Airplane) {
    let Some(path) = airplane_file() else { return };
    let result = if a.on() {
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, a.to_text()))
    } else {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    };
    if let Err(err) = result {
        tracing::warn!("airplane mode: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terse_fields_keep_escaped_colons() {
        assert_eq!(
            split_terse("*:Café\\: guests:70:WPA2"),
            ["*", "Café: guests", "70", "WPA2"]
        );
        assert_eq!(split_terse(" :a\\\\b::"), [" ", "a\\b", "", ""]);
    }

    #[test]
    fn networks_are_listed_once_connected_first() {
        let text = " :Office:40:WPA2\n*:Home:62:WPA2\n :Office:80:WPA2\n :Cafe:90:\n :::WPA2\n :Library:20:--\n";
        let nets = parse_networks(text, &["Office".to_string()]);
        let names: Vec<&str> = nets.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(names, ["Home", "Cafe", "Office", "Library"]);
        assert!(nets[0].connected && nets[0].secured);
        assert!(!nets[1].secured, "an open network");
        assert_eq!(nets[2].signal, 80, "the best access point");
        assert!(nets[2].known && !nets[0].known);
        assert!(!nets[3].secured);
        assert_eq!(nets[1].bars(), 3);
        assert_eq!(nets[3].bars(), 0);
        let known = parse_known("Home:802-11-wireless\nWired connection 1:802-3-ethernet\n");
        assert_eq!(known, ["Home"]);
        assert!(has_wifi("ethernet\nwifi\nloopback\n"));
        assert!(!has_wifi("ethernet\nloopback\n"));
        assert_eq!(
            password_file_text("a:b"),
            "802-11-wireless-security.psk:a:b\n"
        );
        assert_eq!(nets[0].security, "WPA2");
        assert_eq!(nets[3].security, "");
    }

    #[test]
    fn security_types() {
        assert_eq!(key_mgmt("WPA2"), Some("wpa-psk"));
        assert_eq!(key_mgmt("WPA1 WPA2"), Some("wpa-psk"));
        assert_eq!(
            key_mgmt("WPA2 WPA3"),
            Some("wpa-psk"),
            "mixed: WPA2 works everywhere"
        );
        assert_eq!(key_mgmt("WPA3"), Some("sae"));
        assert_eq!(key_mgmt("WPA2 802.1X"), None);
    }

    #[test]
    fn bluetooth_readers() {
        let d = parse_bt_devices(
            "Device 00:1A:7D:DA:71:13 Jabra Elite\nDevice 11:22:33:44:55:66\nnot a device\n",
        );
        assert_eq!(
            d,
            [
                ("00:1A:7D:DA:71:13".to_string(), "Jabra Elite".to_string()),
                ("11:22:33:44:55:66".to_string(), String::new()),
            ]
        );
        assert_eq!(
            parse_bt_show("Controller 00:11:22:33:44:55 (public)\n\tPowered: yes\n"),
            (true, true)
        );
        assert_eq!(
            parse_bt_show("Controller 00:11:22:33:44:55 (public)\n\tPowered: no\n"),
            (true, false)
        );
        assert_eq!(
            parse_bt_show("No default controller available\n"),
            (false, false)
        );
        assert_eq!(
            parse_bt_icon("\tName: X\n\tIcon: audio-headset\n"),
            "audio-headset"
        );
        assert!(allowed_when_limited("audio-headphones"));
        assert!(allowed_when_limited("input-mouse"));
        assert!(allowed_when_limited("input-keyboard"));
        assert!(!allowed_when_limited("phone"));
        assert!(!allowed_when_limited(""));
    }

    #[test]
    fn airplane_mode_restores_exactly_what_was_on() {
        let mut a = Airplane::default();
        // Wi-Fi on, Bluetooth off: both go off…
        let r = a.toggle(Radios {
            wifi: true,
            bluetooth: false,
        });
        assert_eq!(
            r,
            Radios {
                wifi: false,
                bluetooth: false
            }
        );
        assert!(a.on());
        // …and only Wi-Fi comes back.
        let r = a.toggle(Radios {
            wifi: false,
            bluetooth: false,
        });
        assert_eq!(
            r,
            Radios {
                wifi: true,
                bluetooth: false
            }
        );
        assert!(!a.on());
        // Both on before: both back.
        a.toggle(Radios {
            wifi: true,
            bluetooth: true,
        });
        assert_eq!(
            a.toggle(Radios {
                wifi: false,
                bluetooth: false
            }),
            Radios {
                wifi: true,
                bluetooth: true
            }
        );
    }

    #[test]
    fn turning_a_radio_on_ends_airplane_mode() {
        let mut a = Airplane::default();
        a.toggle(Radios {
            wifi: true,
            bluetooth: true,
        });
        a.radio_turned_on();
        assert!(!a.on());
    }

    #[test]
    fn airplane_state_survives_a_restart() {
        let mut a = Airplane::default();
        a.toggle(Radios {
            wifi: true,
            bluetooth: false,
        });
        let text = a.to_text();
        assert_eq!(Airplane::from_text(&text), a);
        assert_eq!(Airplane::from_text(""), Airplane::default());
        assert_eq!(Airplane::default().to_text(), "");
    }
}
