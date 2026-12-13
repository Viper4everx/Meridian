//! The window around the pages: the sidebar and the page area.

use super::*;
use meridian_config::words::t;

pub(super) fn sidebar(a: &App, full: bool) -> El<'_> {
    let look = a.look;
    let mut col = Column::new().spacing(2).push(
        container(
            text_input(t("Search settings"), &a.query)
                .on_input(Message::Query)
                .padding(8)
                .size(14),
        )
        .padding(iced::Padding::from([0, 0]).bottom(8)),
    );
    let shown: Vec<Page> = Page::ALL
        .into_iter()
        .filter(|p| p.matches(&a.query))
        .collect();
    if shown.is_empty() {
        col = col.push(note_text(look, t("No settings match.")));
    }
    for page in shown {
        let chosen = page == a.page && !full;
        let mut items: Vec<El<'_>> = vec![
            image(symbols::handle(
                page.symbol(),
                16,
                meridian_shell::style::rgb(if chosen { look.on_accent } else { look.text_2 }),
            ))
            .width(16)
            .height(16)
            .into(),
            text(page.title()).size(14).into(),
        ];
        if a.rtl {
            items.reverse();
        }
        col = col.push(
            button(
                Row::with_children(items)
                    .spacing(10)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 10])
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: if chosen {
                        Some(Background::Color(look.accent))
                    } else if hover {
                        Some(Background::Color(look.surface_2))
                    } else {
                        None
                    },
                    text_color: if chosen { look.on_accent } else { look.text },
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .on_press(Message::Open(page)),
        );
    }
    let width = if full {
        Length::Fill
    } else {
        Length::Fixed(SIDEBAR_W)
    };
    container(scrollable(col.padding(12)).height(Length::Fill))
        .width(width)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            ..container::Style::default()
        })
        .into()
}

pub(super) fn page_view(a: &App, narrow: bool) -> El<'_> {
    let look = a.look;
    let mut title: Vec<El<'_>> = Vec::new();
    if narrow {
        title.push(small_button(
            look,
            t("\u{2039} All settings"),
            Some(Message::ShowList),
        ));
    }
    title.push(
        text(a.page.title())
            .size(22)
            .font(bold())
            .color(look.text)
            .into(),
    );
    if a.rtl {
        title.reverse();
    }
    let mut col = Column::new().push(
        Row::with_children(title)
            .spacing(12)
            .align_y(Alignment::Center),
    );
    if let Some((n, good)) = &a.note {
        col = col.push(
            container(
                text(n.clone())
                    .size(13)
                    .color(if *good { look.green } else { look.red }),
            )
            .padding(iced::Padding::from([8, 0]).bottom(0)),
        );
    }
    let sections = match a.page {
        Page::Account => account_page(a),
        Page::Network => network_page(a),
        Page::Sound => sound_page(a),
        Page::Display => display_page(a),
        Page::Power => power_page(a),
        Page::DateTime => datetime_page(a),
        Page::Language => language_page(a),
        Page::Keyboard => keyboard_page(a),
        Page::Touchpad => touchpad_page(a),
        Page::Desktops => desktops_page(a),
        Page::Security => security_page(a),
        Page::OnlineAccounts => online_page(a),
        Page::About => about_page(a),
    };
    for s in sections {
        col = col.push(s);
    }
    col = col.push(Space::new().height(24));
    scrollable(
        container(col.max_width(CONTENT_W))
            .center_x(Length::Fill)
            .padding(20),
    )
    .height(Length::Fill)
    .into()
}

/// The line between the side list and the page, in the window outline's
/// colour (your request, as in Nexus).
pub(super) fn divider<'a>(a: &App) -> El<'a> {
    let colour = meridian_shell::style::outline(a.look, a.focused);
    container(Space::new())
        .width(2)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(colour)),
            ..container::Style::default()
        })
        .into()
}
