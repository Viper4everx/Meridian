//! The Sound panel (blueprint 4.10, Milestone 9 part 2): volume slider,
//! mute, output devices, microphone level meter, microphone mute, input
//! devices. Through PipeWire's own `wpctl`, and `pw-record` for the meter.

use std::time::Duration;

use iced::widget::{button, column, container, image, row, slider, text, Column, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::to_layer_message;
use tokio::io::AsyncReadExt;

use crate::panel;
use crate::status::sound::{self, Device, Devices};
use crate::style::Look;
use crate::symbols::{self, Symbol};

const W: f32 = 340.0;

struct Sound {
    look: Look,
    click_x: f32,
    screen_w: f32,
    devices: Devices,
    /// The slider's value while it is being dragged (wpctl lags behind).
    out_volume: Option<f32>,
    in_volume: Option<f32>,
    /// The microphone's current level, 0.0 to 1.0.
    level: f32,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Loaded(Devices),
    Refresh,
    Resized(iced::Size),
    OutVolume(f32),
    InVolume(f32),
    Released,
    MuteOut,
    MuteIn,
    UseOutput(u32),
    UseInput(u32),
    Level(f32),
    Close,
    Nothing,
}

fn wpctl(args: &[&str]) -> Task<Message> {
    let args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    Task::perform(sound::wpctl(args), |()| Message::Refresh)
}

fn update(s: &mut Sound, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(d) => s.devices = d,
        Message::Refresh => return Task::perform(sound::devices(), Message::Loaded),
        Message::Resized(size) if size.width > 100.0 => s.screen_w = size.width,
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
        Message::Close => return iced::exit(),
        _ => {}
    }
    Task::none()
}

/// Sliders in Meridian's colours: the filled part in the accent colour.
fn slider_style(look: Look) -> impl Fn(&Theme, slider::Status) -> slider::Style {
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
            background: Background::Color(look.white),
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
            radius: 8.0.into(),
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
            radius: 5.0.into(),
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
                radius: 3.0.into(),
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
                radius: 3.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn view(s: &Sound) -> Element<'_, Message> {
    let look = s.look;
    let mut col = Column::new().spacing(10);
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
            col = col.push(
                row![
                    icon_button(look, symbol, o.muted, Message::MuteOut),
                    slider(0.0..=1.0, v.min(1.0), Message::OutVolume)
                        .step(0.01_f32)
                        .on_release(Message::Released)
                        .style(slider_style(look)),
                    container(text(sound::percent(v)).size(12).color(look.text_2)).width(40)
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        None => col = col.push(text("No sound output").size(13).color(look.text_2)),
    }
    if !s.devices.outputs.is_empty() {
        col = col.push(panel::heading(look, "Output"));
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
    match s.devices.default_input() {
        Some(i) => {
            let v = s.in_volume.unwrap_or(i.volume);
            let symbol = if i.muted {
                Symbol::MicMuted
            } else {
                Symbol::Mic
            };
            col = col.push(
                row![
                    icon_button(look, symbol, i.muted, Message::MuteIn),
                    column![
                        slider(0.0..=1.0, v.min(1.0), Message::InVolume)
                            .step(0.01_f32)
                            .on_release(Message::Released)
                            .style(slider_style(look)),
                        meter(look, s.level, i.muted),
                    ]
                    .spacing(6),
                    container(text(sound::percent(v)).size(12).color(look.text_2)).width(40)
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
            col = col.push(panel::heading(look, "Input"));
            let mut list = Column::new().spacing(2);
            for d in &s.devices.inputs {
                list = list.push(device_row(look, d, Message::UseInput(d.id)));
            }
            col = col.push(list);
        }
        None => col = col.push(text("No microphone").size(13).color(look.text_2)),
    }
    let x = panel::left(s.click_x, W, s.screen_w);
    panel::layer(
        look,
        panel::frame(look, col.into(), W),
        x,
        Message::Close,
        Message::Nothing,
    )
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

fn subscription(_: &Sound) -> Subscription<Message> {
    let keys = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(Message::Close),
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(Message::Resized(size)),
        _ => None,
    });
    Subscription::batch([
        keys,
        Subscription::run(mic_levels),
        // Devices plugged in or changed elsewhere.
        iced::time::every(Duration::from_secs(2)).map(|_| Message::Refresh),
    ])
}

pub fn run(click_x: f32) -> anyhow::Result<()> {
    let look = Look::load();
    iced_layershell::application(
        move || {
            (
                Sound {
                    look,
                    click_x,
                    screen_w: 1280.0,
                    devices: Devices::default(),
                    out_volume: None,
                    in_volume: None,
                    level: 0.0,
                },
                Task::perform(sound::devices(), Message::Loaded),
            )
        },
        || "meridian-sound-panel".to_owned(),
        update,
        view,
    )
    .style(|_: &Sound, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Sound| Theme::Dark)
    .subscription(subscription)
    .settings(panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("sound panel: {e}"))
}
