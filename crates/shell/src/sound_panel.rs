//! The sound part of the status panel (blueprint 4.10, Milestone 9 part 2;
//! one panel since D84): volume slider, mute, output devices, microphone
//! level meter, microphone mute, input devices. Through PipeWire's own
//! `wpctl`, and `pw-record` for the meter.

use std::time::Duration;

use iced::widget::{button, container, image, row, slider, text, Column, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use tokio::io::AsyncReadExt;

use crate::panel;
use crate::status::sound::{self, Device, Devices};
use crate::style::Look;
use crate::symbols::{self, Symbol};
use meridian_config::words::t;

pub(crate) struct Sound {
    look: Look,
    devices: Devices,
    /// The slider's value while it is being dragged (wpctl lags behind).
    out_volume: Option<f32>,
    in_volume: Option<f32>,
    /// The microphone's current level, 0.0 to 1.0.
    level: f32,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Loaded(Devices),
    Refresh,
    OutVolume(f32),
    InVolume(f32),
    Released,
    MuteOut,
    MuteIn,
    UseOutput(u32),
    UseInput(u32),
    Level(f32),
}

/// The sound part, and the task that reads the devices.
pub(crate) fn new(look: Look) -> (Sound, Task<Message>) {
    (
        Sound {
            look,
            devices: Devices::default(),
            out_volume: None,
            in_volume: None,
            level: 0.0,
        },
        Task::perform(sound::devices(), Message::Loaded),
    )
}

fn wpctl(args: &[&str]) -> Task<Message> {
    let args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    Task::perform(sound::wpctl(args), |()| Message::Refresh)
}

pub(crate) fn update(s: &mut Sound, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(d) => s.devices = d,
        Message::Refresh => return Task::perform(sound::devices(), Message::Loaded),
        Message::OutVolume(v) => {
            let old = s.out_volume.replace(v);
            if let Some(o) = s.devices.default_output() {
                // Change the sound at once while dragging, a little at a time.
                if old.is_none_or(|old| (old - v).abs() >= 0.02) {
                    let id = o.id.to_string();
                    return wpctl(&["set-volume", &id, &format!("{v:.2}")]);
                }
            }
        }
        Message::InVolume(v) => {
            let old = s.in_volume.replace(v);
            if let Some(i) = s.devices.default_input() {
                if old.is_none_or(|old| (old - v).abs() >= 0.02) {
                    let id = i.id.to_string();
                    return wpctl(&["set-volume", &id, &format!("{v:.2}")]);
                }
            }
        }
        Message::Released => {
            let mut tasks = Vec::new();
            if let (Some(v), Some(o)) = (s.out_volume.take(), s.devices.default_output()) {
                tasks.push(wpctl(&[
                    "set-volume",
                    &o.id.to_string(),
                    &format!("{v:.2}"),
                ]));
            }
            if let (Some(v), Some(i)) = (s.in_volume.take(), s.devices.default_input()) {
                tasks.push(wpctl(&[
                    "set-volume",
                    &i.id.to_string(),
                    &format!("{v:.2}"),
                ]));
            }
            return Task::batch(tasks);
        }
        Message::MuteOut => {
            if let Some(o) = s.devices.default_output() {
                return wpctl(&["set-mute", &o.id.to_string(), "toggle"]);
            }
        }
        Message::MuteIn => {
            if let Some(i) = s.devices.default_input() {
                return wpctl(&["set-mute", &i.id.to_string(), "toggle"]);
            }
        }
        Message::UseOutput(id) | Message::UseInput(id) => {
            return wpctl(&["set-default", &id.to_string()]);
        }
        Message::Level(l) => s.level = l,
    }
    Task::none()
}

/// Sliders in Meridian's colours: the filled part in the accent colour.
pub(crate) fn slider_style(look: Look) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_, status| slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(look.accent),
                Background::Color(look.surface_3),
            ),
            width: 4.0,
            border: Border {
                radius: 2.0.into(),
                ..Border::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle {
                radius: if status == slider::Status::Dragged {
                    8.0
                } else {
                    7.0
                },
            },
            background: Background::Color(Color::WHITE),
            border_width: 2.0,
            border_color: look.accent,
        },
    }
}

fn icon_button<'a>(look: Look, symbol: Symbol, on: bool, press: Message) -> Element<'a, Message> {
    button(
        image(symbols::handle(symbol, 20, crate::style::rgb(look.text)))
            .width(20)
            .height(20),
    )
    .padding(6)
    .style(move |_, status| button::Style {
        background: Some(Background::Color(if on {
            Color {
                a: 0.28,
                ..look.accent
            }
        } else if status == button::Status::Hovered {
            look.surface_3
        } else {
            look.surface_2
        })),
        border: Border {
            radius: (look.radius - 4.0).clamp(0.0, 8.0).into(),
            ..Border::default()
        },
        ..button::Style::default()
    })
    .on_press(press)
    .into()
}

fn device_row<'a>(look: Look, d: &Device, press: Message) -> Element<'a, Message> {
    let on = d.default;
    let bar = container(Space::new())
        .width(2)
        .height(16)
        .style(move |_: &Theme| container::Style {
            background: on.then_some(Background::Color(look.accent)),
            ..container::Style::default()
        });
    button(
        row![bar, text(d.name.clone()).size(13)]
            .spacing(10)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(iced::Padding::from([7, 6]))
    .style(move |_, status| button::Style {
        background: (on || status == button::Status::Hovered).then_some(Background::Color(Color {
            a: 0.08,
            ..look.ink
        })),
        text_color: if on { look.text } else { look.text_2 },
        border: Border {
            radius: (look.radius - 4.0).clamp(0.0, 5.0).into(),
            ..Border::default()
        },
        ..button::Style::default()
    })
    .on_press(press)
    .into()
}

/// The microphone's level meter: a bar that fills with the sound.
fn meter<'a>(look: Look, level: f32, muted: bool) -> Element<'a, Message> {
    let fill = if muted { 0.0 } else { level.clamp(0.0, 1.0) };
    let filled = (fill * 1000.0).round() as u16;
    let lit = container(Space::new())
        .width(Length::FillPortion(filled.max(1)))
        .height(6)
        .style(move |_: &Theme| container::Style {
            background: (fill > 0.0).then_some(Background::Color(look.accent)),
            border: Border {
                radius: if look.radius <= 1.0 { 0.0 } else { 3.0 }.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let rest = container(Space::new())
        .width(Length::FillPortion((1000 - filled).max(1)))
        .height(6);
    container(row![lit, rest])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface_3)),
            border: Border {
                radius: if look.radius <= 1.0 { 0.0 } else { 3.0 }.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// The volume row: mute, the slider and the percentage.
pub(crate) fn volume_row(s: &Sound) -> Element<'_, Message> {
    let look = s.look;
    match s.devices.default_output() {
        Some(o) => {
            let v = s.out_volume.unwrap_or(o.volume);
            let level = if v <= 0.0 {
                0
            } else if v < 0.34 {
                1
            } else if v < 0.67 {
                2
            } else {
                3
            };
            let symbol = if o.muted {
                Symbol::SpeakerMuted
            } else {
                Symbol::Speaker(level)
            };
            row![
                icon_button(look, symbol, o.muted, Message::MuteOut),
                slider(0.0..=1.0, v.min(1.0), Message::OutVolume)
                    .step(0.01_f32)
                    .on_release(Message::Released)
                    .style(slider_style(look)),
                container(text(sound::percent(v)).size(12).color(look.text_2)).width(40)
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
        }
        None => text(t("No sound output")).size(13).color(look.text_2).into(),
    }
}

/// The microphone row: mute, the slider (with the level meter on the
/// Sound page) and the percentage. `None` without a microphone.
pub(crate) fn mic_row(s: &Sound, with_meter: bool) -> Option<Element<'_, Message>> {
    let look = s.look;
    let i = s.devices.default_input()?;
    let v = s.in_volume.unwrap_or(i.volume);
    let symbol = if i.muted {
        Symbol::MicMuted
    } else {
        Symbol::Mic
    };
    let mut middle = Column::new().spacing(6).push(
        slider(0.0..=1.0, v.min(1.0), Message::InVolume)
            .step(0.01_f32)
            .on_release(Message::Released)
            .style(slider_style(look)),
    );
    if with_meter {
        middle = middle.push(meter(look, s.level, i.muted));
    }
    Some(
        row![
            icon_button(look, symbol, i.muted, Message::MuteIn),
            middle,
            container(text(sound::percent(v)).size(12).color(look.text_2)).width(40)
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into(),
    )
}

/// The Sound page: the volume, the outputs, the microphone with its level
/// meter, and the inputs.
pub(crate) fn details(s: &Sound) -> Element<'_, Message> {
    let look = s.look;
    let mut col = Column::new().spacing(10).push(volume_row(s));
    if !s.devices.outputs.is_empty() {
        col = col.push(panel::heading(look, t("Output")));
        let mut list = Column::new().spacing(2);
        for d in &s.devices.outputs {
            list = list.push(device_row(look, d, Message::UseOutput(d.id)));
        }
        col = col.push(list);
    }
    col = col.push(container(Space::new()).height(1).width(Length::Fill).style(
        move |_: &Theme| container::Style {
            background: Some(Background::Color(look.line)),
            ..container::Style::default()
        },
    ));
    match mic_row(s, true) {
        Some(mic) => {
            col = col.push(mic).push(panel::heading(look, t("Input")));
            let mut list = Column::new().spacing(2);
            for d in &s.devices.inputs {
                list = list.push(device_row(look, d, Message::UseInput(d.id)));
            }
            col = col.push(list);
        }
        None => col = col.push(text(t("No microphone")).size(13).color(look.text_2)),
    }
    col.into()
}

/// The microphone's level, ten times a second, from `pw-record` (16-bit, one
/// channel, 16 kHz) on the default input. Nothing is kept or sent anywhere.
fn mic_levels() -> impl futures_util::Stream<Item = Message> {
    iced::stream::channel(16, async |mut out| {
        let child = tokio::process::Command::new("pw-record")
            .args([
                "--raw",
                "--format",
                "s16",
                "--rate",
                "16000",
                "--channels",
                "1",
                "-",
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn();
        let Ok(mut child) = child else {
            return;
        };
        let Some(mut stdout) = child.stdout.take() else {
            return;
        };
        // 100 ms of sound: 1600 samples of 2 bytes.
        let mut buf = vec![0u8; 3200];
        let mut smooth = 0.0_f32;
        loop {
            match stdout.read_exact(&mut buf).await {
                Ok(_) => {
                    let p = sound::peak(&buf);
                    // Rise fast, fall gently, so the meter is easy to read.
                    smooth = if p > smooth {
                        p
                    } else {
                        smooth * 0.7 + p * 0.3
                    };
                    let _ = out.try_send(Message::Level(smooth));
                }
                Err(_) => return,
            }
        }
    })
}

fn sound_news() -> impl futures_util::Stream<Item = ()> {
    meridian_shell::watch::sound(Duration::from_secs(30))
}

/// Devices plugged in or changed elsewhere; the microphone's level only
/// while the Sound page shows the meter.
pub(crate) fn subscription(meter: bool) -> Subscription<Message> {
    // When the sound service reports a change (D100).
    let refresh = Subscription::run(sound_news).map(|()| Message::Refresh);
    if meter {
        Subscription::batch([refresh, Subscription::run(mic_levels)])
    } else {
        refresh
    }
}
