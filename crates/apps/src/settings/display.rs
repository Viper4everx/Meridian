//! The Display and Power pages.

use super::*;

pub(super) fn display_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let scale = a.number("display", "scale");
    let scales = [100, 125, 150]
        .into_iter()
        .map(|s| {
            (
                format!("{s}%"),
                scale == s,
                Some(Message::Set("display", "scale", s.to_string())),
            )
        })
        .collect();
    vec![
        heading(look, "Screen"),
        card(
            look,
            vec![
                setting_line(
                    a,
                    "display",
                    "scale",
                    "Scaling",
                    Some("Makes everything on the screen bigger.".into()),
                    segments(look, scales),
                ),
                setting_line(
                    a,
                    "display",
                    "reduce_motion",
                    "Reduce motion",
                    Some(
                        "Menus and panels appear at once instead of fading and sliding in.".into(),
                    ),
                    switch(
                        look,
                        a.flag("display", "reduce_motion"),
                        "display",
                        "reduce_motion",
                    ),
                ),
                setting_line(
                    a,
                    "display",
                    "screen_off_minutes",
                    "Turn the screen off after",
                    Some("When the computer is not used.".into()),
                    minutes(
                        a,
                        "display",
                        "screen_off_minutes",
                        &[2, 5, 10, 15, 30],
                        true,
                    ),
                ),
            ],
        ),
        container(
            row![
                note_text(
                    look,
                    "Theme, colours and wallpaper are in Appearance Studio. "
                ),
                button(text("Open Appearance Studio").size(12))
                    .padding(0)
                    .style(move |_, _| button::Style {
                        text_color: look.accent,
                        ..button::Style::default()
                    })
                    .on_press(Message::OpenAppearance),
            ]
            .align_y(Alignment::Center)
            .wrap(),
        )
        .padding(iced::Padding::from([10, 0]))
        .into(),
    ]
}

pub(super) fn power_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let modes: Vec<(String, bool, Option<Message>)> = a
        .modes
        .available
        .iter()
        .map(|m| {
            let name = battery::MODE_NAMES
                .iter()
                .find(|(id, _)| id == m)
                .map_or(m.as_str(), |(_, n)| n);
            (
                name.to_string(),
                a.modes.active == *m,
                Some(Message::PowerMode(m.clone())),
            )
        })
        .collect();
    let lock_limit = a.limit("security", "lock_screen_timeout_minutes");
    vec![
        heading(look, "Power"),
        card(
            look,
            vec![
                line(
                    a,
                    "Power mode",
                    None,
                    if modes.is_empty() {
                        note_text(look, "Not available on this computer.")
                    } else {
                        segments(look, modes)
                    },
                ),
                setting_line(
                    a,
                    "power",
                    "sleep_minutes",
                    "Sleep after",
                    Some("When the computer is not used.".into()),
                    minutes(a, "power", "sleep_minutes", &[15, 30, 60, 120], true),
                ),
                setting_line(
                    a,
                    "security",
                    "lock_screen_timeout_minutes",
                    "Lock the screen after",
                    lock_limit.map(|l| format!("Your organization allows at most {l} min.")),
                    minutes(
                        a,
                        "security",
                        "lock_screen_timeout_minutes",
                        &[1, 2, 5, 10, 15, 30],
                        true,
                    ),
                ),
            ],
        ),
    ]
}
