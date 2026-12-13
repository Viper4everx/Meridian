//! "Allow this app to use the camera?" (D68, your answer):
//! `meridian-shell ask-camera [--app ID]`, started by the portal the first
//! time an app from Flathub asks for the camera. **Allow** exits with 0,
//! **Don't allow** or Escape with 1. The answer is remembered for that app
//! (by the standard portal service), so it is asked only once.

use iced::widget::{button, column, container, text, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::to_layer_message;

use crate::panel;
use meridian_shell::style::{over, solid, Look};
use meridian_config::words::{t, tf};

struct Ask {
    look: Look,
    rtl: bool,
    app: Option<String>,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Allow,
    Deny,
}

fn update(_: &mut Ask, message: Message) -> Task<Message> {
    match message {
        Message::Allow => iced::exit(),
        Message::Deny => std::process::exit(1),
        _ => Task::none(),
    }
}

fn action(look: Look, label: &str, msg: Message, primary: bool) -> Element<'_, Message> {
    button(text(label).size(14))
        .padding([9, 18])
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(Background::Color(if primary {
                    over(
                        look.accent,
                        if hover { 0.85 } else { 1.0 },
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
        .on_press(msg)
        .into()
}

fn view(a: &Ask) -> Element<'_, Message> {
    let look = a.look;
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..look.font
    };
    let who = a.app.clone().unwrap_or_else(|| t("An app").to_string());
    let mut buttons = vec![
        action(look, t("Don't allow"), Message::Deny, false),
        action(look, t("Allow"), Message::Allow, true),
    ];
    if a.rtl {
        buttons.reverse();
    }
    let mut bar: Vec<Element<'_, Message>> = vec![Space::new().width(Length::Fill).into()];
    bar.extend(buttons);
    if a.rtl {
        bar.reverse();
    }
    let card = column![
        text(tf("Allow {who} to use the camera?", &[("who", &who)]))
            .size(18)
            .font(bold)
            .color(look.text),
        text(
            t("If you allow it, the app can turn on the camera whenever it is \
             open. Your answer is remembered for this app.")
        )
        .size(14)
        .color(look.text_2),
        Row::with_children(bar)
            .spacing(10)
            .align_y(Alignment::Center),
    ]
    .spacing(12);
    container(
        container(card)
            .padding(22)
            .width(440)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(solid(look.surface))),
                border: Border {
                    radius: look.radius.into(),
                    color: meridian_shell::style::strong_line(look),
                    width: 1.5,
                },
                text_color: Some(look.text),
                ..container::Style::default()
            }),
    )
    .center(Length::Fill)
    .into()
}

fn subscription(_: &Ask) -> Subscription<Message> {
    iced::event::listen_with(|event, _, _| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            ..
        }) => Some(Message::Deny),
        _ => None,
    })
}

pub fn run(args: &[String]) -> anyhow::Result<()> {
    let app = args
        .iter()
        .position(|a| a == "--app")
        .and_then(|i| args.get(i + 1))
        .and_then(|id| crate::share::app_name(id));
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    iced_layershell::application(
        move || {
            (
                Ask {
                    look,
                    rtl,
                    app: app.clone(),
                },
                Task::none(),
            )
        },
        || "meridian-camera-ask".to_owned(),
        update,
        view,
    )
    .style(|_: &Ask, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Ask| Theme::Dark)
    .subscription(subscription)
    .settings(panel::settings())
    .run()
    .map_err(|e| anyhow::anyhow!("camera question: {e}"))
}
