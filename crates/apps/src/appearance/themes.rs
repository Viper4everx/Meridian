//! Themes and colours: theme cards and the colour wheel.

use super::*;
use iced::widget::column;
use meridian_config::words::{t, tf};

/// A theme card: a little window in the theme's colours.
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
    let alpha = if key == "custom" {
        1.0
    } else {
        tokens.palette(key).panel_opacity.unwrap_or(1.0).max(0.8) as f32
    };
    let surface = Color {
        a: alpha,
        ..iced(colors.surface)
    };
    let mini = container(column![
        container(Space::new())
            .height(10)
            .width(Length::Fill)
            .style(move |_: &Theme| {
                container::Style {
                    background: Some(Background::Color(iced(colors.title_bar))),
                    ..container::Style::default()
                }
            }),
        container(
            column![
                text("Aa").size(13).font(bold()).color(iced(colors.text)),
                text(t("Text")).size(9).color(iced(colors.text_2)),
                swatch(iced(colors.accent), 30.0, 8.0),
            ]
            .spacing(3)
        )
        .padding(6),
    ])
    .width(112)
    .height(70)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(surface)),
        border: Border {
            color: iced(colors.accent),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..container::Style::default()
    });
    // The wallpaper grey behind, so see-through themes show it.
    let backdrop = container(mini)
        .padding(6)
        .style(|_: &Theme| container::Style {
            background: Some(Background::Color(Color::from_rgb8(0x5A, 0x5E, 0x65))),
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let content = column![backdrop, text(name).size(13).color(look.text)]
        .spacing(6)
        .align_x(Alignment::Center);
    let press = if !a.can_change() || a.managed("theme") {
        None
    } else if key == "custom" {
        Some(Message::Edit("custom_background"))
    } else {
        Some(Message::Theme(key))
    };
    choice(look, content.into(), a.appearance.theme == key, press)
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
    let title = COLOR_KEYS
        .iter()
        .chain(SWITCHER_KEYS.iter())
        .find(|(k, _)| *k == e.key)
        .map(|(_, n)| t(n))
        .unwrap_or(t("Custom theme color"));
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
    card(look, row![wheel, side].spacing(20).into())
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
