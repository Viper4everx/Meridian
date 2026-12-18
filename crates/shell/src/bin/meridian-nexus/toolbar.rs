//! The toolbar: Back/Forward, the place's name, search and the action
//! buttons.

use super::*;
use iced::widget::column;
use meridian_config::words::t;

/// The leaning Back/Forward frame picture, made once per colour pair.
pub(super) fn slant_frame(fill: (u8, u8, u8), edge: (u8, u8, u8)) -> image::Handle {
    type Kept = Option<(((u8, u8, u8), (u8, u8, u8)), image::Handle)>;
    thread_local! {
        static KEPT: std::cell::RefCell<Kept> = const { std::cell::RefCell::new(None) };
    }
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        if let Some((key, handle)) = k.as_ref() {
            if *key == (fill, edge) {
                return handle.clone();
            }
        }
        let handle = image::Handle::from_rgba(
            NAV_W,
            NAV_H,
            meridian_shell::bar_style::slanted_pill(NAV_W, NAV_H, 7.0, fill, Some(edge)),
        );
        *k = Some(((fill, edge), handle.clone()));
        handle
    })
}

/// The leaning Back/Forward frame's size (Mecha Cockpit, D88).
pub(super) const NAV_W: u32 = 96;
pub(super) const NAV_H: u32 = 38;

/// Below this width the toolbar's buttons lose their names.
pub(super) const COMPACT: f32 = 760.0;
/// Height of the toolbar (the View menu opens just below it).
pub(super) const TOOLBAR_H: f32 = 58.0;

/// The toolbar across the top of the window, under the title bar (decision
/// D36): Back and Forward, the folder's name, Search in the middle, then
/// New folder, Rename, Delete and View.
pub(super) fn toolbar(h: &Nexus) -> Element<'_, Message> {
    let look = h.look;
    let compact = h.size.width < COMPACT;
    // Buttons that can't be used now are only a little softer, as in your
    // theme pictures (D95).
    let faded = look.text_2;
    // A symbol with its name underneath; softer when it can't be used now.
    let action = |s: Symbol, name: &'static str, msg: Option<Message>, active: bool| {
        let colour = if msg.is_some() { look.text } else { faded };
        let mut inner = Column::new()
            .align_x(Alignment::Center)
            .spacing(3)
            .push(h.symbol(s, 18, colour));
        if !compact {
            inner = inner.width(78).push(
                text(name)
                    .size(11)
                    .color(colour)
                    .wrapping(iced::widget::text::Wrapping::None),
            );
        }
        Element::from(
            plain_button(look, inner.into(), active)
                .padding(if compact { [7, 7] } else { [4, 4] })
                .on_press_maybe(msg),
        )
    };

    // Left: Back and Forward side by side in one rounded frame, then the
    // folder's name.
    let (back_sym, fwd_sym) = if h.rtl {
        (Symbol::Chevron, Symbol::ChevronLeft)
    } else {
        (Symbol::ChevronLeft, Symbol::Chevron)
    };
    let nav_button = |s: Symbol, msg: Option<Message>| {
        let colour = if msg.is_some() { look.text } else { faded };
        Element::from(
            plain_button(look, h.bold_symbol(s, 14, colour), false)
                .padding([11, 13])
                .on_press_maybe(msg),
        )
    };
    let mut nav = vec![
        nav_button(back_sym, (!h.back.is_empty()).then_some(Message::Back)),
        container(Space::new())
            .width(1)
            .height(24)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(look.line)),
                ..container::Style::default()
            })
            .into(),
        nav_button(fwd_sym, (!h.forward.is_empty()).then_some(Message::Forward)),
    ];
    if h.rtl {
        nav.reverse();
    }
    let slant = look.pill_slant;
    let nav = container(Row::with_children(nav).align_y(Alignment::Center))
        .padding(1)
        .style(move |_: &Theme| container::Style {
            border: Border {
                radius: 8.0.into(),
                // Mecha Cockpit: the leaning frame is a picture below.
                color: if slant { Color::TRANSPARENT } else { look.line },
                width: 1.0,
            },
            ..container::Style::default()
        });
    let nav: Element<'_, Message> = if slant {
        // Mecha Cockpit (D88): Back and Forward in a leaning frame, like
        // the desktop pills.
        let (w, hgt) = (NAV_W, NAV_H);
        let edge = rgb(look.accent_2);
        let fill = rgb(meridian_shell::style::solid(look.surface_3));
        let picture = slant_frame(fill, edge);
        stack![
            image(picture).width(w as f32).height(hgt as f32),
            container(nav).center(Length::Fill),
        ]
        .width(w as f32)
        .height(hgt as f32)
        .into()
    } else {
        nav.into()
    };
    let mut left: Vec<Element<'_, Message>> = Vec::new();
    if h.size.width < NARROW {
        left.push(action(
            Symbol::List,
            t("Places"),
            Some(Message::ToggleSidebar),
            h.sidebar_open,
        ));
    }
    left.push(nav);
    left.push(
        text(title_of(h))
            .size(17)
            .font(iced::Font {
                weight: if look.heading_regular {
                    iced::font::Weight::Normal
                } else {
                    iced::font::Weight::Bold
                },
                // Paper's serif titles (D88).
                ..look.title_font.unwrap_or(iced::Font::DEFAULT)
            })
            .color(look.text)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    );
    if h.rtl {
        left.reverse();
    }

    // Middle: Search (the current folder only).
    let search_w = (h.size.width * 0.28).clamp(120.0, 260.0);
    let mut search_row = vec![
        h.symbol(Symbol::Search, 15, look.text_2),
        text_input(t("Search"), &h.query)
            .id(SEARCH_FIELD)
            .on_input(Message::Search)
            .size(14)
            .padding([5, 4])
            .style(move |_: &Theme, _| text_input::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border::default(),
                icon: look.text_2,
                placeholder: look.text_2,
                value: look.text,
                selection: Color {
                    a: 0.35,
                    ..look.accent
                },
            })
            .into(),
    ];
    if h.rtl {
        search_row.reverse();
    }
    let search = container(
        Row::with_children(search_row)
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding([1, 10])
    .width(search_w)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface)),
        border: Border {
            radius: 8.0.into(),
            color: look.line,
            width: 1.0,
        },
        ..container::Style::default()
    });

    // Right: what can be done here.
    let in_folder = matches!(h.location, Location::Folder(_));
    let mut right: Vec<Element<'_, Message>> = Vec::new();
    match h.location {
        Location::Folder(ref p) => {
            if let Some(d) = h
                .drives
                .iter()
                .find(|d| p.starts_with(saved_drives::mount_point(h.uid, d)))
            {
                let at = saved_drives::mount_point(h.uid, d);
                // With icons, like the other buttons (your request, D99).
                right.push(action(
                    Symbol::Eject,
                    t("Disconnect"),
                    Some(Message::DisconnectDrive(at.clone())),
                    false,
                ));
                right.push(action(
                    Symbol::Close,
                    t("Forget"),
                    Some(Message::ForgetDrive(at)),
                    false,
                ));
            }
        }
        // With an icon, like the other buttons (your request, D99).
        Location::Trash => right.push(action(
            Symbol::Trash,
            t("Empty Trash"),
            (!h.entries.is_empty()).then_some(Message::EmptyTrash),
            false,
        )),
        Location::Starred | Location::Media | Location::Cloud(_) => {}
    }
    // The Trash: Restore instead of New Folder, Rename and Delete; Empty
    // Trash empties it (your request, D99). Deleting just some items
    // forever is in the right-click menu and on the Delete key.
    let in_trash = h.location == Location::Trash;
    if in_trash {
        right.push(action(
            Symbol::Restore,
            t("Restore"),
            (!h.selected.is_empty()).then_some(Message::RestoreSelected),
            false,
        ));
    } else {
        right.push(action(
            Symbol::FolderPlus,
            t("New Folder"),
            in_folder.then_some(Message::NewFolder),
            false,
        ));
        right.push(action(
            Symbol::Pencil,
            t("Rename"),
            match h.selected.iter().next() {
                Some(p)
                    if (in_folder || h.location == Location::Starred) && h.selected.len() == 1 =>
                {
                    Some(Message::StartRename(p.clone()))
                }
                _ => None,
            },
            false,
        ));
        right.push(action(
            Symbol::Trash,
            t("Delete"),
            (!h.selected.is_empty()
                && !matches!(h.location, Location::Cloud(_) | Location::Media))
                .then_some(Message::Delete),
            false,
        ));
    }
    // The symbol of the view it switches to (D95, as in your pictures).
    right.push(action(
        if h.shown_view() == View::List {
            Symbol::Grid
        } else {
            Symbol::List
        },
        t("View"),
        // One press switches between icons and list (your request).
        Some(Message::SetView(if h.shown_view() == View::Icons {
            View::List
        } else {
            View::Icons
        })),
        false,
    ));
    if h.rtl {
        right.reverse();
    }

    let left = container(
        Row::with_children(left)
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .clip(true)
    .align_x(if h.rtl {
        iced::alignment::Horizontal::Right
    } else {
        iced::alignment::Horizontal::Left
    });
    let right = container(
        Row::with_children(right)
            .spacing(if compact { 2 } else { 4 })
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .align_x(if h.rtl {
        iced::alignment::Horizontal::Left
    } else {
        iced::alignment::Horizontal::Right
    });
    // The search box only while searching (D95).
    let mut parts: Vec<Element<'_, Message>> = if h.searching || !h.query.is_empty() {
        vec![left.into(), search.into(), right.into()]
    } else {
        vec![left.into(), right.into()]
    };
    if h.rtl {
        parts.reverse();
    }
    let bar = container(
        Row::with_children(parts)
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .padding([0, 12])
    .height(TOOLBAR_H)
    .align_y(iced::alignment::Vertical::Center)
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface_2)),
        // Islands (D88): the title bar and toolbar are one rounded box.
        border: if look.islands {
            Border {
                radius: island_bottom(),
                color: look.line,
                width: 1.0,
            }
        } else {
            Border::default()
        },
        ..container::Style::default()
    });
    if look.islands {
        return bar.into();
    }
    // A line between the toolbar and the window below it, in the window
    // outline's colour.
    column![bar, outline_line(h, Length::Fill, Length::Fixed(1.0))].into()
}
