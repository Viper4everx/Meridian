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
    container(text(label).size(18).font(bold()).color(look.text))
        .padding(iced::Padding::from([20, 0]).bottom(10))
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
    let radius = (look.radius + 2.0).min(12.0);
    button(content)
        .padding(6)
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: if chosen {
                    Some(Background::Color(Color {
                        a: 0.10,
                        ..look.accent
                    }))
                } else if hover {
                    Some(Background::Color(Color {
                        a: 0.06,
                        ..look.ink
                    }))
                } else {
                    Some(Background::Color(Color {
                        a: 0.03,
                        ..look.ink
                    }))
                },
                text_color: look.text,
                border: Border {
                    color: if chosen {
                        look.accent
                    } else if hover {
                        Color {
                            a: (look.line.a * 1.6).min(0.65),
                            ..look.line
                        }
                    } else {
                        look.line
                    },
                    width: if chosen { 2.0 } else { 1.0 },
                    radius: radius.into(),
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
