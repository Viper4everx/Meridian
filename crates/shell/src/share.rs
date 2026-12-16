//! The "what to share" window (D68, your answer): `meridian-shell share
//! [--screens] [--windows] [--app ID]`, started by the portal when an app
//! (a video call, a recorder) asks to share the screen.
//!
//! The person picks a whole screen or one window and presses **Share**;
//! the choice is printed ("screen NAME" or "window NUMBER") for the
//! portal. **Cancel** or Escape shares nothing (exit code 1). Nothing is
//! chosen in advance, so Enter alone shares nothing by accident.

use iced::widget::{button, column, container, row, text, Column, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::to_layer_message;

use crate::panel;
use meridian_shell::style::{over, solid, Look};
use meridian_config::words::t;

const CARD_W: f32 = 480.0;
const BUS_NAME: &str = "org.meridian.Compositor";
const PATH: &str = "/org/meridian/Desktops";
const INTERFACE: &str = "org.meridian.Desktops1";

/// Something that can be shared.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// A screen: its name, width and height.
    Screen(String, u32, u32),
    /// A window: its number, title and app.
    Window(u64, String, String),
}

impl Source {
    /// What the portal reads.
    pub fn answer(&self) -> String {
        match self {
            Source::Screen(name, _, _) => format!("screen {name}"),
            Source::Window(id, _, _) => format!("window {id}"),
        }
    }
}

/// The app's name from its ID ("com.discordapp.Discord" → "Discord").
pub fn app_name(app_id: &str) -> Option<String> {
    let last = app_id.trim().rsplit('.').next()?.trim();
    (!last.is_empty()).then(|| last.replace(['-', '_'], " "))
}

struct Share {
    look: Look,
    rtl: bool,
    app: Option<String>,
    sources: Vec<Source>,
    loaded: bool,
    selected: Option<usize>,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Loaded(Vec<Source>),
    Pick(usize),
    Share,
    Cancel,
}

/// The screens and windows, from the compositor.
async fn load(screens: bool, windows: bool) -> Vec<Source> {
    let mut out = Vec::new();
    let Ok(conn) = zbus::Connection::session().await else {
        return out;
    };
    if screens {
        if let Ok(reply) = conn
            .call_method(Some(BUS_NAME), PATH, Some(INTERFACE), "Screens", &())
            .await
        {
            if let Ok(list) = reply.body().deserialize::<Vec<(String, u32, u32)>>() {
                out.extend(list.into_iter().map(|(n, w, h)| Source::Screen(n, w, h)));
            }
        }
    }
    if windows {
        if let Ok(reply) = conn
            .call_method(Some(BUS_NAME), PATH, Some(INTERFACE), "Windows", &())
            .await
        {
            type Info = (u64, String, String, bool, bool, bool);
            if let Ok(list) = reply.body().deserialize::<Vec<Info>>() {
                out.extend(
                    list.into_iter()
                        // Minimized windows aren't drawn, so they can't be
                        // shared.
                        .filter(|w| !w.4)
                        .map(|(id, title, app, ..)| Source::Window(id, title, app)),
                );
            }
        }
    }
    out
}

fn update(s: &mut Share, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(list) => {
            s.sources = list;
            s.loaded = true;
            // Only one thing to share: it is chosen (still needs Share).
            if s.sources.len() == 1 {
                s.selected = Some(0);
            }
        }
        Message::Pick(i) => s.selected = Some(i),
        Message::Share => {
            if let Some(source) = s.selected.and_then(|i| s.sources.get(i)) {
                println!("{}", source.answer());
                return iced::exit();
            }
        }
        Message::Cancel => std::process::exit(1),
        _ => {}
    }
    Task::none()
}

fn action<'a>(
    look: Look,
    label: &'a str,
    msg: Option<Message>,
    primary: bool,
) -> Element<'a, Message> {
    button(text(label).size(14))
        .padding([9, 18])
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let disabled = matches!(status, button::Status::Disabled);
            button::Style {
                background: Some(Background::Color(if primary {
                    over(
                        look.accent,
                        if disabled {
                            0.4
                        } else if hover {
                            0.85
                        } else {
                            1.0
                        },
                        solid(look.surface),
                    )
                } else {
                    over(
                        look.ink,
                        if hover { 0.14 } else { 0.07 },
                        solid(look.surface),
                    )
                })),
                text_color: if primary { look.on_accent } else { look.text },
                border: Border {
                    radius: 8.0.into(),
                    color: if primary {
                        look.accent
                    } else {
                        over(look.line, look.line.a, solid(look.surface))
                    },
                    width: 1.0,
                },
                ..button::Style::default()
            }
        })
        .on_press_maybe(msg)
        .into()
}

fn source_row(look: Look, source: &Source, index: usize, chosen: bool) -> Element<'_, Message> {
    let (title, detail) = match source {
        Source::Screen(name, w, h) => (t("Entire screen").to_string(), format!("{name} · {w} × {h}")),
        Source::Window(_, title, app) => (
            if title.trim().is_empty() {
                app.clone()
            } else {
                title.clone()
            },
            app_name(app).unwrap_or_else(|| app.clone()),
        ),
    };
    button(
        column![
            text(title).size(14).color(look.text),
            text(detail).size(12).color(look.text_2),
        ]
        .spacing(2),
    )
    .width(Length::Fill)
    .padding([8, 12])
    .style(move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if chosen {
                over(look.accent, 0.18, solid(look.surface))
            } else {
                over(
                    look.ink,
                    if hover { 0.10 } else { 0.04 },
                    solid(look.surface),
                )
            })),
            text_color: look.text,
            border: Border {
                radius: 8.0.into(),
                color: if chosen {
                    look.accent
                } else {
                    Color::TRANSPARENT
                },
                width: 1.5,
            },
            ..button::Style::default()
        }
    })
    .on_press(Message::Pick(index))
    .into()
}

fn view(s: &Share) -> Element<'_, Message> {
    let look = s.look;
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..look.font
    };
    let who = s
        .app
        .clone()
        .map_or(t("An app").to_string(), |a| a.to_string());
    let mut list = Column::new().spacing(6);
    for (i, source) in s.sources.iter().enumerate() {
        list = list.push(source_row(look, source, i, s.selected == Some(i)));
    }
    let body: Element<'_, Message> = if !s.loaded {
        Space::new().height(40).into()
    } else if s.sources.is_empty() {
        text(t("There is nothing to share right now."))
            .size(14)
            .color(look.text_2)
            .into()
    } else {
        meridian_shell::style::scroll(look, list).height(Length::Shrink).into()
    };
    let mut buttons = vec![
        action(look, t("Cancel"), Some(Message::Cancel), false),
        action(
            look,
            t("Share"),
            s.selected.is_some().then_some(Message::Share),
            true,
        ),
    ];
    if s.rtl {
        buttons.reverse();
    }
    let mut bar = vec![Space::new().width(Length::Fill).into()];
    bar.extend(buttons);
    if s.rtl {
        bar.reverse();
    }
    let card = column![
        text(t("Share your screen"))
            .size(18)
            .font(bold)
            .color(look.text),
        text(format!(
            "{who} wants to share your screen. Choose what it can see; \
             everything there is shown until you stop sharing in the app."
        ))
        .size(14)
        .color(look.text_2),
        container(body).max_height(360),
        iced::widget::Row::with_children(bar)
            .spacing(10)
            .align_y(Alignment::Center),
    ]
    .spacing(12);
    let card = container(card)
        .padding(22)
        .width(CARD_W)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(solid(look.surface))),
            border: Border {
                radius: look.radius.into(),
                color: meridian_shell::style::strong_line(look),
                width: 1.5,
            },
            text_color: Some(look.text),
            ..container::Style::default()
        });
    container(row![card]).center(Length::Fill).into()
}

fn subscription(_: &Share) -> Subscription<Message> {
    iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(Message::Cancel),
        _ => None,
    })
}

pub fn run(args: &[String]) -> anyhow::Result<()> {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let (mut screens, windows) = (has("--screens"), has("--windows"));
    if !screens && !windows {
        screens = true;
    }
    let app = args
        .iter()
        .position(|a| a == "--app")
        .and_then(|i| args.get(i + 1))
        .and_then(|id| app_name(id));
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    iced_layershell::application(
        move || {
            (
                Share {
                    look,
                    rtl,
                    app: app.clone(),
                    sources: Vec::new(),
                    loaded: false,
                    selected: None,
                },
                Task::perform(load(screens, windows), Message::Loaded),
            )
        },
        || "meridian-share".to_owned(),
        update,
        view,
    )
    .style(|_: &Share, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Share| Theme::Dark)
    .subscription(subscription)
    .settings(panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("share window: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_named_from_their_id() {
        assert_eq!(
            app_name("com.discordapp.Discord").as_deref(),
            Some("Discord")
        );
        assert_eq!(app_name("us.zoom.Zoom").as_deref(), Some("Zoom"));
        assert_eq!(app_name("brave-browser").as_deref(), Some("brave browser"));
        assert_eq!(app_name(""), None);
    }

    #[test]
    fn choices_are_answered_for_the_portal() {
        assert_eq!(
            Source::Screen("Virtual-1".into(), 1280, 800).answer(),
            "screen Virtual-1"
        );
        assert_eq!(
            Source::Window(7, "Notes".into(), "kate".into()).answer(),
            "window 7"
        );
    }
}
