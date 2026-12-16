//! The right-click menu and folder colours.

use super::*;
use iced::widget::column;
use meridian_config::words::{t, tf};

/// Text and symbols for things that can't be used now, blended into the
/// background (symbol pictures are drawn in a solid colour).
pub(super) fn faded(look: Look, under: Color) -> Color {
    let mix = |a: f32, b: f32| b + (a - b) * 0.4;
    Color {
        r: mix(look.text.r, under.r),
        g: mix(look.text.g, under.g),
        b: mix(look.text.b, under.b),
        a: 1.0,
    }
}

pub(super) fn menu_item<'a>(
    h: &'a Nexus,
    s: Symbol,
    label: &'a str,
    msg: Option<Message>,
) -> Element<'a, Message> {
    let look = h.look;
    let enabled = msg.is_some();
    let colour = if enabled {
        look.text
    } else {
        faded(look, look.surface)
    };
    plain_button(
        look,
        row![h.symbol(s, 16, colour), text(label).size(14).color(colour)]
            .spacing(10)
            .align_y(Alignment::Center)
            .into(),
        false,
    )
    .padding([6, 10])
    .width(Length::Fill)
    .on_press_maybe(msg)
    .into()
}

pub(super) fn menu_card<'a>(look: Look, content: Element<'a, Message>) -> Element<'a, Message> {
    container(content)
        .padding(6)
        .width(MENU_W)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            border: Border {
                radius: look.radius.into(),
                color: look.line,
                width: 1.0,
            },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
                offset: iced::Vector::new(0.0, 4.0),
                blur_radius: 14.0,
            },
            ..container::Style::default()
        })
        .into()
}

pub(super) fn divider<'a>(look: Look) -> Element<'a, Message> {
    container(Space::new())
        .height(1)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.line)),
            ..container::Style::default()
        })
        .into()
}

pub(super) fn context_menu<'a>(h: &'a Nexus, m: &'a Menu) -> Element<'a, Message> {
    let look = h.look;
    let in_trash = h.location == Location::Trash;
    // In Media, the Music and Videos folders stay put (D109).
    let in_media = h.location == Location::Media;
    let mut col = Column::new().spacing(2);
    match (&m.target, in_trash) {
        (Some(target), true) => {
            col = col
                .push(menu_item(
                    h,
                    Symbol::Restore,
                    t("Restore"),
                    Some(Message::Restore(target.clone())),
                ))
                .push(menu_item(
                    h,
                    Symbol::TrashForever,
                    t("Delete Forever"),
                    Some(Message::Delete),
                ))
                .push(divider(look))
                .push(menu_item(
                    h,
                    Symbol::Info,
                    t("Properties"),
                    Some(Message::Properties(target.clone())),
                ));
        }
        (Some(target), false) => {
            // The icon row: Cut, Copy, Paste, Rename, Delete (blueprint).
            let held = clipboard::location()
                .and_then(|f| clipboard::load(&f))
                .is_some();
            let icon = |s: Symbol, msg: Option<Message>| -> Element<'_, Message> {
                let colour = if msg.is_some() {
                    look.text
                } else {
                    faded(look, look.surface)
                };
                plain_button(look, h.symbol(s, 18, colour), false)
                    .padding(8)
                    .on_press_maybe(msg)
                    .into()
            };
            col = col.push(
                row![
                    icon(Symbol::Cut, (!in_media).then_some(Message::Cut)),
                    icon(Symbol::Copy, Some(Message::Copy)),
                    icon(
                        Symbol::Paste,
                        (held && h.current_dir().is_some()).then_some(Message::Paste)
                    ),
                    icon(
                        Symbol::Pencil,
                        (!in_media).then(|| Message::StartRename(target.clone()))
                    ),
                    icon(Symbol::Trash, (!in_media).then_some(Message::Delete)),
                ]
                .spacing(4),
            );
            col = col.push(divider(look));
            if !target.is_dir() {
                col = col.push(menu_item(
                    h,
                    Symbol::Apps,
                    t("Open with…"),
                    Some(Message::OpenWith(target.clone())),
                ));
            }
            let chevron = if h.rtl {
                Symbol::ChevronLeft
            } else {
                Symbol::Chevron
            };
            col = col.push(
                plain_button(
                    look,
                    row![
                        h.symbol(Symbol::Screen, 16, look.text),
                        text(t("Open on desktop")).size(14).width(Length::Fill),
                        h.symbol(chevron, 14, look.text_2)
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .into(),
                    m.desktops_open,
                )
                .padding([6, 10])
                .width(Length::Fill)
                .on_press(Message::ToggleDesktops),
            );
            if m.desktops_open {
                for (i, count) in h.window_counts.iter().enumerate() {
                    let d = (i + 1) as u8;
                    let label = match count {
                        0 => tf("Desktop {d} · empty", &[("d", &d)]),
                        1 => tf("Desktop {d} · 1 window", &[("d", &d)]),
                        n => tf("Desktop {d} · {n} windows", &[("d", &d), ("n", &n)]),
                    };
                    col = col.push(
                        container(
                            plain_button(look, text(label).size(13).into(), false)
                                .padding([5, 10])
                                .width(Length::Fill)
                                .on_press(Message::OpenOnDesktop(target.clone(), d)),
                        )
                        .padding(iced::Padding {
                            left: 22.0,
                            ..iced::Padding::ZERO
                        }),
                    );
                }
            }
            let starred = h.starred.contains(target);
            col = col.push(menu_item(
                h,
                Symbol::Star,
                if starred {
                    t("Remove from Starred")
                } else {
                    t("Add to Starred")
                },
                Some(Message::Star(!starred)),
            ));
            if target.is_dir() {
                col = col.push(folder_colors(h, target));
            }
            // Organization computers (they have a directory); files only.
            let shareable = h.directory.is_some() && !target.is_dir();
            col = col
                .push(menu_item(
                    h,
                    Symbol::Share,
                    t("Share in Messages"),
                    shareable.then(|| Message::Share(target.clone())),
                ))
                .push(divider(look))
                .push(menu_item(
                    h,
                    Symbol::Info,
                    t("Properties"),
                    Some(Message::Properties(target.clone())),
                ));
        }
        (None, true) => {
            col = col.push(menu_item(
                h,
                Symbol::Trash,
                t("Empty Trash"),
                (!h.entries.is_empty()).then_some(Message::EmptyTrash),
            ));
        }
        (None, false) => {
            let held = clipboard::location()
                .and_then(|f| clipboard::load(&f))
                .is_some();
            // Starred is a list, not a folder: nothing can be made or
            // pasted there.
            if h.current_dir().is_some() {
                col = col
                    .push(menu_item(
                        h,
                        Symbol::Plus,
                        t("New folder"),
                        Some(Message::NewFolder),
                    ))
                    .push(menu_item(
                        h,
                        Symbol::Paste,
                        t("Paste"),
                        held.then_some(Message::Paste),
                    ))
                    .push(divider(look));
            }
            col = col.push(menu_item(
                h,
                if h.shown_view() == View::Icons {
                    Symbol::List
                } else {
                    Symbol::Grid
                },
                if h.shown_view() == View::Icons {
                    t("Show as list")
                } else {
                    t("Show as icons")
                },
                Some(Message::SetView(if h.shown_view() == View::Icons {
                    View::List
                } else {
                    View::Icons
                })),
            ));
        }
    }
    menu_card(look, col.into())
}

/// "Folder color" in a folder's right-click menu (decision D37): the
/// theme's colour and eight others as round swatches; the chosen one has a
/// ring.
pub(super) fn folder_colors<'a>(h: &'a Nexus, folder: &Path) -> Element<'a, Message> {
    let look = h.look;
    let current = h.colors.name(folder);
    let swatch = |rgb: (u8, u8, u8), name: Option<&'static str>| -> Element<'a, Message> {
        let chosen = current == name;
        let fill = Color::from_rgb8(rgb.0, rgb.1, rgb.2);
        button(Space::new().width(16).height(16))
            .padding(0)
            .style(move |_, status| button::Style {
                background: Some(Background::Color(fill)),
                border: Border {
                    radius: 9.0.into(),
                    color: if chosen {
                        look.text
                    } else if status == button::Status::Hovered {
                        Color {
                            a: 0.6,
                            ..look.text
                        }
                    } else {
                        Color::TRANSPARENT
                    },
                    width: 2.0,
                },
                ..button::Style::default()
            })
            .on_press(Message::FolderColor(name))
            .into()
    };
    let mut swatches = vec![swatch(rgb(look.folder_bottom), None)];
    for (name, rgb) in colors::PALETTE {
        swatches.push(swatch(rgb, Some(t(name))));
    }
    if h.rtl {
        swatches.reverse();
    }
    let mut title = vec![
        h.symbol(Symbol::Folder, 16, look.text),
        text(t("Folder color")).size(14).into(),
    ];
    if h.rtl {
        title.reverse();
    }
    column![
        container(
            Row::with_children(title)
                .spacing(10)
                .align_y(Alignment::Center)
        )
        .padding([6, 10]),
        container(Row::with_children(swatches).spacing(5)).padding(iced::Padding {
            top: 0.0,
            bottom: 6.0,
            left: 12.0,
            right: 12.0,
        }),
    ]
    .into()
}
