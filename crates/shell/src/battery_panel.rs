//! The battery part of the status panel (blueprint 4.10, Milestone 9 part
//! 4; one panel since D84): percentage, a
//! bar, time left; the power modes (Performance, Balanced, Power Saver;
//! D30, D86); the apps using the most power; and Settings, Lock, Sign out,
//! Restart, Shut down (D21, D85). Without a battery the battery parts are
//! left out. Live mode keeps Settings, Restart and Shut down.
//!
//! D66 (your answers): laptop statistics under the charge level (battery
//! health, charge cycles, power use now, time on battery); the actions as
//! small circles in the top right corner; no Settings button.

use std::time::Duration;

use iced::widget::{button, column, container, image, row, text, tooltip, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};

use crate::apps::{self, App};
use crate::panel;
use crate::status::battery::{self, Details, Modes, Stats};
use crate::status::busy;
use crate::style::Look;
use crate::symbols::{self, Symbol};
use meridian_config::words::{t, word};

/// The corners of every tile in the panel.
const TILE_RADIUS: f32 = 8.0;
/// Below this share of one processor core over the minute, an app is not
/// listed (1%: 60 s × 100 ticks × 1%).
const MIN_TICKS: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Power {
    /// Opens Settings (D85, your request).
    Settings,
    Lock,
    SignOut,
    Restart,
    ShutDown,
}

impl Power {
    fn label(self) -> &'static str {
        match self {
            Power::Settings => t("Settings"),
            Power::Lock => t("Lock"),
            Power::SignOut => t("Sign out"),
            Power::Restart => t("Restart"),
            Power::ShutDown => t("Shut down"),
        }
    }
}

pub(crate) struct BatteryPanel {
    look: Look,
    details: Option<Details>,
    stats: Option<Stats>,
    modes: Modes,
    /// (app, its tile) for the busiest apps.
    busy: Vec<(App, image::Handle)>,
    live: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    Loaded(Option<Details>, Option<Stats>, Modes),
    Refresh,
    Mode(String),
    Power(Power),
}

/// The battery part, and the task that reads the battery.
pub(crate) fn new(look: Look) -> (BatteryPanel, Task<Message>) {
    let live = std::fs::read_to_string("/proc/cmdline")
        .is_ok_and(|c| c.split_whitespace().any(|w| w == "boot=live"));
    (
        BatteryPanel {
            look,
            details: None,
            stats: None,
            modes: Modes::default(),
            busy: busiest_apps(&apps::load()),
            live,
        },
        Task::perform(load(), |(d, s, m)| Message::Loaded(d, s, m)),
    )
}

impl BatteryPanel {
    /// The computer has a battery.
    pub(crate) fn has_battery(&self) -> bool {
        self.details.is_some()
    }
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

pub(crate) fn update(p: &mut BatteryPanel, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(details, stats, modes) => {
            p.details = details;
            p.stats = stats;
            p.modes = modes;
        }
        Message::Refresh => return Task::perform(load(), |(d, s, m)| Message::Loaded(d, s, m)),
        Message::Mode(mode) => {
            p.modes.active.clone_from(&mode);
            return Task::perform(set_mode(mode), |()| Message::Refresh);
        }
        Message::Power(choice) => {
            let run = |program: &str, args: &[&str]| {
                if let Err(err) = std::process::Command::new(program).args(args).spawn() {
                    tracing::warn!("{program}: {err}");
                }
            };
            match choice {
                Power::Settings => run("meridian-settings", &[]),
                Power::Lock => {
                    return Task::perform(crate::desktops::lock(), |()| Message::Refresh);
                }
                Power::SignOut => run("systemctl", &["--user", "stop", "meridian.service"]),
                Power::Restart => run("systemctl", &["reboot"]),
                Power::ShutDown => run("systemctl", &["poweroff"]),
            }
            // The status panel closes (it sees the choice).
        }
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
        .map_or_else(|| t("Plugged in").to_string(), battery::short_duration);
    column![
        row![
            stat_tile(look, health, t("Battery health")),
            stat_tile(look, cycles, t("Charge cycles")),
        ]
        .spacing(8),
        row![
            stat_tile(look, watts, t("Power use now")),
            stat_tile(look, on_battery, t("On battery")),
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
        Power::Settings => Symbol::Sliders,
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

/// Settings, Lock, Sign out, Restart and Shut down as circles (in live
/// mode Settings, Restart and Shut down: there is no password to unlock
/// with or account to sign out of).
pub(crate) fn power_circles(p: &BatteryPanel) -> Element<'_, Message> {
    let choices: &[Power] = if p.live {
        &[Power::Settings, Power::Restart, Power::ShutDown]
    } else {
        &[
            Power::Settings,
            Power::Lock,
            Power::SignOut,
            Power::Restart,
            Power::ShutDown,
        ]
    };
    Row::with_children(choices.iter().map(|c| power_button(p.look, *c)))
        .spacing(6)
        .into()
}

/// The charge: the battery symbol, the percentage and what it means
/// ("2 h left"). `None` without a battery.
pub(crate) fn charge(p: &BatteryPanel) -> Option<Element<'_, Message>> {
    let look = p.look;
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::DEFAULT
    };
    let d = p.details?;
    Some(
        column![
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
    )
}

/// The power modes in the status panel, top to bottom, with the names
/// the panel shows (your request, D86).
const PANEL_MODES: [(&str, &str); 3] = [
    ("performance", word("Performance")),
    ("balanced", word("Balanced")),
    ("power-saver", word("Power Saver")),
];

/// The chosen power mode's name ("Balanced"). `None` when the computer
/// offers no modes.
pub(crate) fn active_mode(p: &BatteryPanel) -> Option<&'static str> {
    if p.modes.available.is_empty() {
        return None;
    }
    Some(
        PANEL_MODES
            .iter()
            .find(|(id, _)| *id == p.modes.active)
            .map_or(t("Balanced"), |(_, name)| t(name)),
    )
}

/// The Power Mode page: Performance, Balanced and Power Saver (those the
/// computer offers), the chosen one with a check mark.
pub(crate) fn mode_list(p: &BatteryPanel) -> Element<'_, Message> {
    let look = p.look;
    let mut list = Column::new().spacing(2);
    for (id, name) in PANEL_MODES {
        if !p.modes.available.iter().any(|a| a == id) {
            continue;
        }
        let on = p.modes.active == id;
        let mut line = row![
            image(symbols::handle(
                Symbol::Gauge,
                16,
                crate::style::rgb(look.text_2)
            ))
            .width(16)
            .height(16),
            text(name).size(13),
            Space::new().width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        if on {
            line = line.push(
                image(symbols::handle(
                    Symbol::Check,
                    16,
                    crate::style::rgb(look.accent),
                ))
                .width(16)
                .height(16),
            );
        }
        list = list.push(
            button(line)
                .width(Length::Fill)
                .padding(iced::Padding::from([8, 8]))
                .style(move |_, status| button::Style {
                    background: (on || status == button::Status::Hovered).then_some(
                        Background::Color(Color {
                            a: 0.08,
                            ..look.ink
                        }),
                    ),
                    text_color: look.text,
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press(Message::Mode(id.to_string())),
        );
    }
    list.into()
}

/// The apps using the most power, under their heading. Shown only while
/// some app uses a fair amount of power (your answer, D66).
pub(crate) fn busy(p: &BatteryPanel) -> Option<Element<'_, Message>> {
    let look = p.look;
    if p.busy.is_empty() {
        return None;
    }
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
    Some(
        column![panel::heading(look, t("Using the most power")), list]
            .spacing(8)
            .into(),
    )
}

/// The Battery page: the charge, its bar, the four statistics and the
/// busiest apps.
pub(crate) fn details(p: &BatteryPanel) -> Element<'_, Message> {
    let look = p.look;
    let mut col = Column::new().spacing(12);
    if let Some(c) = charge(p) {
        col = col.push(c);
    }
    if let Some(d) = p.details {
        col = col.push(level_bar(look, d.percent));
        if let Some(stats) = p.stats {
            col = col.push(stats_grid(look, stats));
        }
    }
    if let Some(b) = busy(p) {
        col = col.push(b);
    }
    col.into()
}

/// Reads the battery again when UPower announces a change (D100), and
/// every 20 seconds for the busiest apps (they're worked out that often).
pub(crate) fn subscription() -> Subscription<Message> {
    Subscription::run(battery_news).map(|()| Message::Refresh)
}

fn battery_news() -> impl futures_util::Stream<Item = ()> {
    meridian_shell::watch::system_bus("org.freedesktop.UPower", Duration::from_secs(20))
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
