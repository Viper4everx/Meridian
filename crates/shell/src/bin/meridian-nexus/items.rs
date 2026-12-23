//! Folder contents as tiles and photos, the floating islands (Smoked
//! Bento), and the footer.

use super::*;
use iced::widget::column;
use meridian_config::words::{t, tf};

/// How round floating islands are (Smoked Bento, D88).
pub(super) const ISLAND_RADIUS: f32 = meridian_shell::style::ISLAND_RADIUS;
/// The gap between islands.
pub(super) const ISLAND_GAP: f32 = meridian_shell::style::ISLAND_GAP;

/// Rounded top corners only (an island's upper part).
pub(super) fn island_top() -> iced::border::Radius {
    iced::border::Radius {
        top_left: ISLAND_RADIUS,
        top_right: ISLAND_RADIUS,
        bottom_right: 0.0,
        bottom_left: 0.0,
    }
}

/// Rounded bottom corners only (an island's lower part).
pub(super) fn island_bottom() -> iced::border::Radius {
    iced::border::Radius {
        top_left: 0.0,
        top_right: 0.0,
        bottom_right: ISLAND_RADIUS,
        bottom_left: ISLAND_RADIUS,
    }
}

/// A floating island: a rounded box with a faint edge (D88).
pub(super) fn island<'a>(
    look: Look,
    content: Element<'a, Message>,
    fill: Color,
) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: ISLAND_RADIUS.into(),
                color: look.line,
                width: 1.0,
            },
            ..container::Style::default()
        })
        .into()
}

/// A subtle dividing line inside the window: under the toolbar, above the
/// bottom bar, and between the sidebar and files.
pub(super) fn outline_line<'a>(h: &Nexus, width: Length, height: Length) -> Element<'a, Message> {
    if h.look.dashed {
        // Story Book (D88): a dashed pen line.
        let colour = meridian_shell::style::outline(h.look, h.focused);
        return meridian_shell::pattern::dashes(colour, width == Length::Fill).into();
    }
    let colour = h.look.line;
    container(Space::new())
        .width(width)
        .height(height)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(colour)),
            ..container::Style::default()
        })
        .into()
}

/// One item in the icon view.
pub(super) fn tile<'a>(h: &'a Nexus, e: &'a Entry) -> Element<'a, Message> {
    let look = h.look;
    let selected = h.selected.contains(&e.path);
    let hovered = h.hovered.as_ref() == Some(&e.path);
    let name: Element<'_, Message> = match &h.renaming {
        Some((p, value, _)) if p == &e.path => text_input("", value)
            .id(RENAME_FIELD)
            .on_input(Message::RenameText)
            .on_submit(Message::RenameDone)
            .size(13)
            .padding(3)
            .into(),
        _ => text(shorten(&e.name, 30))
            .size(13)
            .color(look.text)
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .into(),
    };
    let body = container(
        column![
            container(h.item_picture(e, 64)).center_x(Length::Fill),
            name
        ]
        .spacing(6),
    )
    .width(TILE_W)
    .height(126)
    .padding(6)
    // No box around items, only a soft tint under the pointer (D94).
    .style(move |_: &Theme| container::Style {
        background: if selected {
            Some(Background::Color(Color {
                a: 0.22,
                ..look.accent
            }))
        } else if hovered {
            Some(Background::Color(Color {
                a: 0.07,
                ..look.ink
            }))
        } else {
            None
        },
        border: Border {
            radius: 8.0.into(),
            color: if selected {
                Color {
                    a: 0.6,
                    ..look.accent
                }
            } else {
                Color::TRANSPARENT
            },
            width: 1.0,
        },
        ..container::Style::default()
    });
    mouse_area(body)
        .on_enter(Message::Hover(Some(e.path.clone())))
        .on_exit(Message::Hover(None))
        .on_press(Message::Click(e.path.clone()))
        .on_double_click(Message::Activate(e.path.clone()))
        .on_right_press(Message::RightClick(Some(e.path.clone())))
        .into()
}

/// One picture in the Gallery's photo grid: a large thumbnail filling its
/// box, the name below. Folders and other files keep their icon.
pub(super) fn photo_tile<'a>(h: &'a Nexus, e: &'a Entry) -> Element<'a, Message> {
    let look = h.look;
    let selected = h.selected.contains(&e.path);
    let picture: Element<'a, Message> = match h.covers.get(&e.path) {
        // Already cut to the box's shape, so it fills it exactly.
        Some(handle) => image(handle.clone())
            .content_fit(iced::ContentFit::Fill)
            .width(PHOTO_W - 12.0)
            .height(PHOTO_H)
            .into(),
        None => container(h.item_picture(e, 64))
            .width(PHOTO_W - 12.0)
            .height(PHOTO_H)
            .center_x(PHOTO_W - 12.0)
            .center_y(PHOTO_H)
            .into(),
    };
    let name: Element<'a, Message> = match &h.renaming {
        Some((p, value, _)) if p == &e.path => text_input("", value)
            .id(RENAME_FIELD)
            .on_input(Message::RenameText)
            .on_submit(Message::RenameDone)
            .size(13)
            .padding(3)
            .into(),
        _ => text(shorten(&e.name, 24))
            .size(12)
            .color(look.text_2)
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .into(),
    };
    let body = container(column![picture, name].spacing(6))
        .width(PHOTO_W)
        .padding(6)
        .style(move |_: &Theme| container::Style {
            background: selected.then_some(Background::Color(Color {
                a: 0.22,
                ..look.accent
            })),
            border: Border {
                radius: 8.0.into(),
                color: if selected {
                    Color {
                        a: 0.6,
                        ..look.accent
                    }
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
            },
            ..container::Style::default()
        });
    mouse_area(body)
        .on_press(Message::Click(e.path.clone()))
        .on_double_click(Message::Activate(e.path.clone()))
        .on_right_press(Message::RightClick(Some(e.path.clone())))
        .into()
}

pub(super) fn content(h: &Nexus) -> Element<'_, Message> {
    let look = h.look;
    if let Location::Cloud(id) = h.location {
        let name = places::CLOUD_SERVICES
            .iter()
            .find(|(k, _)| *k == id)
            .map(|(_, n)| *n)
            .unwrap_or_default();
        return container(
            column![
                h.symbol(Symbol::Cloud, 48, look.text_2),
                text(name).size(22).color(look.text),
                text(tf("{name} connects once accounts come to Settings.\nUntil then, your files there can be opened in Waterfox.", &[("name", &name)]))
                .size(14)
                .color(look.text_2)
                .align_x(iced::alignment::Horizontal::Center),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into();
    }
    if let Some(why) = &h.unreadable {
        return container(text(why.clone()).size(15).color(look.text_2))
            .center(Length::Fill)
            .into();
    }
    if h.entries.is_empty() {
        let note = if !h.query.trim().is_empty() && !h.listed.is_empty() {
            tf("Nothing here has \u{201c}{v1}\u{201d} in its name.", &[("v1", &(h.query.trim()))])
        } else {
            match h.location {
                Location::Trash => t("The Trash is empty."),
                Location::Starred => {
                    t("Nothing is starred yet.\nRight-click a file or folder and choose Add to Starred.")
                }
                _ => t("This folder is empty."),
            }
            .to_string()
        };
        let icon = match h.location {
            Location::Trash => Symbol::Trash,
            Location::Starred => Symbol::Star,
            _ => Symbol::Folder,
        };
        let empty = mouse_area(
            container(
                column![
                    h.symbol(icon, 36, look.text_2),
                    text(note)
                        .size(14)
                        .color(look.text_2)
                        .align_x(iced::alignment::Horizontal::Center),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .center(Length::Fill),
        )
        .on_press(Message::BackgroundClick)
        .on_right_press(Message::RightClick(None));
        if h.shown_view() == View::List {
            let rows = iced::widget::responsive(move |size| {
                let room = (size.height / LIST_ROW_H).floor() as usize;
                let mut col = Column::new().width(Length::Fill);
                for i in 0..room {
                    col = col.push(filler_row(look, i));
                }
                col.into()
            });
            return stack![rows, empty]
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }
        return empty.into();
    }
    let offset = meridian_shell::dates::local_offset();
    let items: Element<'_, Message> = match h.shown_view() {
        View::Icons => {
            let gallery = h.in_gallery();
            let tiles: Vec<Element<'_, Message>> = h
                .entries
                .iter()
                .map(|e| {
                    if gallery {
                        photo_tile(h, e)
                    } else {
                        tile(h, e)
                    }
                })
                .collect();
            Row::with_children(tiles)
                .spacing(TILE_GAP)
                .wrap()
                .vertical_spacing(TILE_GAP)
                .into()
        }
        // Built below, with rows to the bottom of the window.
        View::List => Space::new().into(),
    };
    // The list's header stays put while the rows scroll. The list runs
    // edge to edge, and its shaded rows go on to the bottom of the window
    // (D95, as in your theme pictures).
    if h.shown_view() == View::List {
        let count = h.entries.len();
        let rows = iced::widget::responsive(move |size| {
            let mut col = Column::with_children(
                h.entries
                    .iter()
                    .enumerate()
                    .map(|(i, e)| list_row(h, e, offset, i))
                    .collect::<Vec<_>>(),
            );
            let room = (size.height / LIST_ROW_H).floor() as usize;
            for i in count..room {
                col = col.push(filler_row(h.look, i));
            }
            meridian_shell::style::scroll(look, col.width(Length::Fill))
                .height(Length::Fill)
                .width(Length::Fill)
                .into()
        });
        return column![
            list_header(h),
            mouse_area(rows)
                .on_press(Message::BackgroundClick)
                .on_right_press(Message::RightClick(None)),
        ]
        .into();
    }
    // Clicking the empty space below the items clears the selection; a
    // right-click there opens the folder's own menu.
    mouse_area(
        meridian_shell::style::scroll(look, container(items).padding([8, 16]).width(Length::Fill))
            .height(Length::Fill)
            .width(Length::Fill),
    )
    .on_press(Message::BackgroundClick)
    .on_right_press(Message::RightClick(None))
    .into()
}

pub(super) fn footer(h: &Nexus) -> Element<'_, Message> {
    let look = h.look;
    // The theme's footer (D95, from your theme pictures): its colour, a
    // typewriter font, capitals.
    let font = if look.foot_mono {
        iced::Font::MONOSPACE
    } else {
        look.font
    };
    let words = move |t: String| -> String {
        if look.foot_caps {
            t.to_uppercase()
        } else {
            t
        }
    };
    let mut items: Vec<Element<'_, Message>> = Vec::new();
    if let Location::Folder(p) = &h.location {
        let crumbs = files::breadcrumbs(p, &h.home);
        let last = crumbs.len().saturating_sub(1);
        for (i, (name, path)) in crumbs.into_iter().enumerate() {
            // Home folders by their sidebar names ("Gallery", not "Pictures").
            let name = h
                .folders
                .iter()
                .find(|(_, f)| *f == path)
                .map(|(label, _)| (*label).to_string())
                .unwrap_or(name);
            if i > 0 {
                items.push(h.symbol(
                    if h.rtl {
                        Symbol::ChevronLeft
                    } else {
                        Symbol::Chevron
                    },
                    12,
                    look.foot_text,
                ));
            }
            // The current folder in the theme's crumb colours; the others
            // in the footer's.
            let label = text(words(name)).size(13).font(font);
            let label = if i == last {
                label
            } else {
                label.color(look.foot_text)
            };
            items.push(
                crumb_button(look, label.into(), i == last)
                    .padding([3, 8])
                    .on_press(Message::Go(Location::Folder(path)))
                    .into(),
            );
        }
    }
    items.push(Space::new().width(Length::Fill).into());
    if !h.selected.is_empty() {
        let n = h.selected.len();
        items.push(
            text(if n == 1 {
                t("1 selected").to_string()
            } else {
                tf("{n} selected", &[("n", &n)])
            })
            .size(12)
            .color(look.text_2)
            .into(),
        );
    }
    // On organization computers only (blueprint).
    if h.organization {
        items.push(text(t("Managed by IT")).size(12).color(look.text_2).into());
    }
    // How many items are here (D95, as in your theme pictures).
    if !matches!(h.location, Location::Cloud(_)) {
        let n = h.entries.len();
        items.push(
            text(words(if n == 1 {
                t("1 item").to_string()
            } else {
                tf("{n} items", &[("n", &n)])
            }))
            .size(12)
            .font(font)
            .color(look.foot_text)
            .into(),
        );
    }
    if h.rtl {
        items.reverse();
    }
    let bar = container(
        Row::with_children(items)
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding([6, 12])
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: (!look.islands).then_some(Background::Color(look.surface_2)),
        ..container::Style::default()
    });
    if look.islands {
        let sep = container(Space::new())
            .width(Length::Fill)
            .height(1)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(look.line)),
                ..container::Style::default()
            });
        return column![sep, bar].into();
    }
    // A clear line between the files and the folder path (your request).
    column![outline_line(h, Length::Fill, Length::Fixed(1.0)), bar].into()
}
