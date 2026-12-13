//! The pieces the window is made of: headings, notes, key chips, buttons,
//! cards.

use super::*;
use meridian_config::words::{t};

pub(super) fn bold() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    }
}

pub(super) fn heading<'a>(look: Look, label: &'a str) -> Element<'a, Message> {
    container(text(label).size(12).font(bold()).color(look.text_2))
        .padding(iced::Padding::from([16, 4]).bottom(6))
        .into()
}

pub(super) fn note_line<'a>(look: Look, note: Option<&Note>) -> Option<Element<'a, Message>> {
    let (words, color) = match note? {
        Note::Saved => (t("Saved").to_string(), look.accent),
        Note::Refused(why) => (why.clone(), Color::from_rgb8(0xF0, 0x8A, 0x8A)),
    };
    Some(
        container(text(words).size(12).color(color))
            .padding(iced::Padding::from([0, 8]).bottom(6))
            .into(),
    )
}

/// The key-chip button; "Press keys…" while recording.
pub(super) fn chip<'a>(
    look: Look,
    label: String,
    recording: bool,
    press: Option<Message>,
) -> Element<'a, Message> {
    let label = if recording {
        t("Press keys…").to_string()
    } else {
        label
    };
    let enabled = press.is_some();
    button(container(text(label).size(13)).center_x(Length::Fill))
        .width(CHIP_W)
        .padding(iced::Padding::from([6, 10]))
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if recording {
                Color {
                    a: 0.18,
                    ..look.accent
                }
            } else if enabled && status == button::Status::Hovered {
                look.surface_3
            } else {
                look.surface_2
            })),
            text_color: if enabled { look.text } else { look.text_2 },
            border: Border {
                color: if recording { look.accent } else { look.line },
                width: 1.0,
                radius: 6.0.into(),
            },
            ..button::Style::default()
        })
        .on_press_maybe(press)
        .into()
}

pub(super) fn small_button<'a>(look: Look, label: &'a str, press: Option<Message>) -> Element<'a, Message> {
    let enabled = press.is_some();
    button(text(label).size(13))
        .padding(iced::Padding::from([6, 12]))
        .style(move |_, status| button::Style {
            background: (enabled && status == button::Status::Hovered).then_some(
                Background::Color(Color {
                    a: 0.08,
                    ..look.ink
                }),
            ),
            text_color: if enabled {
                look.text
            } else {
                Color {
                    a: 0.35,
                    ..look.text_2
                }
            },
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press_maybe(press)
        .into()
}

pub(super) fn line<'a>(name: Element<'a, Message>, rest: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut r = iced::widget::Row::new()
        .push(container(name).width(Length::Fill))
        .spacing(10)
        .align_y(Alignment::Center)
        .height(ROW_H);
    for e in rest {
        r = r.push(e);
    }
    container(r).padding(iced::Padding::from([0, 8])).into()
}

pub(super) fn card<'a>(look: Look, content: Element<'a, Message>) -> Element<'a, Message> {
    container(content)
        .padding(6)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            border: Border {
                color: look.line,
                width: 1.0,
                radius: look.radius.into(),
            },
            ..container::Style::default()
        })
        .into()
}
