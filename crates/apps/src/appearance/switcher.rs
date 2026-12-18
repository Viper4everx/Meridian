//! The window switcher's look, transparency, and the slider legend.

use super::*;
use iced::widget::column;
use meridian_config::words::t;

/// The window switcher's colours (moved here from Settings → Keyboard,
/// D42): full colour pickers, each with Reset.
pub(super) fn switcher_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let (button_rgb, border_rgb) = a.switcher_colors();
    let mut col = Column::new().spacing(10);
    for (key, label) in SWITCHER_KEYS {
        let raw = a.value(key);
        let (auto_word, current) = if key == "button_color" {
            ("accent", button_rgb)
        } else {
            ("auto", border_rgb)
        };
        let auto = raw.is_empty() || raw.eq_ignore_ascii_case(auto_word);
        let managed = a.managed(key);
        let state = if managed {
            t("Managed").to_string()
        } else if auto && key == "button_color" {
            t("Accent color").to_string()
        } else if auto {
            t("Automatic").to_string()
        } else {
            hex(current)
        };
        let can = a.can_change() && !managed;
        let c = Color::from_rgb8(current.0, current.1, current.2);
        let mut parts: Vec<Element<'_, Message>> = vec![
            text(t(label))
                .size(14)
                .color(look.text)
                .width(Length::Fill)
                .into(),
            text(state).size(12).color(look.text_2).into(),
            button(swatch(c, 44.0, 22.0))
                .padding(0)
                .style(|_, _| button::Style::default())
                .on_press_maybe(can.then_some(Message::Edit(key)))
                .into(),
            small_button(
                look,
                t("Reset"),
                (can && !auto).then_some(Message::Reset(key)),
            ),
        ];
        if a.rtl {
            parts.reverse();
        }
        col = col.push(
            Row::with_children(parts)
                .spacing(12)
                .align_y(Alignment::Center),
        );
    }
    col = col.push(
        text(
            t("Automatic picks dark or white icons to suit the button. The style (Icons or \
             List) is in Settings → Keyboard."),
        )
        .size(12)
        .color(look.text_2),
    );
    card(look, col.into())
}

pub(super) fn transparency_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let can = a.can_change() && !a.managed("transparency");
    let percent = a.transparency.round() as u8;
    let slider: Element<'_, Message> = if can {
        slider(
            0.0..=f32::from(appearance::MAX_TRANSPARENCY),
            a.transparency,
            Message::Transparency,
        )
        .step(1.0_f32)
        .on_release(Message::TransparencyDone)
        .into()
    } else {
        text(t("Managed")).size(12).color(look.text_2).into()
    };
    let auto = a.value("transparency") == "auto";
    card(
        look,
        column![
            row![
                text(t("Window transparency"))
                    .size(14)
                    .color(look.text)
                    .width(Length::Fill),
                text(if auto {
                    format!("{percent}% (theme default)")
                } else {
                    format!("{percent}%")
                })
                .size(12)
                .color(look.text_2),
                small_button(
                    look,
                    t("Reset to theme default"),
                    (can && !auto).then_some(Message::Reset("transparency"))
                ),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            slider,
            slider_legend(look, can, appearance::MAX_TRANSPARENCY),
            text(t("Menus, panels and Meridian's own windows. Other apps stay solid."))
                .size(12)
                .color(look.text_2),
            Space::new().height(6),
            bar_transparency(a),
        ]
        .spacing(10)
        .into(),
    )
}

/// The marks under a transparency slider (your request): solid at the
/// start, see-through at the end, so it's clear which way is which.
pub(super) fn slider_legend<'a>(look: Look, shown: bool, max: u8) -> Element<'a, Message> {
    if !shown {
        return Space::new().into();
    }
    use iced::alignment::Horizontal;
    // Three equal parts, so the middle mark sits under the slider's middle.
    let mark = |s: String, at: Horizontal| {
        text(s)
            .size(11)
            .color(look.text_2)
            .width(Length::Fill)
            .align_x(at)
    };
    row![
        mark(t("0% Solid").to_string(), Horizontal::Left),
        mark(format!("{}%", max / 2), Horizontal::Center),
        mark(format!("{max}% Transparent"), Horizontal::Right),
    ]
    .into()
}
