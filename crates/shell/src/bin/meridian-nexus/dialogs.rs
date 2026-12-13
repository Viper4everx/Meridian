//! Questions and notices (rename, delete, problems), the person picture and
//! the label chip.

use super::*;
use iced::widget::column;
use meridian_config::words::{t, tf};

pub(super) fn dialog_view<'a>(h: &'a Nexus, d: &'a Dialog) -> Element<'a, Message> {
    let look = h.look;
    let action = |label: &'a str, msg: Message, primary: bool| -> Element<'a, Message> {
        button(text(label).size(14))
            .padding([8, 16])
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(Background::Color(if primary {
                        Color {
                            a: if hover { 0.85 } else { 1.0 },
                            ..look.accent
                        }
                    } else {
                        Color {
                            a: if hover { 0.14 } else { 0.08 },
                            ..look.ink
                        }
                    })),
                    text_color: if primary { look.on_accent } else { look.text },
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .on_press(msg)
            .into()
    };
    let (title, body, buttons): (String, Element<'a, Message>, Vec<Element<'a, Message>>) = match d
    {
        Dialog::Delete(paths, _) => {
            let what = if paths.len() == 1 {
                format!(
                    "\"{}\"",
                    paths[0]
                        .file_name()
                        .map(|n| n.to_string_lossy())
                        .unwrap_or_default()
                )
            } else {
                tf("these {v1} items", &[("v1", &(paths.len()))])
            };
            (
                tf("Delete {what} forever?", &[("what", &what)]),
                text(if h.location == Location::Trash {
                    t("They can'trashed be restored.")
                } else {
                    t("They're on a drive that has no Trash, so they can'trashed be restored.")
                })
                .size(14)
                .color(look.text_2)
                .into(),
                vec![
                    action(t("Cancel"), Message::Cancel, false),
                    action(t("Delete Forever"), Message::Confirm, true),
                ],
            )
        }
        Dialog::EmptyTrash => (
            t("Empty the Trash?").into(),
            text(t("Everything in it is deleted forever."))
                .size(14)
                .color(look.text_2)
                .into(),
            vec![
                action(t("Cancel"), Message::Cancel, false),
                action(t("Empty Trash"), Message::Confirm, true),
            ],
        ),
        Dialog::Replace(path) => (
            tf("Replace \"{v1}\"?", &[("v1", &(path.file_name()
                    .map(|n| n.to_string_lossy())
                    .unwrap_or_default()))]),
            text(t("A file with that name is already in this folder. Saving replaces it."))
                .size(14)
                .color(look.text_2)
                .into(),
            vec![
                action(t("Cancel"), Message::Cancel, false),
                action(t("Replace"), Message::Confirm, true),
            ],
        ),
        Dialog::Problem(why) => (
            t("Something went wrong").into(),
            text(why.clone()).size(14).color(look.text_2).into(),
            vec![action("OK", Message::Cancel, true)],
        ),
        Dialog::Properties(e, trashed) => {
            let line = |k: &'static str, v: String| -> Element<'a, Message> {
                row![
                    text(k).size(13).color(look.text_2).width(110),
                    text(v).size(13).color(look.text)
                ]
                .spacing(10)
                .into()
            };
            let mut col = Column::new().spacing(6);
            col = col.push(line(t("Kind"), e.kind.describe().to_string()));
            if !e.is_dir {
                col = col.push(line(t("Size"), files::human_size(e.size)));
            } else if let Ok(n) = std::fs::read_dir(&e.path).map(|d| d.count()) {
                col = col.push(line(
                    t("Contains"),
                    if n == 1 {
                        t("1 item").into()
                    } else {
                        format!("{n} items")
                    },
                ));
            }
            match trashed {
                Some(trashed) => {
                    col = col
                        .push(line(
                            t("Was in"),
                            trashed.original
                                .parent()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        ))
                        .push(line(
                            t("Deleted"),
                            deleted_when(&trashed.deleted, meridian_shell::dates::local_offset()),
                        ));
                }
                None => {
                    col = col
                        .push(line(
                            t("Where"),
                            e.path
                                .parent()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        ))
                        .push(line(
                            t("Modified"),
                            when(e.modified, meridian_shell::dates::local_offset()),
                        ));
                }
            }
            (
                e.name.clone(),
                col.into(),
                vec![action(t("Close"), Message::Cancel, true)],
            )
        }
    };
    let mut buttons_row = Row::with_children(buttons).spacing(8);
    buttons_row = buttons_row.align_y(Alignment::Center);
    let card = container(
        column![
            text(title).size(18).color(look.text),
            body,
            container(buttons_row).align_right(Length::Fill)
        ]
        .spacing(14),
    )
    .padding(22)
    .max_width(460)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface)),
        border: Border {
            radius: look.radius.into(),
            color: look.line,
            width: 1.0,
        },
        ..container::Style::default()
    });
    // A dim layer that catches clicks outside.
    mouse_area(
        container(card)
            .center(Length::Fill)
            .style(|_: &Theme| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.35))),
                ..container::Style::default()
            }),
    )
    .on_press(Message::Cancel)
    .into()
}

/// A round badge with someone's initials.
pub(super) fn avatar<'a>(name: &str, seed: &str) -> Element<'a, Message> {
    const COLOURS: [(u8, u8, u8); 6] = [
        (0x2F, 0x6F, 0xD6),
        (0x1E, 0x8A, 0x5A),
        (0xC0, 0x26, 0x6D),
        (0xE0, 0x78, 0x2B),
        (0x6C, 0x63, 0xFF),
        (0x0F, 0x76, 0x6E),
    ];
    let pick = seed.bytes().fold(0usize, |a, b| {
        a.wrapping_mul(31).wrapping_add(usize::from(b))
    });
    let (r, g, b) = COLOURS[pick % COLOURS.len()];
    let initials: String = name
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .collect::<String>()
        .to_uppercase();
    container(text(initials).size(12).color(Color::WHITE))
        .width(30)
        .height(30)
        .center_x(30)
        .center_y(30)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color::from_rgb8(r, g, b))),
            border: Border {
                radius: 15.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// The label chip: Internal, Confidential (amber), Restricted (red).
pub(super) fn label_chip<'a>(look: Look, label: Label) -> Element<'a, Message> {
    let colour = match label {
        Label::Internal => look.accent,
        Label::Confidential => look.amber,
        Label::Restricted => look.red,
    };
    container(text(label.name()).size(12).color(colour))
        .padding([2, 8])
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color { a: 0.14, ..colour })),
            border: Border {
                radius: 10.0.into(),
                color: Color { a: 0.5, ..colour },
                width: 1.0,
            },
            ..container::Style::default()
        })
        .into()
}
