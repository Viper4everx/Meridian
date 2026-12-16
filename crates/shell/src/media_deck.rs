//! The Media Player's bottom transport deck, output switcher, Up Next
//! queue, and small chip/heart/indicator helpers (split out of
//! `media_full.rs` to keep each file focused and easy to read).

use iced::widget::{
    button, column, container, image, pick_list, row, slider, text, Space,
};
use iced::{Alignment, Color, Element, Length, Theme};
use meridian_config::words::{t, tf};
use meridian_shell::mpris::{self, Repeat, Status, Track};
use meridian_shell::player;

use crate::media_full::{bold, icon_button, semibold, Full, Message, DECK_H, SMALL};
use crate::style::Look;
use crate::symbols::{self, Symbol};

/// A sound device in the list: its name (shortened) and PipeWire's id.
#[derive(Debug, Clone, PartialEq)]
struct OutputChoice {
    id: u32,
    name: String,
}

impl std::fmt::Display for OutputChoice {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.name)
    }
}

/// Bottom left (as in your pictures): headphones and the name of where
/// the sound comes out now; a click lists the others to switch to.
fn output_button(f: &Full) -> Element<'_, Message> {
    let look = f.look;
    let choices: Vec<OutputChoice> = f
        .outputs
        .outputs
        .iter()
        .map(|d| OutputChoice {
            id: d.id,
            name: shorten(&d.name, 22),
        })
        .collect();
    if choices.is_empty() {
        return Space::new().into();
    }
    let chosen = f.outputs.default_output().map(|d| OutputChoice {
        id: d.id,
        name: shorten(&d.name, 22),
    });
    let list = pick_list(choices, chosen, |c: OutputChoice| Message::UseOutput(c.id))
        .on_open(Message::OutputsOpened)
        .text_size(12)
        .padding([4, 6])
        .width(118)
        .style(move |_, _| pick_list::Style {
            text_color: look.text,
            placeholder_color: look.text_2,
            handle_color: Color::TRANSPARENT,
            background: iced::Background::Color(Color::TRANSPARENT),
            border: iced::Border::default(),
        })
        // The list of devices in the theme's colours.
        .menu_style(move |_| iced::overlay::menu::Style {
            background: iced::Background::Color(look.surface),
            border: iced::Border {
                radius: 8.0.into(),
                color: look.line,
                width: 1.0,
            },
            text_color: look.text,
            selected_text_color: look.text,
            selected_background: iced::Background::Color(Color { a: 0.22, ..look.accent }),
            shadow: iced::Shadow::default(),
        });
    container(
        row![
            image(symbols::handle(
                Symbol::Headphones,
                16,
                crate::style::rgb(look.accent),
            ))
            .width(16)
            .height(16),
            list,
        ]
        .spacing(2)
        .align_y(Alignment::Center),
    )
    .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 0.0, left: 10.0 })
    .style(move |_: &Theme| container::Style {
        background: Some(iced::Background::Color(Color { a: 0.05, ..look.text })),
        border: iced::Border {
            radius: 8.0.into(),
            color: look.line,
            width: 1.0,
        },
        ..container::Style::default()
    })
    .into()
}

/// Words cut to `most` letters with "…" (instead of being cut off mid-
/// letter at the edge).
fn shorten(words: &str, most: usize) -> String {
    if words.chars().count() <= most {
        return words.to_string();
    }
    let short: String = words.chars().take(most - 1).collect();
    format!("{}…", short.trim_end())
}

/// Three little bars before "PLAYING" (still while paused).
pub(crate) fn small_bars<'a>(ink: Color, playing: bool) -> Element<'a, Message> {
    let bar = move |h: f32| -> Element<'a, Message> {
        container(Space::new().width(2.5).height(h))
            .style(move |_: &Theme| container::Style {
                background: Some(iced::Background::Color(Color {
                    a: if playing { 1.0 } else { 0.5 },
                    ..ink
                })),
                border: iced::Border {
                    radius: 1.0.into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            })
            .into()
    };
    row![bar(6.0), bar(10.0), bar(8.0), bar(4.0)]
        .spacing(1.5)
        .align_y(Alignment::End)
        .height(10)
        .into()
}

/// A rounded chip with a symbol and a word (like "Equalizer").
pub(crate) fn chip<'a>(
    look: Look,
    symbol: Symbol,
    word: &str,
    press: Message,
) -> Element<'a, Message> {
    button(
        row![
            image(symbols::handle(symbol, 14, crate::style::rgb(look.text_2)))
                .width(14)
                .height(14),
            text(word.to_string()).size(11.5).color(look.text_2),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([4, 10])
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
            radius: 14.0.into(),
            color: look.line,
            width: 1.0,
        },
        ..button::Style::default()
    })
    .on_press(press)
    .into()
}

/// The heart: "Saved" (filled) or "Save".
pub(crate) fn heart<'a>(look: Look, saved: bool) -> Element<'a, Message> {
    let ink = if saved { look.accent } else { look.text_2 };
    button(
        row![
            image(symbols::handle(
                if saved {
                    Symbol::HeartFilled
                } else {
                    Symbol::Heart
                },
                14,
                crate::style::rgb(ink),
            ))
            .width(14)
            .height(14),
            text(if saved { t("Saved") } else { t("Save") })
                .size(11.5)
                .color(if saved { look.text } else { look.text_2 }),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([4, 10])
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
            radius: 14.0.into(),
            color: look.line,
            width: 1.0,
        },
        ..button::Style::default()
    })
    .on_press(Message::ToggleSaved)
    .into()
}

/// The songs coming up.
pub(crate) fn up_next(f: &Full) -> Element<'_, Message> {
    let look = f.look;
    let count = f.songs.len();
    let how_many = if count == 1 {
        t("1 track").to_string()
    } else {
        tf("{count} tracks", &[("count", &count)])
    };
    let heading = row![
        text(t("Up Next").to_uppercase())
            .size(11)
            .font(bold())
            .color(look.text_2),
        Space::new().width(Length::Fill),
        text(how_many).size(11).color(look.text_2),
    ]
    .align_y(Alignment::Center);
    let items: Vec<Element<'_, Message>> = f
        .songs
        .iter()
        .enumerate()
        .map(|(i, song)| {
            let current = f.current == Some(i);
            let pic: Element<'_, Message> = match f.small.get(&song.path) {
                Some(h) => image(h.clone()).width(SMALL).height(SMALL).into(),
                None => container(
                    image(symbols::handle(
                        Symbol::Music,
                        16,
                        crate::style::rgb(look.text_2),
                    ))
                    .width(16)
                    .height(16),
                )
                .center(SMALL)
                .style(move |_: &Theme| container::Style {
                    background: Some(iced::Background::Color(Color {
                        a: 0.10,
                        ..look.text
                    })),
                    border: iced::Border {
                        radius: 8.0.into(),
                        ..iced::Border::default()
                    },
                    ..container::Style::default()
                })
                .into(),
            };
            let words = column![
                text(shorten(&song.title, 13))
                    .size(12.5)
                    .font(semibold())
                    .color(if current { look.accent } else { look.text })
                    .wrapping(iced::widget::text::Wrapping::None),
                text(shorten(&song.artist, 15))
                    .size(11)
                    .color(look.text_2)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(1)
            .width(Length::Fill)
            .clip(true);
            let length = text(if song.length > 0 {
                mpris::time_text(song.length)
            } else {
                String::new()
            })
            .size(10.5)
            .font(iced::Font::MONOSPACE)
            .color(look.text_2);
            button(
                row![pic, words, length]
                    .spacing(10)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(6)
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: (current || hover).then_some(iced::Background::Color(Color {
                        a: if current { 0.14 } else { 0.08 },
                        ..look.text
                    })),
                    border: iced::Border {
                        radius: 10.0.into(),
                        ..iced::Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .on_press(Message::PlaySong(i))
            .into()
        })
        .collect();
    container(
        column![
            heading,
            meridian_shell::style::scroll(
                look,
                iced::widget::Column::with_children(items).spacing(2),
            )
            .height(Length::Fill)
        ]
        .spacing(8),
    )
    .padding([14, 10])
    .width(210)
    .height(Length::Fill)
    .into()
}

/// The controls along the bottom.
pub(crate) fn deck<'a>(f: &'a Full, track: &'a Track) -> Element<'a, Message> {
    let look = f.look;
    let playing = track.status == Status::Playing;
    let main = button(
        container(
            image(symbols::handle(
                if playing { Symbol::Pause } else { Symbol::Play },
                18,
                crate::style::rgb(look.on_accent),
            ))
            .width(18)
            .height(18),
        )
        .center(Length::Fill),
    )
    .width(40)
    .height(40)
    .padding(0)
    .style(move |_, status| button::Style {
        background: Some(iced::Background::Color(Color {
            a: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                0.85
            } else {
                1.0
            },
            ..look.accent
        })),
        border: iced::Border {
            radius: 20.0.into(),
            ..iced::Border::default()
        },
        ..button::Style::default()
    })
    .on_press(Message::PlayPause);
    let middle = row![
        icon_button(
            look,
            Symbol::Shuffle,
            30.0,
            16,
            if player::is_ours(&track.player) {
                f.shuffled
            } else {
                track.shuffle
            },
            Message::Shuffle
        ),
        icon_button(look, Symbol::Previous, 30.0, 16, false, Message::Previous),
        main,
        icon_button(look, Symbol::Next, 30.0, 16, false, Message::Next),
        icon_button(
            look,
            if track.repeat == Repeat::One {
                Symbol::RepeatOne
            } else {
                Symbol::Repeat
            },
            30.0,
            16,
            track.repeat != Repeat::Off,
            Message::Repeat,
        ),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let level = (track.volume * 3.0).ceil().clamp(0.0, 3.0) as u8;
    let speaker = image(symbols::handle(
        if track.volume <= 0.0 {
            Symbol::SpeakerMuted
        } else {
            Symbol::Speaker(level)
        },
        16,
        crate::style::rgb(look.text_2),
    ))
    .width(16)
    .height(16);
    let percent = (track.volume * 100.0).round() as u32;
    let volume = row![
        speaker,
        slider(0.0_f32..=1.0, track.volume as f32, Message::Volume)
            .step(0.01_f32)
            .width(90)
            .style(crate::sound_panel::slider_style(look)),
        text(format!("{percent}%"))
            .size(11)
            .font(iced::Font::MONOSPACE)
            .color(look.text_2)
            .width(34),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    container(
        row![
            container(output_button(f)).width(Length::FillPortion(1)),
            middle,
            container(volume)
                .width(Length::FillPortion(1))
                .align_x(iced::alignment::Horizontal::Right),
        ]
        .align_y(Alignment::Center),
    )
    .height(DECK_H)
    .padding([0, 18])
    .align_y(Alignment::Center)
    .into()
}
