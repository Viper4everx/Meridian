//! The big media panel's Equalizer tab (D105, step 4), like your picture:
//! the switch, the preset list and Reset, the preset buttons, ten sliders
//! (32 Hz to 16 kHz) with their values above, the preamp, and Loudness and
//! Stereo Wide. Moving a slider changes the sound when it is let go (mpv
//! starts its filters again each time, which would stutter while
//! dragging).

use iced::widget::{
    button, column, container, pick_list, row, slider, text, toggler, vertical_slider, Space,
};
use iced::{Alignment, Color, Element, Length, Theme};
use meridian_config::words::t;
use meridian_shell::equalizer::{self, Eq as Settings, BANDS, PRESETS, RANGE};

use crate::media_full::Message;
use crate::style::Look;

/// A preset, as the list shows it (in the person's language).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PresetChoice(pub(crate) &'static str);

impl std::fmt::Display for PresetChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(preset_name(self.0))
    }
}

/// The presets' names, marked for translation.
fn preset_name(name: &str) -> &'static str {
    match name {
        "Warm" => t("Warm"),
        "Bass Boost" => t("Bass Boost"),
        "Vocal Clarity" => t("Vocal Clarity"),
        "Podcast" => t("Podcast"),
        "Electronic" => t("Electronic"),
        "Rock" => t("Rock"),
        "Late Night" => t("Late Night"),
        _ => t("Flat"),
    }
}

/// A small rounded button that lights when chosen (presets, Loudness...).
fn chip<'a>(look: Look, label: &str, on: bool, press: Message) -> Element<'a, Message> {
    button(
        text(label.to_string())
            .size(10.5)
            .color(if on { look.text } else { look.text_2 }),
    )
    .padding([2, 8])
    .style(move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(iced::Background::Color(if on {
                Color { a: 0.22, ..look.accent }
            } else {
                Color {
                    a: if hover { 0.10 } else { 0.04 },
                    ..look.text
                }
            })),
            border: iced::Border {
                radius: 12.0.into(),
                color: if on { look.accent } else { look.line },
                width: 1.0,
            },
            ..button::Style::default()
        }
    })
    .on_press(press)
    .into()
}

fn slider_style(look: Look, on: bool) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    let base = crate::sound_panel::slider_style(look);
    move |theme, status| {
        let mut style = base(theme, status);
        if !on {
            // Off: the sliders fade, but can still be set.
            style.rail.backgrounds.0 = iced::Background::Color(Color { a: 0.35, ..look.text_2 });
        }
        style
    }
}

/// The ten band sliders as in your picture: a wide rounded track, filled
/// below the handle, and a flat handle across it.
fn band_style(look: Look, on: bool) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_, status| {
        let ink = if on { look.accent } else { look.text_2 };
        let hover = matches!(status, slider::Status::Hovered | slider::Status::Dragged);
        slider::Style {
            rail: slider::Rail {
                backgrounds: (
                    iced::Background::Color(Color {
                        a: if on { 0.45 } else { 0.25 },
                        ..ink
                    }),
                    iced::Background::Color(Color { a: 0.08, ..look.text }),
                ),
                width: 22.0,
                border: iced::Border {
                    radius: 8.0.into(),
                    ..iced::Border::default()
                },
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Rectangle {
                    width: 8,
                    border_radius: 3.0.into(),
                },
                background: iced::Background::Color(if hover {
                    Color { a: 1.0, ..ink }
                } else {
                    Color { a: 0.9, ..ink }
                }),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
        }
    }
}

/// The Equalizer tab.
pub(crate) fn view<'a>(eq: &'a Settings, look: Look) -> Element<'a, Message> {
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..crate::style::font()
    };
    let mono = iced::Font::MONOSPACE;
    let badge = container(
        text(if eq.on { t("On") } else { t("Off") })
            .size(10)
            .font(mono)
            .color(if eq.on { look.accent } else { look.text_2 }),
    )
    .padding([2, 6])
    .style(move |_: &Theme| container::Style {
        background: Some(iced::Background::Color(Color {
            a: 0.14,
            ..if eq.on { look.accent } else { look.text_2 }
        })),
        border: iced::Border {
            radius: 4.0.into(),
            ..iced::Border::default()
        },
        ..container::Style::default()
    });
    let presets: Vec<PresetChoice> = PRESETS.iter().map(|(n, _)| PresetChoice(n)).collect();
    let chosen = eq.preset().map(PresetChoice);
    let list = pick_list(presets.clone(), chosen, |p: PresetChoice| {
        Message::EqPreset(p.0)
    })
    .placeholder(t("Custom"))
    .text_size(12)
    .padding([4, 10])
    .width(140)
    .style(move |_, _| pick_list::Style {
        text_color: look.text,
        placeholder_color: look.text,
        handle_color: look.text_2,
        background: iced::Background::Color(Color { a: 0.06, ..look.text }),
        border: iced::Border {
            radius: 8.0.into(),
            color: look.line,
            width: 1.0,
        },
    });
    let reset = button(text(t("Reset")).size(12).color(look.text))
        .padding([4, 12])
        .style(move |_, status| button::Style {
            background: Some(iced::Background::Color(Color {
                a: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    0.12
                } else {
                    0.05
                },
                ..look.text
            })),
            border: iced::Border {
                radius: 8.0.into(),
                color: look.line,
                width: 1.0,
            },
            ..button::Style::default()
        })
        .on_press(Message::EqReset);
    let top = row![
        toggler(eq.on).on_toggle(Message::EqOn).size(18),
        text(t("10-Band Equalizer")).size(14).font(bold).color(look.text),
        badge,
        Space::new().width(Length::Fill),
        list,
        reset,
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let chips: Vec<Element<'a, Message>> = PRESETS
        .iter()
        .map(|(name, _)| {
            chip(
                look,
                preset_name(name),
                eq.preset() == Some(name),
                Message::EqPreset(name),
            )
        })
        .collect();

    let bands: Vec<Element<'a, Message>> = BANDS
        .iter()
        .zip(eq.gains)
        .enumerate()
        .map(|(i, (hz, gain))| {
            column![
                text(equalizer::gain_label(gain))
                    .size(10)
                    .font(mono)
                    .color(look.accent),
                vertical_slider(-RANGE..=RANGE, gain, move |g| Message::EqBand(i, g))
                    .step(1.0_f32)
                    .width(22)
                    .height(76)
                    .on_release(Message::EqCommit)
                    .style(band_style(look, eq.on)),
                text(equalizer::band_label(*hz))
                    .size(10)
                    .font(mono)
                    .color(look.text_2),
            ]
            .spacing(4)
            .align_x(Alignment::Center)
            .width(Length::FillPortion(1))
            .into()
        })
        .collect();
    let sliders = container(iced::widget::Row::with_children(bands).align_y(Alignment::Center))
        .padding([8, 6])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(iced::Background::Color(Color { a: 0.03, ..look.text })),
            border: iced::Border {
                radius: 12.0.into(),
                color: look.line,
                width: 1.0,
            },
            ..container::Style::default()
        });

    let preamp = row![
        text(t("Preamp")).size(12).color(look.text_2),
        slider(-RANGE..=RANGE, eq.preamp, Message::EqPreamp)
            .step(0.5_f32)
            .width(140)
            .on_release(Message::EqCommit)
            .style(slider_style(look, eq.on)),
        text(format!("{:+.1} dB", eq.preamp).replace("+0.0", "0.0"))
            .size(11)
            .font(mono)
            .color(look.text),
        Space::new().width(Length::Fill),
        chip(look, t("Loudness"), eq.loudness, Message::EqLoudness),
        chip(look, t("Stereo Wide"), eq.wide, Message::EqWide),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    container(
        column![
            top,
            iced::widget::Row::with_children(chips).spacing(4).wrap(),
            sliders,
            preamp,
        ]
        .spacing(8),
    )
    .padding([10, 16])
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
