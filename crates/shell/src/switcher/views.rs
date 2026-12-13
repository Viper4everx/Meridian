//! What is drawn: the window list, menus, the label and the icons around
//! the button.

use super::*;
use meridian_config::words::{t, tf};

pub(super) fn panel<'a>(look: Look, content: Element<'a, Message>, width: f32) -> Element<'a, Message> {
    container(content)
        .width(width)
        .padding(5)
        .style(move |_: &Theme| container::Style {
            background: Some(look.depth()),
            border: Border {
                color: Color {
                    a: 0.45,
                    ..look.accent
                },
                width: 1.0,
                radius: look.radius.into(),
            },
            text_color: Some(look.text),
            ..container::Style::default()
        })
        .into()
}

/// A row in the shared menu style: highlighted rows get a stronger
/// background and the 2 px accent bar at their leading edge.
pub(super) fn menu_row<'a>(
    look: Look,
    rtl: bool,
    on: bool,
    content: Element<'a, Message>,
    height: f32,
    press: Message,
) -> Element<'a, Message> {
    let bar = container(Space::new())
        .width(2)
        .height(18)
        .style(move |_: &Theme| container::Style {
            background: on.then_some(Background::Color(look.accent)),
            ..container::Style::default()
        });
    let content = container(content).width(Length::Fill).align_x(if rtl {
        Alignment::End
    } else {
        Alignment::Start
    });
    let inner = if rtl {
        row![content, bar]
    } else {
        row![bar, content]
    }
    .spacing(10)
    .align_y(Alignment::Center)
    .height(Length::Fill);
    button(inner)
        .width(Length::Fill)
        .height(height)
        .padding(iced::Padding::from([0, 6]))
        .style(move |_, _| button::Style {
            background: on.then_some(Background::Color(Color {
                a: 0.08,
                ..look.ink
            })),
            text_color: look.text,
            border: Border {
                radius: 5.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

pub(super) fn title_line<'a>(look: Look, rtl: bool, label: String) -> Element<'a, Message> {
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };
    container(text(label).size(12).font(bold).color(look.text_2))
        .height(TITLE_H)
        .padding(iced::Padding::from([8, 12]))
        .width(Length::Fill)
        .align_x(if rtl {
            Alignment::End
        } else {
            Alignment::Start
        })
        .into()
}

pub(super) fn nothing_line<'a>(look: Look) -> Element<'a, Message> {
    container(
        text(t("Nothing open on this desktop"))
            .size(13)
            .color(look.text_2),
    )
    .padding(iced::Padding::from([8, 12]))
    .width(Length::Fill)
    .into()
}

pub(super) fn list_panel(m: &Switcher) -> Element<'_, Message> {
    let look = m.look;
    let mut list = Column::new().push(title_line(
        look,
        m.rtl,
        tf("Open on desktop {v1}", &[("v1", &(m.current_desktop.max(1)))]),
    ));
    if m.nothing || m.windows.is_empty() {
        list = list.push(nothing_line(look));
    }
    for (i, w) in m.windows.iter().enumerate() {
        let on = i == m.nav.row;
        let tile: Element<'_, Message> = image(m.tile(&w.2, LIST_TILE))
            .width(LIST_TILE as f32)
            .height(LIST_TILE as f32)
            .opacity(if w.4 { 0.45_f32 } else { 1.0 })
            .into();
        let title_color = if w.4 { look.text_2 } else { look.text };
        let title: Element<'_, Message> = text(one_line(&w.1, 36))
            .size(13)
            .color(title_color)
            .wrapping(text::Wrapping::None)
            .into();
        let mut tail: Vec<Element<'_, Message>> = Vec::new();
        if w.4 {
            tail.push(text("minimized").size(11).color(look.text_2).into());
        }
        if w.3 {
            // The current window: a small accent dot.
            tail.push(text("●").size(9).color(look.accent).into());
        }
        let mut parts: Vec<Element<'_, Message>> =
            vec![tile, container(title).width(Length::Fill).clip(true).into()];
        parts.extend(tail);
        if m.rtl {
            parts.reverse();
        }
        let content = iced::widget::Row::with_children(parts)
            .spacing(10)
            .align_y(Alignment::Center)
            .into();
        list = list.push(
            mouse_area(menu_row(
                look,
                m.rtl,
                on,
                content,
                ROW_H,
                Message::Activate(i),
            ))
            .on_enter(Message::Hover(i))
            .on_right_press(Message::OpenMenu(i)),
        );
    }
    panel(look, list.into(), PANEL_W)
}

pub(super) fn window_menu(m: &Switcher) -> Element<'_, Message> {
    let look = m.look;
    let maximized = m.windows.get(m.nav.row).is_some_and(|w| w.5);
    let mut list = Column::new();
    for (i, item) in m.menu_items().into_iter().enumerate() {
        let on = m.nav.level != Level::List && m.nav.menu_row == i;
        let (symbol, label) = match item {
            MenuItem::Maximize if maximized => (Symbol::Screen, t("Restore size")),
            MenuItem::Maximize => (Symbol::Screen, t("Maximize")),
            MenuItem::Close => (Symbol::Close, t("Close window")),
            MenuItem::MoveTo => (Symbol::Arrange, t("Move to desktop")),
        };
        let icon = m.symbol(symbol, true);
        let words: Element<'_, Message> = text(label).size(13).into();
        let mut parts: Vec<Element<'_, Message>> = vec![icon, words];
        if item == MenuItem::MoveTo {
            parts.push(Space::new().width(Length::Fill).into());
            parts.push(m.symbol(
                if m.rtl {
                    Symbol::ChevronLeft
                } else {
                    Symbol::Chevron
                },
                true,
            ));
        }
        if m.rtl {
            parts.reverse();
        }
        let content = iced::widget::Row::with_children(parts)
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into();
        list = list.push(
            mouse_area(menu_row(
                look,
                m.rtl,
                on,
                content,
                MENU_ROW_H,
                Message::MenuPick(item),
            ))
            .on_enter(Message::MenuHover(i)),
        );
    }
    panel(look, list.into(), MENU_W)
}

pub(super) fn desktops_menu(m: &Switcher) -> Element<'_, Message> {
    let look = m.look;
    let mut list = Column::new();
    for (i, d) in m.other_desktops().into_iter().enumerate() {
        let count = m.counts.get(usize::from(d) - 1).copied().unwrap_or(0);
        let content = text(desktop_label(d, count)).size(13).into();
        list = list.push(
            mouse_area(menu_row(
                look,
                m.rtl,
                m.nav.desk_row == i,
                content,
                MENU_ROW_H,
                Message::DeskPick(i),
            ))
            .on_enter(Message::DeskHover(i)),
        );
    }
    panel(look, list.into(), DESK_W)
}

pub(super) fn button_view(m: &Switcher) -> Element<'_, Message> {
    let picture: Element<'_, Message> = match &m.button_image {
        Some(handle) => image(handle.clone()).width(SURFACE).height(SURFACE).into(),
        None => Space::new().width(SURFACE).height(SURFACE).into(),
    };
    mouse_area(picture)
        .on_press(Message::ButtonPressed)
        .on_scroll(Message::Scrolled)
        .into()
}

pub(super) fn label_view<'a>(look: Look, label: &str) -> Element<'a, Message> {
    container(
        text(label.to_string())
            .size(13)
            .color(look.text)
            .wrapping(text::Wrapping::None),
    )
    .height(LABEL_H)
    .width(Switcher::label_width(label))
    .padding(iced::Padding::from([7, 14]))
    .style(move |_: &Theme| container::Style {
        background: Some(look.depth()),
        border: Border {
            color: Color {
                a: 0.45,
                ..look.accent
            },
            width: 1.0,
            radius: (LABEL_H / 2.0).into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// Icons style: the tiles fanned out around the button.
pub(super) fn icons_view(m: &Switcher, center: Pt) -> Vec<Element<'_, Message>> {
    let look = m.look;
    let mut out = Vec::new();
    if m.nothing || m.windows.is_empty() {
        let label = t("Nothing open on this desktop");
        let w = Switcher::label_width(label);
        let x = if center.x > m.screen.w / 2.0 {
            center.x - BUTTON / 2.0 - 10.0 - w
        } else {
            center.x + BUTTON / 2.0 + 10.0
        };
        out.push(
            pin(label_view(look, label))
                .position(Point::new(x, center.y - LABEL_H / 2.0))
                .into(),
        );
        return out;
    }
    let spots = logic::fan(center, m.windows.len(), m.screen);
    for (i, (w, at)) in m.windows.iter().zip(spots.iter()).enumerate() {
        let selected = i == m.nav.row;
        let ring = if selected {
            look.accent
        } else if w.3 {
            Color::WHITE
        } else {
            Color::TRANSPARENT
        };
        let tile = image(m.tile(&w.2, TILE as u32))
            .width(TILE)
            .height(TILE)
            .opacity(if w.4 { 0.45_f32 } else { 1.0 });
        let framed = container(tile)
            .padding(3)
            .style(move |_: &Theme| container::Style {
                border: Border {
                    color: ring,
                    width: 2.0,
                    radius: 12.0.into(),
                },
                ..container::Style::default()
            });
        let item = mouse_area(
            button(framed)
                .padding(0)
                .style(|_, _| button::Style::default())
                .on_press(Message::Activate(i)),
        )
        .on_enter(Message::Hover(i))
        .on_right_press(Message::OpenMenu(i));
        out.push(
            pin(item)
                .position(Point::new(at.x - TILE / 2.0 - 5.0, at.y - TILE / 2.0 - 5.0))
                .into(),
        );
    }
    // The highlighted tile's title beside it.
    if let (Some(w), Some(at)) = (m.windows.get(m.nav.row), spots.get(m.nav.row)) {
        let label = one_line(&w.1, 44);
        let label = if w.4 {
            tf("{label} (minimized)", &[("label", &label)])
        } else {
            label
        };
        let width = Switcher::label_width(&label);
        // On the tile's outer side, away from the button: the other tiles
        // are beside it on the arc, never further out.
        let x = if at.x < center.x {
            at.x - TILE / 2.0 - 10.0 - width
        } else {
            at.x + TILE / 2.0 + 10.0
        };
        let x = x.clamp(8.0, m.screen.w - width - 8.0);
        let y = (at.y - LABEL_H / 2.0).clamp(logic::TOP + 8.0, m.screen.h - LABEL_H - 8.0);
        out.push(
            pin(label_view(look, &label))
                .position(Point::new(x, y))
                .into(),
        );
    }
    out
}

pub(super) fn view(m: &Switcher) -> Element<'_, Message> {
    match &m.shape {
        Shape::Closed => button_view(m),
        Shape::Label(label) => {
            let label = container(label_view(m.look, label))
                .height(SURFACE)
                .align_y(Alignment::Center);
            if m.label_on_left() {
                row![label, Space::new().width(8), button_view(m)].into()
            } else {
                row![button_view(m), Space::new().width(8), label].into()
            }
        }
        Shape::Full => full_view(m),
    }
}

pub(super) fn full_view(m: &Switcher) -> Element<'_, Message> {
    let center = m.button_center();
    let half = SURFACE / 2.0;
    // A click anywhere else closes (blueprint: like the other menus).
    let mut layers = stack![mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
    )
    .on_press(Message::Background)];
    if m.measured && m.open {
        match m.style {
            Style::List => {
                let size = m.panel_size();
                let at = logic::panel_origin(center, size, m.screen);
                layers = layers.push(pin(list_panel(m)).position(Point::new(at.x, at.y)));
                if m.nav.level != Level::List && !m.windows.is_empty() {
                    let row_y = at.y + 5.0 + TITLE_H + m.nav.row as f32 * ROW_H;
                    add_menus(
                        m,
                        &mut layers,
                        Pt::new(at.x, row_y),
                        Sz::new(PANEL_W, ROW_H),
                        center,
                    );
                }
            }
            Style::Icons => {
                for item in icons_view(m, center) {
                    layers = layers.push(item);
                }
                if m.nav.level != Level::List && !m.windows.is_empty() {
                    let spots = logic::fan(center, m.windows.len(), m.screen);
                    if let Some(at) = spots.get(m.nav.row) {
                        let row = Pt::new(at.x - TILE / 2.0, at.y - TILE / 2.0);
                        add_menus(m, &mut layers, row, Sz::new(TILE, TILE), center);
                    }
                }
            }
        }
    }
    layers =
        layers.push(pin(button_view(m)).position(Point::new(center.x - half, center.y - half)));
    layers.into()
}

/// The window menu beside its row (away from the button), and the desktops
/// submenu beside the menu.
pub(super) fn add_menus<'a>(
    m: &'a Switcher,
    layers: &mut iced::widget::Stack<'a, Message>,
    row: Pt,
    row_size: Sz,
    button: Pt,
) {
    let prefer_left = button.x > m.screen.w / 2.0;
    let items = m.menu_items().len() as f32;
    let menu = Sz::new(MENU_W, items * MENU_ROW_H + 10.0);
    let at = logic::menu_origin(row, row_size, menu, m.screen, prefer_left);
    let taken = std::mem::replace(layers, stack![]);
    let mut out = taken.push(pin(window_menu(m)).position(Point::new(at.x, at.y)));
    if m.nav.level == Level::Desktops {
        let desks = m.other_desktops().len() as f32;
        let sub = Sz::new(DESK_W, desks * MENU_ROW_H + 10.0);
        let move_row = Pt::new(at.x, at.y + 5.0 + (items - 1.0) * MENU_ROW_H);
        let sub_at = logic::menu_origin(
            move_row,
            Sz::new(MENU_W, MENU_ROW_H),
            sub,
            m.screen,
            prefer_left,
        );
        out = out.push(pin(desktops_menu(m)).position(Point::new(sub_at.x, sub_at.y)));
    }
    *layers = out;
}
