//! The list view: its header and rows.

use super::*;
use meridian_config::words::t;

/// Column widths of the list view (shares of the row), the header and the
/// rows alike: Name, Size, Modified, Kind; in the Trash: Name, From, Deleted.
pub(super) const COL_NAME: u16 = 5;
pub(super) const COL_SIZE: u16 = 2;
pub(super) const COL_MODIFIED: u16 = 3;
pub(super) const COL_KIND: u16 = 2;
pub(super) const COL_FROM: u16 = 4;
/// Narrower windows drop columns (window-sizes.md).
pub(super) const LIST_WIDE: f32 = 760.0;
pub(super) const LIST_MEDIUM: f32 = 560.0;

/// The list view's header (decision D39): column names; clicking one sorts
/// by it, again turns the order round; an arrow shows which and how.
pub(super) fn list_header(h: &Nexus) -> Element<'_, Message> {
    let look = h.look;
    let wide = h.size.width >= LIST_WIDE;
    let medium = h.size.width >= LIST_MEDIUM;
    // In the list's font (Paper's italic serif, D95), semibold.
    let bold = iced::Font {
        weight: iced::font::Weight::Semibold,
        ..look.list_font
    };
    // Each column's name, its sort mark at the column's far end, and a
    // thin line before the next column (D95, as in your theme pictures).
    let column = |label: &'static str, by: Option<SortBy>, share: u16| -> Element<'_, Message> {
        let right = by == Some(SortBy::Size);
        let mut parts: Vec<Element<'_, Message>> = Vec::new();
        if right {
            parts.push(Space::new().width(Length::Fill).into());
        }
        parts.push(text(label).size(12).font(bold).color(look.text_2).into());
        if !right {
            parts.push(Space::new().width(Length::Fill).into());
        }
        if let Some(b) = by {
            if h.sort.0 == b {
                parts.push(
                    text(if h.sort.1 { "\u{02C4}" } else { "\u{02C5}" })
                        .size(11)
                        .color(look.text_2)
                        .into(),
                );
            }
        }
        if by != Some(SortBy::Kind) && label != "Deleted" {
            parts.push(
                container(Space::new().width(1).height(14))
                    .style(move |_: &Theme| container::Style {
                        background: Some(Background::Color(look.line)),
                        ..container::Style::default()
                    })
                    .into(),
            );
        }
        if h.rtl {
            parts.reverse();
        }
        let label = Row::with_children(parts)
            .spacing(6)
            .align_y(Alignment::Center);
        match by {
            Some(b) => button(label)
                .padding(0)
                .style(move |_, status| button::Style {
                    text_color: look.text_2,
                    background: matches!(status, button::Status::Hovered)
                        .then_some(Background::Color(Color::TRANSPARENT)),
                    ..button::Style::default()
                })
                .on_press(Message::Sort(b))
                .width(Length::FillPortion(share))
                .into(),
            None => container(label)
                .width(Length::FillPortion(share))
                .align_y(Alignment::Center)
                .into(),
        }
    };
    // The disclosure mark's and the picture's room, then the columns:
    // Name | Date Modified | Size | Kind (D94).
    let mut cells: Vec<Element<'_, Message>> = vec![
        Space::new().width(LIST_LEAD).into(),
        column(t("Name"), Some(SortBy::Name), COL_NAME),
    ];
    if h.location == Location::Trash {
        if medium {
            cells.push(column(t("From"), None, COL_FROM));
        }
        cells.push(column(t("Deleted"), None, COL_MODIFIED));
    } else {
        if medium {
            cells.push(column(
                t("Date Modified"),
                Some(SortBy::Modified),
                COL_MODIFIED,
            ));
        }
        cells.push(column(t("Size"), Some(SortBy::Size), COL_SIZE));
        if wide {
            cells.push(column(t("Kind"), Some(SortBy::Kind), COL_KIND));
        }
    }
    if h.rtl {
        cells.reverse();
    }
    container(
        Row::with_children(cells)
            .spacing(12)
            .align_y(Alignment::Center),
    )
    // A shaded header row, centered vertically.
    .height(LIST_ROW_H)
    .align_y(Alignment::Center)
    .padding([0, 10])
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface_2)),
        border: Border {
            radius: if look.islands {
                island_top()
            } else {
                0.0.into()
            },
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

/// An empty row below the last item, shaded like the rows (D95).
pub(super) fn filler_row<'a>(look: Look, index: usize) -> Element<'a, Message> {
    container(Space::new())
        .height(LIST_ROW_H)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: (index % 2 == 1).then_some(Background::Color(Color {
                a: 0.03,
                ..look.ink
            })),
            ..container::Style::default()
        })
        .into()
}

pub(super) fn list_row<'a>(
    h: &'a Nexus,
    e: &'a Entry,
    offset: i64,
    index: usize,
) -> Element<'a, Message> {
    let look = h.look;
    let selected = h.selected.contains(&e.path);
    let name: Element<'_, Message> = match &h.renaming {
        Some((p, value, _)) if p == &e.path => text_input("", value)
            .id(RENAME_FIELD)
            .on_input(Message::RenameText)
            .on_submit(Message::RenameDone)
            .size(14)
            .padding(2)
            .into(),
        _ => text(e.name.clone())
            .size(14)
            .font(look.list_font)
            .color(look.text)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    };
    // Folders show a disclosure mark before their picture (D94).
    let mark = text(if e.is_dir { "\u{203A}" } else { "" })
        .size(14)
        .color(look.text_2)
        .width(10);
    // The name, then a folder's colour as a dot at the end of the column
    // (D95, as in your theme pictures).
    let mut name_cell = row![container(name).width(Length::Fill).clip(true)]
        .spacing(6)
        .align_y(Alignment::Center);
    if let Some((r, g, b)) = e.is_dir.then(|| h.colors.get(&e.path)).flatten() {
        name_cell = name_cell.push(container(Space::new().width(8).height(8)).style(
            move |_: &Theme| container::Style {
                background: Some(Background::Color(Color::from_rgb8(r, g, b))),
                border: Border {
                    radius: 4.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            },
        ));
    }
    let lead = row![mark, h.list_picture(e, 16)]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(LIST_LEAD);
    let mut cells: Vec<Element<'_, Message>> = vec![
        lead.into(),
        container(name_cell)
            .width(Length::FillPortion(COL_NAME))
            .clip(true)
            .into(),
    ];
    let wide = h.size.width >= LIST_WIDE;
    let medium = h.size.width >= LIST_MEDIUM;
    if h.location == Location::Trash {
        if let Some(t) = h.trashed.get(&e.path) {
            if medium {
                cells.push(
                    text(
                        t.original
                            .parent()
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                    )
                    .size(13)
                    .color(look.text_2)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .width(Length::FillPortion(COL_FROM))
                    .into(),
                );
            }
            cells.push(
                text(deleted_when(
                    &t.deleted,
                    meridian_shell::dates::local_offset(),
                ))
                .size(13)
                .color(look.text_2)
                .wrapping(iced::widget::text::Wrapping::None)
                .width(Length::FillPortion(COL_MODIFIED))
                .into(),
            );
        }
    } else {
        if medium {
            cells.push(
                text(when(e.modified, offset))
                    .size(13)
                    .color(look.list_meta)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .width(Length::FillPortion(COL_MODIFIED))
                    .into(),
            );
        }
        // Sizes line up on the right (D95).
        cells.push(
            text(if e.is_dir {
                "--".to_string()
            } else {
                files::human_size(e.size)
            })
            .size(13)
            .color(look.list_meta)
            .wrapping(iced::widget::text::Wrapping::None)
            .align_x(iced::alignment::Horizontal::Right)
            .width(Length::FillPortion(COL_SIZE))
            .into(),
        );
        if wide {
            cells.push(
                text(files::kind_label(&e.name, e.is_dir))
                    .size(13)
                    .color(look.list_meta)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .width(Length::FillPortion(COL_KIND))
                    .into(),
            );
        }
    }
    if h.rtl {
        cells.reverse();
    }
    let body = container(
        Row::with_children(cells)
            .spacing(12)
            .align_y(Alignment::Center),
    )
    // 24-point rows (D94).
    .height(LIST_ROW_H)
    .padding([0, 10])
    .width(Length::Fill)
    .clip(true)
    .style(move |_: &Theme| container::Style {
        // Every other row is shaded, like a table (decision D39).
        background: if selected {
            Some(Background::Color(Color {
                a: 0.22,
                ..look.accent
            }))
        } else if index % 2 == 1 {
            Some(Background::Color(Color {
                a: 0.03,
                ..look.ink
            }))
        } else {
            None
        },
        ..container::Style::default()
    });
    mouse_area(body)
        .on_press(Message::Click(e.path.clone()))
        .on_double_click(Message::Activate(e.path.clone()))
        .on_right_press(Message::RightClick(Some(e.path.clone())))
        .into()
}
