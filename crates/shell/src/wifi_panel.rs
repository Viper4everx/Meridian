//! The Wi-Fi panel (blueprint 4.10, Milestone 9 part 3): three tiles (Wi-Fi,
//! Bluetooth, Airplane mode), the networks, and Bluetooth devices. Through
//! `nmcli` (NetworkManager) and `bluetoothctl` (BlueZ). The rules live in
//! status/radios.rs.

use std::time::Duration;

use iced::widget::{
    button, column, container, image, row, scrollable, text, text_input, Column, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::to_layer_message;

use crate::panel;
use crate::status::radios::{self, Airplane, BtDevice, Network, Radios};
use crate::style::Look;
use crate::symbols::{self, Symbol};

const W: f32 = 340.0;
const PASSWORD_ID: &str = "wifi-password";

#[derive(Debug, Clone, Default)]
struct Snapshot {
    wifi_present: bool,
    wifi_on: bool,
    networks: Vec<Network>,
    bt_present: bool,
    bt_on: bool,
    devices: Vec<BtDevice>,
}

struct WifiPanel {
    look: Look,
    click_x: f32,
    screen_w: f32,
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

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Loaded(Snapshot),
    Refresh,
    Resized(iced::Size),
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
    Close,
    Nothing,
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
        .ok_or("no private folder")?;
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

fn update(p: &mut WifiPanel, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(s) => {
            p.s = s;
            p.scanning = false;
        }
        Message::Refresh => return Task::perform(load(), Message::Loaded),
        Message::Resized(size) if size.width > 100.0 => p.screen_w = size.width,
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
                    p.problem = Some("Networks with a user name are not supported yet".into());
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
                    "Could not connect. Check the password and try again.".into()
                } else {
                    "That did not work. Try again.".into()
                });
            }
            return Task::perform(load(), Message::Loaded);
        }
        Message::Close => return iced::exit(),
        _ => {}
    }
    Task::none()
}

fn tile<'a>(
    look: Look,
    symbol: Symbol,
    label: &'a str,
    state: String,
    on: bool,
    press: Option<Message>,
) -> Element<'a, Message> {
    let enabled = press.is_some();
    let content = column![
        image(symbols::handle(symbol, 20, crate::style::rgb(look.text)))
            .width(20)
            .height(20),
        text(label).size(13),
        text(crate::desktop_menu::one_line(&state, 14))
            .size(11)
            .color(if on { look.text } else { look.text_2 }),
    ]
    .spacing(4);
    button(content)
        .width(Length::Fill)
        .padding(10)
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if on {
                Color {
                    a: 0.30,
                    ..look.accent
                }
            } else if enabled && status == button::Status::Hovered {
                look.surface_3
            } else {
                look.surface_2
            })),
            text_color: if enabled { look.text } else { look.text_2 },
            border: Border {
                color: if on { look.accent } else { look.line },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..button::Style::default()
        })
        .on_press_maybe(press)
        .into()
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
                radius: 5.0.into(),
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
                radius: 6.0.into(),
            },
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

fn view(p: &WifiPanel) -> Element<'_, Message> {
    let look = p.look;
    let s = &p.s;
    let connected = s
        .networks
        .iter()
        .find(|n| n.connected)
        .map(|n| n.ssid.clone());
    let wifi_state = if !s.wifi_present {
        "Not available".to_string()
    } else if !s.wifi_on {
        "Off".into()
    } else {
        connected.clone().unwrap_or_else(|| "On".into())
    };
    let bt_state = if !s.bt_present {
        "Not available".to_string()
    } else if s.bt_on {
        s.devices
            .iter()
            .find(|d| d.connected)
            .map_or_else(|| "On".into(), |d| d.name.clone())
    } else {
        "Off".into()
    };
    let tiles = row![
        tile(
            look,
            Symbol::Wifi(3),
            "Wi-Fi",
            wifi_state,
            s.wifi_on && s.wifi_present,
            s.wifi_present.then_some(Message::WifiTile)
        ),
        tile(
            look,
            Symbol::Bluetooth,
            "Bluetooth",
            bt_state,
            s.bt_on,
            s.bt_present.then_some(Message::BtTile)
        ),
        tile(
            look,
            Symbol::Airplane,
            "Airplane",
            if p.airplane.on() {
                "On".into()
            } else {
                "Off".into()
            },
            p.airplane.on(),
            Some(Message::AirplaneTile)
        ),
    ]
    .spacing(8);
    let mut col = Column::new().spacing(10).push(tiles);
    if let Some(problem) = &p.problem {
        col = col.push(
            text(problem.clone())
                .size(12)
                .color(Color::from_rgb8(0xF0, 0x70, 0x67)),
        );
    }
    if s.wifi_present && s.wifi_on {
        col = col.push(
            row![
                panel::heading(look, "Wi-Fi"),
                Space::new().width(Length::Fill),
                small(
                    look,
                    if p.scanning {
                        "Searching…"
                    } else {
                        "Search again"
                    },
                    Message::Scan
                )
            ]
            .align_y(Alignment::Center),
        );
        let mut list = Column::new().spacing(2);
        if s.networks.is_empty() {
            list = list.push(text("No networks found").size(13).color(look.text_2));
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
                parts = parts.push(text("Connecting…").size(11).color(look.text_2));
            } else if n.connected {
                parts = parts.push(text("Connected").size(11).color(look.accent));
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
                                text_input("Password", pw)
                                    .id(PASSWORD_ID)
                                    .secure(true)
                                    .on_input(Message::Password)
                                    .on_submit(Message::Connect)
                                    .size(13)
                                    .padding(8),
                                row![
                                    Space::new().width(Length::Fill),
                                    small(look, "Cancel", Message::CancelPassword),
                                    small(look, "Connect", Message::Connect)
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
        col = col.push(container(scrollable(list)).max_height(220.0));
    }
    if s.bt_present && s.bt_on {
        col = col.push(panel::heading(look, "Bluetooth"));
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
            list = list.push(text("No devices yet").size(13).color(look.text_2));
        }
        for d in shown {
            let state = if p.busy.as_deref() == Some(d.address.as_str()) {
                "Connecting…"
            } else if d.connected {
                "Connected"
            } else if d.paired {
                ""
            } else {
                "Nearby"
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
        col = col.push(container(scrollable(list)).max_height(160.0));
    }
    let x = panel::left(p.click_x, W, p.screen_w);
    panel::layer(
        look,
        panel::frame(look, col.into(), W),
        x,
        Message::Close,
        Message::Nothing,
    )
}

fn subscription(p: &WifiPanel) -> Subscription<Message> {
    let keys = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(Message::Close),
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(Message::Resized(size)),
        _ => None,
    });
    // Look again every few seconds (networks appear and go), but not while
    // a password is being typed.
    if p.asking.is_some() {
        keys
    } else {
        Subscription::batch([
            keys,
            iced::time::every(Duration::from_secs(4)).map(|_| Message::Refresh),
        ])
    }
}

pub fn run_panel(click_x: f32) -> anyhow::Result<()> {
    let look = Look::load();
    iced_layershell::application(
        move || {
            (
                WifiPanel {
                    look,
                    click_x,
                    screen_w: 1280.0,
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
        },
        || "meridian-wifi-panel".to_owned(),
        update,
        view,
    )
    .style(|_: &WifiPanel, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &WifiPanel| Theme::Dark)
    .subscription(subscription)
    .settings(panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("wifi panel: {e}"))
}
