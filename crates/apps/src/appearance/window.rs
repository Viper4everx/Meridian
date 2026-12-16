//! The window around the sections: the sidebar, the page, and the
//! "Administrator access needed" screen.

use super::*;
use iced::widget::column;
use meridian_config::words::t;

/// What one page shows (D83).
pub(super) fn page_body(a: &App) -> Element<'_, Message> {
    let look = a.look;
    match a.page {
        Page::Theme => {
            let groups: [(&str, &[&str]); 4] = [
                (
                    t("Modern & Clean"),
                    &[
                        "cosmic",
                        "executive_pro",
                        "executive_light",
                        "obsidian_glow",
                        "smoked_bento",
                        "prism_glass",
                        "grid_matte",
                        "nordic_frost",
                        "riced",
                    ],
                ),
                (
                    t("Craft & Warmth"),
                    &["paper", "swiss_ink", "espresso", "strawberry_ribbon"],
                ),
                (
                    t("Tactical & Retro"),
                    &[
                        "industrial",
                        "army_green",
                        "futuristic",
                        "cyberpunk",
                        "crt_terminal",
                        "mecha_cockpit",
                    ],
                ),
                (t("Custom"), &["custom"]),
            ];
            let mut gallery = Column::new().spacing(14);
            for (title, keys) in groups {
                let mut cards = Row::new().spacing(10);
                let mut count = 0;
                for &key in keys {
                    if let Some(&(k, name)) = THEMES.iter().find(|(k, _)| *k == key) {
                        cards = cards.push(theme_card(a, k, name));
                        count += 1;
                    }
                }
                if count > 0 {
                    gallery = gallery.push(
                        column![
                            text(title.to_uppercase())
                                .size(11)
                                .font(bold())
                                .color(look.text_2),
                            cards.wrap(),
                        ]
                        .spacing(8),
                    );
                }
            }
            column![
                card(look, gallery.into()),
                heading(look, t("Window corners")),
                corners_section(a),
            ]
            .into()
        }
        Page::Wallpaper => wallpaper_section(a),
        Page::Colors => {
            let switcher_editing = a
                .editing
                .as_ref()
                .is_some_and(|e| section_of(e.key) == "switcher");
            let mut col = Column::new().push(colors_section(a));
            if a.editing.is_some() && !switcher_editing {
                col = col.push(Space::new().height(10)).push(wheel_editor(a));
            }
            col = col
                .push(heading(look, t("Window switcher")))
                .push(switcher_section(a));
            if switcher_editing {
                col = col.push(Space::new().height(10)).push(wheel_editor(a));
            }
            col.into()
        }
        Page::TopBar => bar_section(a),
        Page::FontAndTransparency => column![
            fonts_section(a),
            heading(look, t("Transparency")),
            transparency_section(a),
            heading(look, t("Blur")),
            blur_section(a),
        ]
        .into(),
        Page::Icons => packs_section(a),
    }
}

/// The side list of pages, like Settings' (D83).
pub(super) fn side_list(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let mut col = Column::new().spacing(2);
    for page in Page::ALL {
        let chosen = page == a.page;
        let mut items: Vec<Element<'_, Message>> = vec![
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
                    let hover =
                        matches!(status, button::Status::Hovered | button::Status::Pressed);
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
                            radius: (look.radius - 4.0).clamp(0.0, 8.0).into(),
                            ..Border::default()
                        },
                        ..button::Style::default()
                    }
                })
                .on_press(Message::Page(page)),
        );
    }
    container(col)
        .width(SIDEBAR_W)
        .height(Length::Fill)
        .padding(12)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            ..container::Style::default()
        })
        .into()
}

pub(super) fn locked_view(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let (title, body, unlock) = match &a.access {
        Access::Hidden => (
            t("Appearance Studio is turned off"),
            t("Your organization has turned appearance changes off on this computer.").to_string(),
            false,
        ),
        Access::Locked(why) => (
            t("Administrator access needed"),
            why.clone().unwrap_or_else(|| {
                t("Your organization requires the administrator password to change the \
                 appearance. Changes are recorded.")
                    .into()
            }),
            true,
        ),
        _ => (t("Checking…"), String::new(), false),
    };
    let mut col = column![
        text(title).size(20).font(bold()).color(look.text),
        text(body).size(14).color(look.text_2),
    ]
    .spacing(10)
    .max_width(460)
    .align_x(Alignment::Center);
    if unlock {
        col = col.push(
            button(text(t("Unlock")).size(14))
                .padding(iced::Padding::from([8, 18]))
                .style(look.primary())
                .on_press(Message::Unlock),
        );
    }
    container(col).center(Length::Fill).into()
}

/// The line between the side list and the page, in the window outline's
/// colour (your request, as in Nexus).
pub(super) fn divider<'a>(a: &App) -> Element<'a, Message> {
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
