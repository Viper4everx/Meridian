//! The Sound page.

use super::*;
use iced::widget::column;

pub(super) fn sound_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    vec![
        heading(look, "Devices"),
        card(
            look,
            vec![
                column![
                    text("Output").size(14).color(look.text),
                    device_list(
                        a,
                        &a.devices.outputs,
                        Message::OutputDevice,
                        "No speakers or headphones found."
                    ),
                ]
                .spacing(6)
                .into(),
                column![
                    text("Input").size(14).color(look.text),
                    device_list(
                        a,
                        &a.devices.inputs,
                        Message::InputDevice,
                        "No microphone found."
                    ),
                ]
                .spacing(6)
                .into(),
            ],
        ),
        heading(look, "Messages"),
        card(
            look,
            vec![
                // Messaging on or off (D67), moved here from Appearance
                // Studio (your request, D83).
                setting_line(
                    a,
                    "appearance",
                    "messages",
                    "Messages",
                    Some(
                        "Off removes the Messages icon from the top bar and turns off its shortcut."
                            .into(),
                    ),
                    messages_on_off(a),
                ),
                setting_line(
                    a,
                    "messages",
                    "sound",
                    "Group chat sound",
                    Some("Plays when a group message arrives while Messages is open.".into()),
                    sound_choices(a),
                ),
            ],
        ),
    ]
}

/// Messages On or Off.
pub(super) fn messages_on_off(a: &App) -> El<'_> {
    let on = a.text("appearance", "messages") != "off";
    segments(
        a.look,
        vec![
            (
                "On".into(),
                on,
                Some(Message::Set("appearance", "messages", quoted("on"))),
            ),
            (
                "Off".into(),
                !on,
                Some(Message::Set("appearance", "messages", quoted("off"))),
            ),
        ],
    )
}

/// Chime, Bell, Pop, Rising or Off, and Play to hear the chosen one.
pub(super) fn sound_choices(a: &App) -> El<'_> {
    let look = a.look;
    let now = a.text("messages", "sound");
    let mut items: Vec<(String, bool, Option<Message>)> = meridian_shell::sounds::SOUNDS
        .iter()
        .map(|(key, name)| {
            (
                (*name).to_string(),
                now == *key,
                Some(Message::Set("messages", "sound", quoted(key))),
            )
        })
        .collect();
    items.push((
        "Off".into(),
        now == "off",
        Some(Message::Set("messages", "sound", quoted("off"))),
    ));
    column![
        segments(look, items),
        small_button(
            look,
            "\u{25B6} Play",
            (now != "off").then(|| Message::PlaySound(now.clone()))
        ),
    ]
    .spacing(6)
    .align_x(Alignment::End)
    .into()
}
