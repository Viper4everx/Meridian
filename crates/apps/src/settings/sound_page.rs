//! The Sound page.

use super::*;
use iced::widget::column;
use meridian_config::words::t;

pub(super) fn sound_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    vec![
        heading(look, t("Devices")),
        card(
            look,
            vec![
                column![
                    text(t("Output")).size(14).color(look.text),
                    device_list(
                        a,
                        &a.devices.outputs,
                        Message::OutputDevice,
                        t("No speakers or headphones found.")
                    ),
                ]
                .spacing(6)
                .into(),
                column![
                    text(t("Input")).size(14).color(look.text),
                    device_list(
                        a,
                        &a.devices.inputs,
                        Message::InputDevice,
                        t("No microphone found.")
                    ),
                ]
                .spacing(6)
                .into(),
            ],
        ),
        heading(look, t("Messages")),
        card(
            look,
            vec![
                // Messaging on or off (D67), moved here from Appearance
                // Studio (your request, D83).
                setting_line(
                    a,
                    "appearance",
                    "messages",
                    t("Messages"),
                    Some(
                        t("Off removes the Messages icon from the top bar and turns off its shortcut.")
                            .into(),
                    ),
                    messages_on_off(a),
                ),
                setting_line(
                    a,
                    "messages",
                    "sound",
                    t("Group chat sound"),
                    Some(t("Plays when a group message arrives while Messages is open.").into()),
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
                t("On").into(),
                on,
                Some(Message::Set("appearance", "messages", quoted("on"))),
            ),
            (
                t("Off").into(),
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
                t(name).to_string(),
                now == *key,
                Some(Message::Set("messages", "sound", quoted(key))),
            )
        })
        .collect();
    items.push((
        t("Off").into(),
        now == "off",
        Some(Message::Set("messages", "sound", quoted("off"))),
    ));
    column![
        segments(look, items),
        small_button(
            look,
            t("\u{25B6} Play"),
            (now != "off").then(|| Message::PlaySound(now.clone()))
        ),
    ]
    .spacing(6)
    .align_x(Alignment::End)
    .into()
}
