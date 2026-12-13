//! The Network page and the home network section.

use super::*;
use iced::widget::column;

pub(super) fn network_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let n = &a.network;
    let mut wifi: Vec<El<'_>> = n
        .wifi
        .iter()
        .map(|name| {
            line(
                a,
                name,
                None,
                small_button(look, "Forget", Some(Message::ForgetWifi(name.clone()))),
            )
        })
        .collect();
    if wifi.is_empty() {
        wifi.push(note_text(
            look,
            "No saved networks. Join one from the Wi-Fi panel on the top bar.",
        ));
    }
    let mut out = vec![heading(look, "Saved Wi-Fi networks"), card(look, wifi)];
    if a.organization() {
        let mut vpn: Vec<El<'_>> = n
            .vpn
            .iter()
            .map(|name| {
                line(
                    a,
                    name,
                    None,
                    row![
                        small_button(look, "Connect", Some(Message::VpnUp(name.clone()))),
                        small_button(look, "Disconnect", Some(Message::VpnDown(name.clone()))),
                    ]
                    .spacing(6)
                    .into(),
                )
            })
            .collect();
        if vpn.is_empty() {
            vpn.push(note_text(
                look,
                "Your organization has not set up a VPN on this computer.",
            ));
        }
        out.push(heading(look, "VPN"));
        out.push(card(look, vpn));
    }
    let mut bt: Vec<El<'_>> = n
        .bluetooth
        .iter()
        .map(|(address, name)| {
            line(
                a,
                if name.is_empty() { address } else { name },
                None,
                small_button(
                    look,
                    "Forget",
                    Some(Message::ForgetBluetooth(address.clone())),
                ),
            )
        })
        .collect();
    if bt.is_empty() {
        bt.push(note_text(
            look,
            "No paired devices. Pair one from the Bluetooth panel on the top bar.",
        ));
    }
    out.push(heading(look, "Paired Bluetooth devices"));
    out.push(card(look, bt));
    if !a.organization() {
        out.extend(home_network_section(a));
    }
    out
}

/// Settings → Network & Bluetooth → Home network (Milestone 17, D57):
/// chat with the people on the other computers at home.
pub(super) fn home_network_section(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let ready = !a.busy;
    let Some(status) = &a.homenet else {
        return vec![
            heading(look, "Home network"),
            card(
                look,
                vec![note_text(look, "The home network service isn't running.")],
            ),
        ];
    };
    let rows: Vec<El<'_>> = match &status.network {
        None => vec![
            note_text(
                look,
                "Chat with the people on the other computers at home, and add them \
                 to Contacts. Messages stay on your own network.",
            ),
            column![
                text("Start a home network").size(14).color(look.text),
                row![
                    input(
                        look,
                        "A name, for example Smith Home",
                        &a.hn_name,
                        Message::HomeName
                    )
                    .on_submit(Message::HomeCreate),
                    primary_button(
                        look,
                        "Create",
                        (ready && !a.hn_name.trim().is_empty()).then_some(Message::HomeCreate)
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(6)
            .into(),
            column![
                text("Join the home network").size(14).color(look.text),
                note_text(
                    look,
                    "On a computer that's already in it, choose Add a computer, \
                     then type the 6-digit code it shows."
                ),
                row![
                    input(look, "6-digit code", &a.hn_code, Message::HomeCode)
                        .on_submit(Message::HomeJoin),
                    primary_button(
                        look,
                        "Join",
                        (ready && a.hn_code.chars().filter(char::is_ascii_digit).count() == 6)
                            .then_some(Message::HomeJoin)
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(6)
            .into(),
        ],
        Some(name) => {
            let mut rows = vec![
                line(
                    a,
                    "Network",
                    None,
                    text(name.clone()).size(14).color(look.text_2).into(),
                ),
                line(
                    a,
                    "This computer",
                    None,
                    text(status.computer.clone())
                        .size(14)
                        .color(look.text_2)
                        .into(),
                ),
                line(
                    a,
                    "Other computers",
                    Some("Seen on this network so far.".into()),
                    text(status.computers.to_string())
                        .size(14)
                        .color(look.text_2)
                        .into(),
                ),
            ];
            match &status.code {
                Some(code) => rows.push(
                    column![
                        text("Type this code on the other computer")
                            .size(14)
                            .color(look.text),
                        text(code.clone()).size(32).color(look.text),
                        note_text(look, "It works once, for 5 minutes."),
                    ]
                    .spacing(6)
                    .into(),
                ),
                None => rows.push(line(
                    a,
                    "Add a computer",
                    Some("Shows a code to type on the other computer.".into()),
                    small_button(
                        look,
                        "Add a computer",
                        ready.then_some(Message::HomeShowCode),
                    ),
                )),
            }
            rows.push(line(
                a,
                "Leave",
                Some("This computer stops chatting with the others. Your contacts and messages stay here.".into()),
                small_button(look, "Leave home network", ready.then_some(Message::HomeLeave)),
            ));
            rows
        }
    };
    vec![heading(look, "Home network"), card(look, rows)]
}

pub(super) fn device_list<'a>(
    a: &'a App,
    devices: &'a [sound::Device],
    pick: fn(u32) -> Message,
    none: &'a str,
) -> El<'a> {
    let look = a.look;
    if devices.is_empty() {
        return note_text(look, none);
    }
    let items = devices
        .iter()
        .map(|d| (d.name.clone(), d.default, Some(pick(d.id))))
        .collect();
    let _ = look;
    container(segments(a.look, items)).into()
}
