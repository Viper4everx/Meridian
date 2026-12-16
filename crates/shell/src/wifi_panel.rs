//! The network part of the status panel (blueprint 4.10, Milestone 9 part
//! 3; one panel since D84): the Wi-Fi, Bluetooth and Airplane mode states
//! (the tiles are drawn by status_panel.rs), the networks, and Bluetooth
//! devices. Through
//! `nmcli` (NetworkManager) and `bluetoothctl` (BlueZ). The rules live in
//! status/radios.rs.

use std::time::Duration;

use iced::widget::{
    button, column, container, image, row, text, text_input, Column, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};

use crate::status::radios::{self, Airplane, BtDevice, Network, Radios};
use crate::style::Look;
use crate::symbols::{self, Symbol};
use meridian_config::words::t;

const PASSWORD_ID: &str = "wifi-password";

#[derive(Debug, Clone, Default)]
pub(crate) struct Snapshot {
    wifi_present: bool,
    wifi_on: bool,
    networks: Vec<Network>,
    bt_present: bool,
    bt_on: bool,
    devices: Vec<BtDevice>,
}

pub(crate) struct WifiPanel {
    look: Look,
    s: Snapshot,
    airplane: Airplane,
    /// IT's Bluetooth limit: the kinds that may connect (`None`: no limit).
    bt_limit: Option<Vec<meridian_config::device_rules::BluetoothKind>>,
    /// Asking for a password: (network, typed so far).
    asking: Option<(String, String)>,
    /// Connecting or pairing now: what to show as busy.
    busy: Option<String>,
    problem: Option<String>,
    scanning: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Loaded(Snapshot),
    Refresh,
    WifiTile,
    BtTile,
    AirplaneTile,
    Network(String),
    Password(String),
    Connect,
    CancelPassword,
    Device(String),
    Scan,
    Done(Result<(), String>),
}

/// The network part, and the task that reads the networks and devices.
pub(crate) fn new(look: Look) -> (WifiPanel, Task<Message>) {
    (
        WifiPanel {
            look,
            s: Snapshot::default(),
            airplane: radios::load_airplane(),
            bt_limit: bt_limit(),
            asking: None,
            busy: None,
            problem: None,
            scanning: false,
        },
        Task::perform(load(), Message::Loaded),
    )
}

/// What a tile shows: on, available, and the line under its name.
pub(crate) struct TileState {
    pub on: bool,
    pub present: bool,
    pub state: String,
}

impl WifiPanel {
    pub(crate) fn wifi(&self) -> TileState {
        let s = &self.s;
        let state = if !s.wifi_present {
            t("Not Available").to_string()
        } else if !s.wifi_on {
            t("Off").into()
        } else {
            s.networks
                .iter()
                .find(|n| n.connected)
                .map_or_else(|| t("On").into(), |n| n.ssid.clone())
        };
        TileState {
            on: s.wifi_on && s.wifi_present,
            present: s.wifi_present,
            state,
        }
    }

    pub(crate) fn bluetooth(&self) -> TileState {
        let s = &self.s;
        let state = if !s.bt_present {
            t("Not Available").to_string()
        } else if s.bt_on {
            s.devices
                .iter()
                .find(|d| d.connected)
                .map_or_else(|| t("On").into(), |d| d.name.clone())
        } else {
            t("Off").into()
        };
        TileState {
            on: s.bt_on,
            present: s.bt_present,
            state,
        }
    }

    pub(crate) fn airplane(&self) -> TileState {
        let on = self.airplane.on();
        TileState {
            on,
            present: true,
            state: if on { t("On").into() } else { t("Off").into() },
        }
    }
}

async fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = tokio::process::Command::new(program)
        .args(args)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

async fn load() -> Snapshot {
    let devices = run("nmcli", &["-t", "-f", "TYPE", "device"])
        .await
        .unwrap_or_default();
    let wifi_present = radios::has_wifi(&devices);
    let wifi_on = run("nmcli", &["-t", "radio", "wifi"])
        .await
        .is_ok_and(|t| t.trim() == "enabled");
    let networks = if wifi_present && wifi_on {
        let known = run("nmcli", &["-t", "-f", "NAME,TYPE", "connection", "show"])
            .await
            .map(|t| radios::parse_known(&t))
            .unwrap_or_default();
        run(
            "nmcli",
            &[
                "-t",
                "-f",
                "IN-USE,SSID,SIGNAL,SECURITY",
                "device",
                "wifi",
                "list",
            ],
        )
        .await
        .map(|t| radios::parse_networks(&t, &known))
        .unwrap_or_default()
    } else {
        Vec::new()
    };
    let (bt_present, bt_on) = run("bluetoothctl", &["show"])
        .await
        .map(|t| radios::parse_bt_show(&t))
        .unwrap_or((false, false));
    let mut devices = Vec::new();
    if bt_on {
        let paired = run("bluetoothctl", &["devices", "Paired"])
            .await
            .unwrap_or_default();
        let connected = run("bluetoothctl", &["devices", "Connected"])
            .await
            .unwrap_or_default();
        let all = run("bluetoothctl", &["devices"]).await.unwrap_or_default();
        let paired = radios::parse_bt_devices(&paired);
        let connected = radios::parse_bt_devices(&connected);
        for (address, name) in radios::parse_bt_devices(&all) {
            let info = run("bluetoothctl", &["info", &address])
                .await
                .unwrap_or_default();
            devices.push(BtDevice {
                paired: paired.iter().any(|(a, _)| *a == address),
                connected: connected.iter().any(|(a, _)| *a == address),
                icon: radios::parse_bt_icon(&info),
                name: if name.is_empty() {
                    address.clone()
                } else {
                    name
                },
                address,
            });
        }
        // Connected, then paired, then nearby; by name.
        devices.sort_by(|a, b| {
            (b.connected, b.paired, &a.name).cmp(&(a.connected, a.paired, &b.name))
        });
    }
    Snapshot {
        wifi_present,
        wifi_on,
        networks,
        bt_present,
        bt_on,
        devices,
    }
}

async fn set_radios(r: Radios) -> Result<(), String> {
    let wifi = if r.wifi { "on" } else { "off" };
    let bt = if r.bluetooth { "on" } else { "off" };
    run("nmcli", &["radio", "wifi", wifi]).await?;
    // No Bluetooth adapter is not a problem here.
    let _ = run("bluetoothctl", &["power", bt]).await;
    Ok(())
}

/// How long a connection attempt may take before giving up (seconds).
const WAIT: &str = "30";

/// Connects to a network with a password, which goes to nmcli through a
/// file only this person can read (never on the command line). The network
/// is saved first without the password, then started with it; if that
/// fails it is forgotten again, so the next try asks for the password.
async fn connect_with_password(
    ssid: String,
    password: String,
    key_mgmt: &'static str,
) -> Result<(), String> {
    let _ = run("nmcli", &["connection", "delete", "id", &ssid]).await;
    run(
        "nmcli",
        &[
            "connection",
            "add",
            "type",
            "wifi",
            "con-name",
            &ssid,
            "ssid",
            &ssid,
            "wifi-sec.key-mgmt",
            key_mgmt,
        ],
    )
    .await?;
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .ok_or(t("no private folder"))?;
    let path = dir.join(format!("meridian-wifi-{}", std::process::id()));
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| e.to_string())?;
        f.write_all(radios::password_file_text(&password).as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let file = path.to_string_lossy().into_owned();
    let result = run(
        "nmcli",
        &[
            "--wait",
            WAIT,
            "connection",
            "up",
            "id",
            &ssid,
            "passwd-file",
            &file,
        ],
    )
    .await;
    let _ = std::fs::remove_file(&path);
    if result.is_err() {
        let _ = run("nmcli", &["connection", "delete", "id", &ssid]).await;
        return Err("password".into());
    }
    Ok(())
}

/// IT's Bluetooth limit (the same rule meridian-daemon enforces).
fn bt_limit() -> Option<Vec<meridian_config::device_rules::BluetoothKind>> {
    meridian_config::device_rules::current_bluetooth_limit()
}

fn done(r: Result<(), String>) -> Message {
    Message::Done(r)
}

pub(crate) fn update(p: &mut WifiPanel, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(s) => {
            p.s = s;
            p.scanning = false;
        }
        Message::Refresh => return Task::perform(load(), Message::Loaded),
        Message::WifiTile => {
            let on = !p.s.wifi_on;
            if on {
                p.airplane.radio_turned_on();
                radios::save_airplane(p.airplane);
            }
            let arg = if on { "on" } else { "off" };
            return Task::perform(
                async move { run("nmcli", &["radio", "wifi", arg]).await.map(|_| ()) },
                done,
            );
        }
        Message::BtTile => {
            let on = !p.s.bt_on;
            if on {
                p.airplane.radio_turned_on();
                radios::save_airplane(p.airplane);
            }
            let arg = if on { "on" } else { "off" };
            return Task::perform(
                async move { run("bluetoothctl", &["power", arg]).await.map(|_| ()) },
                done,
            );
        }
        Message::AirplaneTile => {
            let target = p.airplane.toggle(Radios {
                wifi: p.s.wifi_on,
                bluetooth: p.s.bt_on,
            });
            radios::save_airplane(p.airplane);
            return Task::perform(set_radios(target), done);
        }
        Message::Network(ssid) => {
            p.problem = None;
            let Some(net) = p.s.networks.iter().find(|n| n.ssid == ssid).cloned() else {
                return Task::none();
            };
            if net.connected {
                p.busy = Some(ssid.clone());
                return Task::perform(
                    async move {
                        run("nmcli", &["connection", "down", "id", &ssid])
                            .await
                            .map(|_| ())
                    },
                    done,
                );
            }
            if net.secured && !net.known {
                if radios::key_mgmt(&net.security).is_none() {
                    p.problem = Some(t("Networks with a user name are not supported yet").into());
                    return Task::none();
                }
                p.asking = Some((ssid, String::new()));
                // The cursor goes straight into the password box.
                return iced::widget::operation::focus(PASSWORD_ID);
            }
            p.busy = Some(ssid.clone());
            return Task::perform(
                async move {
                    if net.known {
                        run("nmcli", &["--wait", WAIT, "connection", "up", "id", &ssid])
                            .await
                            .map(|_| ())
                    } else {
                        let r = run(
                            "nmcli",
                            &["--wait", WAIT, "device", "wifi", "connect", &ssid],
                        )
                        .await;
                        if r.is_err() {
                            // Forget the half-made connection.
                            let _ = run("nmcli", &["connection", "delete", "id", &ssid]).await;
                        }
                        r.map(|_| ())
                    }
                },
                done,
            );
        }
        Message::Password(text) => {
            if let Some((_, pw)) = p.asking.as_mut() {
                *pw = text;
            }
        }
        Message::Connect => {
            if let Some((ssid, pw)) = p.asking.take() {
                if pw.is_empty() {
                    p.asking = Some((ssid, pw));
                    return Task::none();
                }
                let key_mgmt =
                    p.s.networks
                        .iter()
                        .find(|n| n.ssid == ssid)
                        .and_then(|n| radios::key_mgmt(&n.security))
                        .unwrap_or("wpa-psk");
                p.busy = Some(ssid.clone());
                return Task::perform(connect_with_password(ssid, pw, key_mgmt), done);
            }
        }
        Message::CancelPassword => p.asking = None,
        Message::Device(address) => {
            let Some(d) = p.s.devices.iter().find(|d| d.address == address).cloned() else {
                return Task::none();
            };
            p.busy = Some(address.clone());
            return Task::perform(
                async move {
                    if d.connected {
                        run("bluetoothctl", &["disconnect", &address])
                            .await
                            .map(|_| ())
                    } else {
                        if !d.paired {
                            run(
                                "bluetoothctl",
                                &["--agent", "NoInputNoOutput", "pair", &address],
                            )
                            .await?;
                            run("bluetoothctl", &["trust", &address]).await?;
                        }
                        run("bluetoothctl", &["connect", &address])
                            .await
                            .map(|_| ())
                    }
                },
                done,
            );
        }
        Message::Scan => {
            p.scanning = true;
            return Task::perform(
                async {
                    let _ = run("nmcli", &["device", "wifi", "rescan"]).await;
                    let _ = run("bluetoothctl", &["--timeout", "8", "scan", "on"]).await;
                    Ok(())
                },
                done,
            );
        }
        Message::Done(result) => {
            p.busy = None;
            if let Err(why) = result {
                tracing::warn!("wifi panel: {why}");
                p.problem = Some(if why == "password" {
                    t("Could not connect. Check the password and try again.").into()
                } else {
                    t("That did not work. Try again.").into()
                });
            }
            return Task::perform(load(), Message::Loaded);
        }
    }
    Task::none()
}

fn list_row<'a>(
    look: Look,
    on: bool,
    content: Element<'a, Message>,
    press: Message,
) -> Element<'a, Message> {
    let bar = container(Space::new())
        .width(2)
        .height(16)
        .style(move |_: &Theme| container::Style {
            background: on.then_some(Background::Color(look.accent)),
            ..container::Style::default()
        });
    button(row![bar, content].spacing(10).align_y(Alignment::Center))
        .width(Length::Fill)
        .padding(iced::Padding::from([6, 6]))
        .style(move |_, status| button::Style {
            background: (on || status == button::Status::Hovered).then_some(Background::Color(
                Color {
                    a: 0.08,
                    ..look.ink
                },
            )),
            text_color: look.text,
            border: Border {
                radius: (look.radius - 4.0).clamp(0.0, 5.0).into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

fn small(look: Look, label: &str, press: Message) -> Element<'_, Message> {
    button(text(label).size(12))
        .padding(iced::Padding::from([4, 10]))
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if status == button::Status::Hovered {
                look.surface_3
            } else {
                look.surface_2
            })),
            text_color: look.text,
            border: Border {
                color: look.line,
                width: 1.0,
                radius: (look.radius - 4.0).clamp(0.0, 6.0).into(),
            },
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

/// A problem to show ("Could not connect…"), in red.
pub(crate) fn problem(p: &WifiPanel) -> Option<Element<'_, Message>> {
    p.problem.as_ref().map(|problem| {
        text(problem.clone())
            .size(12)
            .color(Color::from_rgb8(0xF0, 0x70, 0x67))
            .into()
    })
}

/// "Search again" (or "Searching…"): looks for networks and devices.
pub(crate) fn scan_button(p: &WifiPanel) -> Element<'_, Message> {
    small(
        p.look,
        if p.scanning {
            t("Searching…")
        } else {
            t("Search again")
        },
        Message::Scan,
    )
}

/// The Wi-Fi page's list: the networks, with the password box under the
/// one being joined.
pub(crate) fn networks(p: &WifiPanel) -> Element<'_, Message> {
    let look = p.look;
    let s = &p.s;
    if !s.wifi_present {
        return text(t("No Wi-Fi on this computer"))
            .size(13)
            .color(look.text_2)
            .into();
    }
    if !s.wifi_on {
        return text(t("Wi-Fi is off")).size(13).color(look.text_2).into();
    }
    let mut list = Column::new().spacing(2);
    if s.networks.is_empty() {
        list = list.push(text(t("No networks found")).size(13).color(look.text_2));
    }
    for n in &s.networks {
        let mut parts = row![
            image(symbols::handle(
                Symbol::Wifi(n.bars()),
                16,
                crate::style::rgb(look.text)
            ))
            .width(16)
            .height(16),
            text(n.ssid.clone()).size(13),
            Space::new().width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if p.busy.as_deref() == Some(n.ssid.as_str()) {
            parts = parts.push(text(t("Connecting…")).size(11).color(look.text_2));
        } else if n.connected {
            parts = parts.push(text(t("Connected")).size(11).color(look.accent));
        }
        if n.secured {
            parts = parts.push(
                image(symbols::handle(
                    Symbol::Padlock,
                    14,
                    crate::style::rgb(look.text_2),
                ))
                .width(14)
                .height(14),
            );
        }
        list = list.push(list_row(
            look,
            n.connected,
            parts.into(),
            Message::Network(n.ssid.clone()),
        ));
        if let Some((ssid, pw)) = &p.asking {
            if *ssid == n.ssid {
                list = list.push(
                    container(
                        column![
                            text_input(t("Password"), pw)
                                .id(PASSWORD_ID)
                                .secure(true)
                                .on_input(Message::Password)
                                .on_submit(Message::Connect)
                                .size(13)
                                .padding(8),
                            row![
                                Space::new().width(Length::Fill),
                                small(look, t("Cancel"), Message::CancelPassword),
                                small(look, t("Connect"), Message::Connect)
                            ]
                            .spacing(6),
                        ]
                        .spacing(6),
                    )
                    .padding(iced::Padding::from([4, 8])),
                );
            }
        }
    }
    container(meridian_shell::style::scroll(look, list)).max_height(360.0).into()
}

/// The Bluetooth page's list: connected, paired and nearby devices (only
/// the kinds IT allows).
pub(crate) fn devices(p: &WifiPanel) -> Element<'_, Message> {
    let look = p.look;
    let s = &p.s;
    if !s.bt_present {
        return text(t("No Bluetooth on this computer"))
            .size(13)
            .color(look.text_2)
            .into();
    }
    if !s.bt_on {
        return text(t("Bluetooth is off")).size(13).color(look.text_2).into();
    }
    let mut list = Column::new().spacing(2);
    let shown: Vec<&BtDevice> = s
        .devices
        .iter()
        .filter(|d| {
            p.bt_limit.as_deref().is_none_or(|kinds| {
                meridian_config::device_rules::bluetooth_allowed(&d.icon, kinds)
            })
        })
        .collect();
    if shown.is_empty() {
        list = list.push(text(t("No devices yet")).size(13).color(look.text_2));
    }
    for d in shown {
        let state = if p.busy.as_deref() == Some(d.address.as_str()) {
            t("Connecting…")
        } else if d.connected {
            t("Connected")
        } else if d.paired {
            ""
        } else {
            t("Nearby")
        };
        let parts = row![
            text(d.name.clone()).size(13),
            Space::new().width(Length::Fill),
            text(state).size(11).color(if d.connected {
                look.accent
            } else {
                look.text_2
            }),
        ]
        .align_y(Alignment::Center);
        list = list.push(list_row(
            look,
            d.connected,
            parts.into(),
            Message::Device(d.address.clone()),
        ));
    }
    container(meridian_shell::style::scroll(look, list)).max_height(360.0).into()
}

/// Looks again when NetworkManager announces a change (networks appear
/// and go, D100), but not while a password is being typed.
pub(crate) fn subscription(p: &WifiPanel) -> Subscription<Message> {
    if p.asking.is_some() {
        Subscription::none()
    } else {
        Subscription::run(network_news).map(|()| Message::Refresh)
    }
}

fn network_news() -> impl futures_util::Stream<Item = ()> {
    meridian_shell::watch::system_bus("org.freedesktop.NetworkManager", Duration::from_secs(30))
}
