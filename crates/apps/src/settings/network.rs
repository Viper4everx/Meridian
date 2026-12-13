//! The Network page and the home network section.

use super::*;
use iced::widget::column;
use meridian_config::words::t;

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
                small_button(look, t("Forget"), Some(Message::ForgetWifi(name.clone()))),
            )
        })
        .collect();
    if wifi.is_empty() {
        wifi.push(note_text(
            look,
            t("No saved networks. Join one from the Wi-Fi panel on the top bar."),
        ));
    }
    let mut out = vec![heading(look, t("Saved Wi-Fi networks")), card(look, wifi)];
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
                        small_button(look, t("Connect"), Some(Message::VpnUp(name.clone()))),
                        small_button(look, t("Disconnect"), Some(Message::VpnDown(name.clone()))),
                    ]
                    .spacing(6)
                    .into(),
                )
            })
            .collect();
        if vpn.is_empty() {
            vpn.push(note_text(
                look,
                t("Your organization has not set up a VPN on this computer."),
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
                    t("Forget"),
                    Some(Message::ForgetBluetooth(address.clone())),
                ),
            )
        })
        .collect();
    if bt.is_empty() {
        bt.push(note_text(
            look,
            t("No paired devices. Pair one from the Bluetooth panel on the top bar."),
        ));
    }
    out.push(heading(look, t("Paired Bluetooth devices")));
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
            heading(look, t("Home network")),
            card(
                look,
                vec![note_text(
                    look,
                    t("The home network service isn't running."),
                )],
            ),
        ];
    };
    let rows: Vec<El<'_>> = match &status.network {
        None => vec![
            note_text(
                look,
                t(
                    "Chat with the people on the other computers at home, and add them \
                 to Contacts. Messages stay on your own network.",
                ),
            ),
            column![
                text(t("Start a home network")).size(14).color(look.text),
                row![
                    input(
                        look,
                        t("A name, for example Smith Home"),
                        &a.hn_name,
                        Message::HomeName
                    )
                    .on_submit(Message::HomeCreate),
                    primary_button(
                        look,
                        t("Create"),
                        (ready && !a.hn_name.trim().is_empty()).then_some(Message::HomeCreate)
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(6)
            .into(),
            column![
                text(t("Join the home network")).size(14).color(look.text),
                note_text(
                    look,
                    t(
                        "On a computer that's already in it, choose Add a computer, \
                     then type the 6-digit code it shows."
                    )
                ),
                row![
                    input(look, t("6-digit code"), &a.hn_code, Message::HomeCode)
                        .on_submit(Message::HomeJoin),
                    primary_button(
                        look,
                        t("Join"),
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
                    t("Network"),
                    None,
                    text(name.clone()).size(14).color(look.text_2).into(),
                ),
                line(
                    a,
                    t("This computer"),
                    None,
                    text(status.computer.clone())
                        .size(14)
                        .color(look.text_2)
                        .into(),
                ),
                line(
                    a,
                    t("Other computers"),
                    Some(t("Seen on this network so far.").into()),
                    text(status.computers.to_string())
                        .size(14)
                        .color(look.text_2)
                        .into(),
                ),
            ];
            match &status.code {
                Some(code) => rows.push(
                    column![
                        text(t("Type this code on the other computer"))
                            .size(14)
                            .color(look.text),
                        text(code.clone()).size(32).color(look.text),
                        note_text(look, t("It works once, for 5 minutes.")),
                    ]
                    .spacing(6)
                    .into(),
                ),
                None => rows.push(line(
                    a,
                    t("Add a computer"),
                    Some(t("Shows a code to type on the other computer.").into()),
                    small_button(
                        look,
                        t("Add a computer"),
                        ready.then_some(Message::HomeShowCode),
                    ),
                )),
            }
            rows.push(line(
                a,
                t("Leave"),
                Some(t("This computer stops chatting with the others. Your contacts and messages stay here.").into()),
                small_button(look, t("Leave home network"), ready.then_some(Message::HomeLeave)),
            ));
            rows
        }
    };
    vec![heading(look, t("Home network")), card(look, rows)]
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
