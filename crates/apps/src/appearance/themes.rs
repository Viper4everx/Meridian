//! Themes and colours: theme cards and the colour wheel.

use super::*;
use iced::widget::column;
use meridian_config::words::{t, tf};

/// A theme card: a miniature desktop scene in the theme's real colours and
/// corner style (top bar + pill, mini window with sidebar, text, and button).
pub(super) fn theme_card<'a>(a: &App, key: &'static str, name: &'static str) -> Element<'a, Message> {
    let look = a.look;
    let tokens = meridian_config::Tokens::installed_or_built_in();
    let colors = if key == "custom" {
        let bg = appearance::color_setting(Some(&a.value("custom_background")))
            .unwrap_or(tokens.dark.surface);
        appearance::custom_colors(&tokens, bg)
    } else {
        appearance::resolve(&tokens, |k| (k == "theme").then(|| key.to_string())).colors
    };
    let (alpha, mini_r) = if key == "custom" {
        (1.0_f32, 6.0_f32)
    } else {
        let pal = tokens.palette(key);
        (
            pal.panel_opacity.unwrap_or(1.0).max(0.84) as f32,
            pal.style.radius.unwrap_or(8).min(8) as f32,
        )
    };
    let surface = Color {
        a: alpha,
        ..iced(colors.surface)
    };
    let sidebar_bg = iced(colors.surface_2);
    let accent = iced(colors.accent);
    let bar_bg = iced(colors.title_bar);
    let ink = iced(colors.text);
    let muted = Color { a: 0.25, ..ink };
    let border_col = Color { a: 0.50, ..accent };
    let pill_r = if mini_r <= 1.0 { 0.0 } else { 4.0 };

    // Mini top bar with centered accent pill dot.
    let mini_bar = container(
        container(Space::new().width(22).height(4)).style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color { a: 0.85, ..accent })),
            border: Border {
                radius: pill_r.into(),
                ..Border::default()
            },
            ..container::Style::default()
        }),
    )
    .center_x(Length::Fill)
    .center_y(11)
    .width(Length::Fill)
    .height(11)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(bar_bg)),
        border: Border {
            radius: pill_r.into(),
            ..Border::default()
        },
        ..container::Style::default()
    });

    // Mini window with sidebar stub + content area ("Aa" + accent button).
    let mini_side = container(
        column![
            container(Space::new().width(Length::Fill).height(4)).style(move |_: &Theme| {
                container::Style {
                    background: Some(Background::Color(Color { a: 0.85, ..accent })),
                    border: Border {
                        radius: (mini_r * 0.25).into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                }
            }),
            container(Space::new().width(24).height(3)).style(move |_: &Theme| {
                container::Style {
                    background: Some(Background::Color(muted)),
                    ..container::Style::default()
                }
            }),
            container(Space::new().width(18).height(3)).style(move |_: &Theme| {
                container::Style {
                    background: Some(Background::Color(muted)),
                    ..container::Style::default()
                }
            }),
        ]
        .spacing(4),
    )
    .width(42)
    .height(Length::Fill)
    .padding(6)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(sidebar_bg)),
        ..container::Style::default()
    });

    let mini_main = container(
        column![
            text("Aa").size(14).font(bold()).color(ink),
            Space::new().height(Length::Fill),
            row![
                Space::new().width(Length::Fill),
                container(Space::new().width(26).height(7)).style(move |_: &Theme| {
                    container::Style {
                        background: Some(Background::Color(accent)),
                        border: Border {
                            radius: pill_r.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }
                }),
            ],
        ]
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(6);

    let mini_win = container(row![mini_side, mini_main])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(surface)),
            border: Border {
                color: border_col,
                width: 1.0,
                radius: mini_r.into(),
            },
            ..container::Style::default()
        });

    // Subtle tinted backdrop from the theme's own palette.
    let backdrop = container(column![mini_bar, mini_win].spacing(5))
        .width(138)
        .height(82)
        .padding(6)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color {
                r: (colors.title_bar.r as f32 / 255.0) * 0.85,
                g: (colors.title_bar.g as f32 / 255.0) * 0.85,
                b: (colors.title_bar.b as f32 / 255.0) * 0.85,
                a: 1.0,
            })),
            border: Border {
                color: Color {
                    a: 0.14,
                    ..ink
                },
                width: 1.0,
                radius: (mini_r + 2.0).min(8.0).into(),
            },
            ..container::Style::default()
        });

    let chosen = a.appearance.theme == key;
    let mut label_row = row![
        text(name).size(12).font(if chosen { bold() } else { Font::DEFAULT }).color(look.text),
        Space::new().width(Length::Fill),
    ]
    .align_y(Alignment::Center)
    .width(138);
    if chosen {
        label_row = label_row.push(
            container(Space::new().width(7).height(7)).style(move |_: &Theme| container::Style {
                background: Some(Background::Color(look.accent)),
                border: Border {
                    radius: 4.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }),
        );
    }

    let content = column![backdrop, label_row].spacing(6);
    let press = if !a.can_change() || a.managed("theme") {
        None
    } else if key == "custom" {
        Some(Message::Edit("custom_background"))
    } else {
        Some(Message::Theme(key))
    };
    choice(look, content.into(), chosen, press)
}

pub(super) fn wheel_editor(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let Some(e) = a.editing.as_ref() else {
        return Space::new().into();
    };
    let (x, y) = wheel_spot(e.h, e.s, WHEEL_PX as f32);
    let marker = container(Space::new())
        .width(12)
        .height(12)
        .style(|_: &Theme| container::Style {
            border: Border {
                color: Color::WHITE,
                width: 2.0,
                radius: 6.0.into(),
            },
            ..container::Style::default()
        });
    let wheel = mouse_area(iced::widget::stack![
        image(e.wheel.clone())
            .width(WHEEL_PX as f32)
            .height(WHEEL_PX as f32),
        iced::widget::pin(marker).position(Point::new(x - 6.0, y - 6.0)),
    ])
    .on_move(Message::WheelAt)
    .on_press(Message::WheelDown)
    .on_release(Message::WheelUp)
    .on_exit(Message::WheelUp)
    .interaction(iced::mouse::Interaction::Crosshair);
    let (r, g, b) = e.rgb();
    let title = if e.key == "island_outline_color" {
        t("Glowing outline color")
    } else {
        COLOR_KEYS
            .iter()
            .chain(SWITCHER_KEYS.iter())
            .find(|(k, _)| *k == e.key)
            .map(|(_, n)| t(n))
            .unwrap_or(t("Custom theme color"))
    };
    let readable = if e.key == "text_color" {
        let surface = a.appearance.colors.surface;
        let ratio = meridian_config::Color::new(r, g, b).contrast(surface);
        (ratio < 4.5).then(|| {
            tf(
                "Hard to read on this theme (contrast {ratio}:1)",
                &[("ratio", &format!("{ratio:.1}"))],
            )
        })
    } else {
        None
    };
    let mut side = column![
        text(title).size(14).font(bold()).color(look.text),
        text(t("Click or drag on the wheel to choose; the slider sets the brightness."))
            .size(12)
            .color(look.text_2),
        swatch(Color::from_rgb8(r, g, b), 120.0, 36.0),
        row![
            text(t("Brightness")).size(12).color(look.text_2),
            slider(0.05..=1.0, e.v, Message::Brightness)
                .step(0.01_f32)
                .width(160),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text_input("#8F86FF", &e.hex)
            .on_input(Message::Hex)
            .width(120)
            .size(13),
    ]
    .spacing(10);
    if let Some(w) = readable {
        side = side.push(text(w).size(12).color(look.amber));
    }
    side = side.push(
        row![
            button(text(t("Use this color")).size(13))
                .padding(iced::Padding::from([6, 12]))
                .style(look.primary())
                .on_press(Message::UseColor),
            small_button(look, t("Cancel"), Some(Message::CancelEdit)),
        ]
        .spacing(8),
    );
    const PASTEL_PALETTE: [&str; 8] = [
        "#FDA4AF", "#FDBA74", "#FDE68A", "#A7F3D0", "#7DD3FC", "#A5B4FC", "#D8B4FE", "#F9A8D4",
    ];
    const NEON_PALETTE: [&str; 8] = [
        "#FF2A85", "#E879F9", "#00F0FF", "#38BDF8", "#39FF14", "#33FF66", "#FCEE09", "#FF5C00",
    ];
    let palette_row = |label: &'static str, hexes: [&'static str; 8]| -> Element<'_, Message> {
        let mut swatches = Row::new().spacing(6).align_y(Alignment::Center);
        for hex in hexes {
            let selected = e.hex.eq_ignore_ascii_case(hex);
            let rgb = parse_hex(hex).unwrap_or((128, 128, 128));
            let fill = Color::from_rgb8(rgb.0, rgb.1, rgb.2);
            swatches = swatches.push(
                button(Space::new().width(24).height(24))
                    .padding(0)
                    .style(move |_, status| {
                        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                        button::Style {
                            background: Some(Background::Color(fill)),
                            border: Border {
                                radius: 6.0.into(),
                                color: if selected {
                                    look.accent
                                } else if hover {
                                    look.text
                                } else {
                                    look.line
                                },
                                width: if selected { 2.0 } else { 1.0 },
                            },
                            ..button::Style::default()
                        }
                    })
                    .on_press(Message::Hex(hex.to_string())),
            );
        }
        row![
            text(t(label)).size(12).color(look.text_2).width(64),
            swatches.wrap(),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    };

    card(
        look,
        column![
            row![wheel, side].spacing(20),
            palette_row("Pastel", PASTEL_PALETTE),
            palette_row("Neon", NEON_PALETTE),
        ]
        .spacing(12)
        .into(),
    )
}

pub(super) fn colors_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let mut col = Column::new().spacing(10);
    for (key, label) in COLOR_KEYS {
        let raw = a.value(key);
        let auto = raw == "auto" || raw.is_empty();
        let current = match key {
            "accent" => a.appearance.colors.accent,
            "title_bar" => a.appearance.colors.title_bar,
            "window_highlight" => a.appearance.colors.highlight,
            _ => a.appearance.colors.text,
        };
        let managed = a.managed(key);
        let state = if managed {
            t("Managed").to_string()
        } else if auto {
            t("Automatic").to_string()
        } else {
            current.hex()
        };
        let can = a.can_change() && !managed;
        let mut parts: Vec<Element<'_, Message>> = vec![
            text(t(label))
                .size(14)
                .color(look.text)
                .width(Length::Fill)
                .into(),
            text(state).size(12).color(look.text_2).into(),
            button(swatch(iced(current), 44.0, 22.0))
                .padding(0)
                .style(|_, _| button::Style::default())
                .on_press_maybe(can.then_some(Message::Edit(key)))
                .into(),
            small_button(
                look,
                t("Reset"),
                (can && !auto).then_some(Message::Reset(key)),
            ),
        ];
        if a.rtl {
            parts.reverse();
        }
        col = col.push(
            Row::with_children(parts)
                .spacing(12)
                .align_y(Alignment::Center),
        );
    }
    if appearance::text_contrast(&a.appearance.colors) < 4.5 {
        col = col.push(
            text(t("The text color is hard to read on this theme."))
                .size(12)
                .color(look.amber),
        );
    }
    card(look, col.into())
}

/// Choosing a card makes it the theme all day: an earlier Light, Dark or
/// Auto choice (D42, no longer shown, your request) is set back to plain.
pub(super) fn manual_mode(a: &App) -> Option<Task<Message>> {
    let mode = a.value("mode");
    (!a.managed("mode") && !mode.is_empty() && mode != "manual")
        .then(|| save("mode", "manual".into()))
}
