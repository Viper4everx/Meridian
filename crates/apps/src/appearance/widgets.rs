//! The pieces every section is made of: headings, cards, choices, buttons,
//! swatches.

use super::*;

pub(super) fn bold() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    }
}

pub(super) fn heading<'a>(look: Look, label: &'a str) -> Element<'a, Message> {
    container(text(label).size(15).font(bold()).color(look.text))
        .padding(iced::Padding::from([18, 0]).bottom(8))
        .into()
}

pub(super) fn card<'a>(look: Look, content: Element<'a, Message>) -> Element<'a, Message> {
    container(content)
        .padding(14)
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

/// A choice: highlighted with the accent when chosen.
pub(super) fn choice<'a>(
    look: Look,
    content: Element<'a, Message>,
    chosen: bool,
    press: Option<Message>,
) -> Element<'a, Message> {
    button(content)
        .padding(6)
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hover.then_some(Background::Color(Color {
                    a: 0.06,
                    ..look.ink
                })),
                text_color: look.text,
                border: Border {
                    color: if chosen {
                        look.accent
                    } else {
                        Color::TRANSPARENT
                    },
                    width: 2.0,
                    radius: (look.radius + 2.0).into(),
                },
                ..button::Style::default()
            }
        })
        .on_press_maybe(press)
        .into()
}

pub(super) fn small_button<'a>(look: Look, label: &'a str, press: Option<Message>) -> Element<'a, Message> {
    button(text(label).size(13))
        .padding(iced::Padding::from([6, 12]))
        .style(look.secondary())
        .on_press_maybe(press)
        .into()
}

pub(super) fn swatch<'a>(c: Color, w: f32, h: f32) -> Element<'a, Message> {
    container(Space::new())
        .width(w)
        .height(h)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(c)),
            border: Border {
                color: Color {
                    a: 0.25,
                    ..Color::BLACK
                },
                width: 1.0,
                radius: 4.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}
