//! The Battery panel (blueprint 4.10, Milestone 9 part 4): percentage, a
//! bar, time left; power mode tiles (Saver, Balanced, Performance, your
//! answer D30); the apps using the most power; and Lock, Sign out, Restart,
//! Shut down (decision D21, before in the battery indicator's menu). On a
//! computer without a battery the same panel opens from the plug, without
//! the battery parts. Live mode keeps only Restart and Shut down.
//!
//! D66 (your answers): laptop statistics under the charge level (battery
//! health, charge cycles, power use now, time on battery), and the actions
//! as tiles with symbols, in the same style as the power mode tiles.

use std::time::Duration;

use iced::widget::{button, column, container, image, row, text, tooltip, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::to_layer_message;

use crate::apps::{self, App};
use crate::panel;
use crate::status::battery::{self, Details, Modes, Stats};
use crate::status::busy;
use crate::style::Look;
use crate::symbols::{self, Symbol};

const W: f32 = 360.0;
/// The corners of every tile in the panel.
const TILE_RADIUS: f32 = 8.0;
/// Below this share of one processor core over the minute, an app is not
/// listed (1%: 60 s × 100 ticks × 1%).
const MIN_TICKS: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Power {
    Lock,
    SignOut,
    Restart,
    ShutDown,
}

impl Power {
    fn label(self) -> &'static str {
        match self {
            Power::Lock => "Lock",
            Power::SignOut => "Sign out",
            Power::Restart => "Restart",
            Power::ShutDown => "Shut down",
        }
    }
}

struct BatteryPanel {
    look: Look,
    click_x: f32,
    screen_w: f32,
    details: Option<Details>,
    stats: Option<Stats>,
    modes: Modes,
    /// (app, its tile) for the busiest apps.
    busy: Vec<(App, image::Handle)>,
    live: bool,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Loaded(Option<Details>, Option<Stats>, Modes),
    Refresh,
    Resized(iced::Size),
    Mode(String),
    Power(Power),
    /// Opens Settings (decision D21: "Settings once it exists").
    OpenSettings,
    Close,
    Nothing,
}

async fn load() -> (Option<Details>, Option<Stats>, Modes) {
    match zbus::Connection::system().await {
        Ok(conn) => {
            let details = battery::details(&conn).await;
            let stats = match details {
                Some(d) => battery::stats(&conn, d.state).await,
                None => None,
            };
            (details, stats, battery::modes(&conn).await)
        }
        Err(_) => (None, None, Modes::default()),
    }
}

async fn set_mode(mode: String) {
    if let Ok(conn) = zbus::Connection::system().await {
        if let Err(err) = battery::set_mode(&conn, mode).await {
            tracing::warn!("power mode: {err}");
        }
    }
}

/// The app a program belongs to: its program name ("vlc", "foot") or the
/// start of it ("brave" for brave-browser-stable). Program names are cut
/// to 15 characters by Linux, hence the prefix match.
pub fn app_for_program<'a>(name: &str, catalogue: &'a [App]) -> Option<&'a App> {
    let name = name.to_lowercase();
    if name.len() < 3 {
        return None;
    }
    catalogue.iter().find(|a| {
        a.aliases.iter().any(|alias| {
            let alias = alias.to_lowercase();
            alias == name || (name.len() >= 4 && alias.starts_with(&name))
        })
    })
}

/// The busiest apps from the bar's file: up to three, each once.
fn busiest_apps(catalogue: &[App]) -> Vec<(App, image::Handle)> {
    let list = busy::file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| busy::from_text(&t))
        .unwrap_or_default();
    let mut out: Vec<(App, image::Handle)> = Vec::new();
    for (program, ticks) in list {
        if ticks < MIN_TICKS || out.len() == 3 {
            continue;
        }
        if let Some(app) = app_for_program(&program, catalogue) {
            if out.iter().any(|(a, _)| a.id == app.id) {
                continue;
            }
            let tile = symbols::app_tile(app, 22);
            out.push((app.clone(), tile));
        }
    }
    out
}

fn update(p: &mut BatteryPanel, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(details, stats, modes) => {
            p.details = details;
            p.stats = stats;
            p.modes = modes;
        }
        Message::Refresh => return Task::perform(load(), |(d, s, m)| Message::Loaded(d, s, m)),
        Message::Resized(size) if size.width > 100.0 => p.screen_w = size.width,
        Message::Mode(mode) => {
            p.modes.active.clone_from(&mode);
            return Task::perform(set_mode(mode), |()| Message::Refresh);
        }
        Message::OpenSettings => {
            if let Err(err) = std::process::Command::new("meridian-settings").spawn() {
                tracing::warn!("meridian-settings: {err}");
            }
            return iced::exit();
        }
        Message::Power(choice) => {
            let run = |program: &str, args: &[&str]| {
                if let Err(err) = std::process::Command::new(program).args(args).spawn() {
                    tracing::warn!("{program}: {err}");
                }
            };
            match choice {
                Power::Lock => {
                    return Task::batch([
                        Task::perform(crate::desktops::lock(), |()| Message::Nothing),
                        iced::exit(),
                    ]);
                }
                Power::SignOut => run("systemctl", &["--user", "stop", "meridian.service"]),
                Power::Restart => run("systemctl", &["reboot"]),
                Power::ShutDown => run("systemctl", &["poweroff"]),
            }
            return iced::exit();
        }
        Message::Close => return iced::exit(),
        _ => {}
    }
    Task::none()
}

fn level_bar<'a>(look: Look, percent: u8) -> Element<'a, Message> {
    let filled = u16::from(percent.clamp(1, 99));
    // Low battery shows red (blueprint: red for warnings).
    let color = if percent <= 15 { look.red } else { look.accent };
    let lit = container(Space::new())
        .width(Length::FillPortion(filled))
        .height(8)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: 4.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let rest = container(Space::new())
        .width(Length::FillPortion(100 - filled))
        .height(8);
    container(row![lit, rest])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface_3)),
            border: Border {
                radius: 4.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// The look shared by every tile and button in the panel: a filled,
/// rounded tile with a thin line; the chosen one in the accent colour.
fn tile_style(look: Look, on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(Background::Color(if on {
            Color {
                a: 0.30,
                ..look.accent
            }
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            look.surface_3
        } else {
            look.surface_2
        })),
        text_color: look.text,
        border: Border {
            color: if on { look.accent } else { look.line },
            width: 1.0,
            radius: TILE_RADIUS.into(),
        },
        ..button::Style::default()
    }
}

fn mode_tile<'a>(look: Look, id: &str, label: &'a str, on: bool) -> Element<'a, Message> {
    button(container(text(label).size(13)).center_x(Length::Fill))
        .width(Length::Fill)
        .padding(iced::Padding::from([10, 6]))
        .style(tile_style(look, on))
        .on_press(Message::Mode(id.to_string()))
        .into()
}

/// One statistic: the number, and what it is underneath.
fn stat_tile<'a>(look: Look, value: String, label: &'a str) -> Element<'a, Message> {
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::DEFAULT
    };
    container(
        column![
            text(value).size(15).font(bold).color(look.text),
            text(label).size(11).color(look.text_2),
        ]
        .spacing(2),
    )
    .width(Length::Fill)
    .padding(iced::Padding::from([9, 12]))
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface_2)),
        border: Border {
            color: look.line,
            width: 1.0,
            radius: TILE_RADIUS.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// The four statistics, two by two. Unknown ones show a dash.
fn stats_grid<'a>(look: Look, s: Stats) -> Element<'a, Message> {
    let dash = || "\u{2014}".to_string();
    let health = s.health.map_or_else(dash, |h| format!("{h}%"));
    let cycles = s.cycles.map_or_else(dash, |c| c.to_string());
    let watts = s.watts.map_or_else(dash, |w| format!("{w:.1} W"));
    let on_battery = s
        .on_battery
        .map_or_else(|| "Plugged in".to_string(), battery::short_duration);
    column![
        row![
            stat_tile(look, health, "Battery health"),
            stat_tile(look, cycles, "Charge cycles"),
        ]
        .spacing(8),
        row![
            stat_tile(look, watts, "Power use now"),
            stat_tile(look, on_battery, "On battery"),
        ]
        .spacing(8),
    ]
    .spacing(8)
    .into()
}

/// Size of the round action buttons in the top right corner.
const CIRCLE: f32 = 32.0;

/// One action as a small circle with its symbol; its name shows when the
/// pointer rests on it.
fn power_button<'a>(look: Look, choice: Power) -> Element<'a, Message> {
    let symbol = match choice {
        Power::Lock => Symbol::Padlock,
        Power::SignOut => Symbol::SignOut,
        Power::Restart => Symbol::Restart,
        Power::ShutDown => Symbol::Power,
    };
    let icon = image(symbols::handle(symbol, 16, crate::style::rgb(look.text)))
        .width(16)
        .height(16);
    let circle = button(container(icon).center(Length::Fill))
        .width(CIRCLE)
        .height(CIRCLE)
        .padding(0)
        .style(move |theme, status| button::Style {
            border: Border {
                radius: (CIRCLE / 2.0).into(),
                ..tile_style(look, false)(theme, status).border
            },
            ..tile_style(look, false)(theme, status)
        })
        .on_press(Message::Power(choice));
    tooltip(
        circle,
        container(text(choice.label()).size(12).color(look.text))
            .padding(iced::Padding::from([4, 8]))
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(look.surface_3)),
                border: Border {
                    color: look.line,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..container::Style::default()
            }),
        tooltip::Position::Bottom,
    )
    .gap(6)
    .into()
}

fn view(p: &BatteryPanel) -> Element<'_, Message> {
    let look = p.look;
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::DEFAULT
    };
    let mut col = Column::new().spacing(12);
    // The top line: the charge on the left (with a battery), the actions
    // as circles in the top right corner (your answer, D66).
    let choices: &[Power] = if p.live {
        &[Power::Restart, Power::ShutDown]
    } else {
        &[Power::Lock, Power::SignOut, Power::Restart, Power::ShutDown]
    };
    let circles = Row::with_children(choices.iter().map(|c| power_button(look, *c))).spacing(6);
    let charge: Element<'_, Message> = match p.details {
        Some(d) => column![
            row![
                image(symbols::handle(
                    Symbol::Battery {
                        percent: d.percent,
                        charging: d.state == 1 || d.state == 4
                    },
                    24,
                    crate::style::rgb(look.text)
                ))
                .width(24)
                .height(24),
                text(format!("{}%", d.percent)).size(20).font(bold),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            text(battery::summary(d)).size(12).color(look.text_2),
        ]
        .spacing(2)
        .into(),
        None => Space::new().into(),
    };
    col = col
        .push(row![charge, Space::new().width(Length::Fill), circles].align_y(Alignment::Center));
    if let Some(d) = p.details {
        col = col.push(level_bar(look, d.percent));
        if let Some(stats) = p.stats {
            col = col.push(stats_grid(look, stats));
        }
    }
    if !p.modes.available.is_empty() {
        col = col.push(panel::heading(look, "Power mode"));
        let tiles: Vec<Element<'_, Message>> = p
            .modes
            .available
            .iter()
            .filter_map(|id| {
                let (_, label) = battery::MODE_NAMES.iter().find(|(m, _)| m == id)?;
                Some(mode_tile(look, id, label, p.modes.active == *id))
            })
            .collect();
        col = col.push(Row::with_children(tiles).spacing(8));
    }
    col = col.push(panel::heading(look, "Using the most power"));
    if p.busy.is_empty() {
        col = col.push(
            text("Nothing is using much power")
                .size(13)
                .color(look.text_2),
        );
    } else {
        let mut list = Column::new().spacing(6);
        for (app, tile) in &p.busy {
            list = list.push(
                row![
                    image(tile.clone()).width(22).height(22),
                    text(app.name.clone()).size(13)
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        col = col.push(list);
    }
    col = col.push(container(Space::new()).height(1).width(Length::Fill).style(
        move |_: &Theme| container::Style {
            background: Some(Background::Color(look.line)),
            ..container::Style::default()
        },
    ));
    let chevron = image(symbols::handle(
        Symbol::Chevron,
        14,
        crate::style::rgb(look.text_2),
    ))
    .width(14)
    .height(14);
    col = col.push(
        button(
            row![
                text("Settings").size(13),
                Space::new().width(Length::Fill),
                chevron
            ]
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(iced::Padding::from([9, 12]))
        .style(tile_style(look, false))
        .on_press(Message::OpenSettings),
    );
    let x = panel::left(p.click_x, W, p.screen_w);
    panel::layer(
        look,
        panel::frame(look, column![col].into(), W),
        x,
        Message::Close,
        Message::Nothing,
    )
}

fn subscription(_: &BatteryPanel) -> Subscription<Message> {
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
        iced::time::every(Duration::from_secs(10)).map(|_| Message::Refresh),
    ])
}

pub fn run(click_x: f32) -> anyhow::Result<()> {
    let look = Look::load();
    let live = std::fs::read_to_string("/proc/cmdline")
        .is_ok_and(|c| c.split_whitespace().any(|w| w == "boot=live"));
    let busy = busiest_apps(&apps::load());
    iced_layershell::application(
        move || {
            (
                BatteryPanel {
                    look,
                    click_x,
                    screen_w: 1280.0,
                    details: None,
                    stats: None,
                    modes: Modes::default(),
                    busy: busy.clone(),
                    live,
                },
                Task::perform(load(), |(d, s, m)| Message::Loaded(d, s, m)),
            )
        },
        || "meridian-battery-panel".to_owned(),
        update,
        view,
    )
    .style(|_: &BatteryPanel, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &BatteryPanel| Theme::Dark)
    .subscription(subscription)
    .settings(panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("battery panel: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, aliases: &[&str]) -> App {
        App {
            id: id.into(),
            name: name.into(),
            aliases: aliases.iter().map(|a| (*a).to_string()).collect(),
            category: apps::Category::System,
            tile: apps::Tile {
                symbol: meridian_icons::AppSymbol::Fallback,
                rgb: (1, 2, 3),
                dark_symbol: false,
            },
            tile_key: String::new(),
            exec: Vec::new(),
            own_icon: None,
        }
    }

    #[test]
    fn programs_find_their_app() {
        let catalogue = vec![
            app(
                "brave-browser.desktop",
                "Brave",
                &["Brave Web Browser", "brave-browser-stable"],
            ),
            app("vlc.desktop", "VLC", &["VLC media player", "vlc"]),
            app(
                "meridian-shortcuts.desktop",
                "Shortcuts",
                &["meridian-shortcuts"],
            ),
        ];
        let name = |p: &str| app_for_program(p, &catalogue).map(|a| a.name.as_str());
        assert_eq!(name("brave"), Some("Brave"));
        assert_eq!(name("vlc"), Some("VLC"));
        // Linux cuts program names to 15 characters.
        assert_eq!(name("meridian-shortc"), Some("Shortcuts"));
        assert_eq!(name("sh"), None);
        assert_eq!(name("pipewire"), None);
    }
}
