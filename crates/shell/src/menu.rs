//! The battery indicator's menu (decision D21): Lock, Sign out, Restart,
//! Shut down. Settings joins it when the Settings app exists.

use iced::widget::{button, column, container, mouse_area, row, stack, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;

use crate::style::Look;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Lock,
    SignOut,
    Restart,
    ShutDown,
}

impl Choice {
    fn label(self) -> &'static str {
        match self {
            Choice::Lock => "Lock",
            Choice::SignOut => "Sign out",
            Choice::Restart => "Restart",
            Choice::ShutDown => "Shut down",
        }
    }
}

struct Menu {
    look: Look,
    rtl: bool,
    choices: Vec<Choice>,
    highlighted: usize,
    /// Distance of the menu from the screen's right edge (left for RTL).
    side_margin: u16,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Pick(Choice),
    Hover(usize),
    Up,
    Down,
    Enter,
    Close,
    Done,
    Nothing,
}

fn run_command(program: &str, args: &[&str]) {
    if let Err(err) = std::process::Command::new(program).args(args).spawn() {
        tracing::warn!("{program}: {err}");
    }
}

fn update(m: &mut Menu, message: Message) -> Task<Message> {
    match message {
        Message::Pick(choice) => match choice {
            Choice::Lock => return Task::perform(crate::desktops::lock(), |()| Message::Done),
            Choice::SignOut => run_command("systemctl", &["--user", "stop", "meridian.service"]),
            Choice::Restart => run_command("systemctl", &["reboot"]),
            Choice::ShutDown => run_command("systemctl", &["poweroff"]),
        },
        Message::Hover(i) => {
            m.highlighted = i;
            return Task::none();
        }
        Message::Up => {
            m.highlighted = m.highlighted.saturating_sub(1);
            return Task::none();
        }
        Message::Down => {
            m.highlighted = (m.highlighted + 1).min(m.choices.len().saturating_sub(1));
            return Task::none();
        }
        Message::Enter => {
            if let Some(choice) = m.choices.get(m.highlighted).copied() {
                return update(m, Message::Pick(choice));
            }
            return Task::none();
        }
        Message::Nothing => return Task::none(),
        Message::Close | Message::Done => {}
        _ => return Task::none(),
    }
    iced::exit()
}

fn view(m: &Menu) -> Element<'_, Message> {
    let look = m.look;
    let mut items = column![].width(180).padding(4);
    for (i, choice) in m.choices.iter().enumerate() {
        let on = i == m.highlighted;
        let bar = container(Space::new())
            .width(2)
            .height(18)
            .style(move |_: &Theme| container::Style {
                background: on.then_some(Background::Color(look.accent)),
                ..container::Style::default()
            });
        let label = text(choice.label()).size(13).color(look.text);
        let content = if m.rtl {
            row![Space::new().width(Length::Fill), label, bar]
        } else {
            row![bar, label]
        }
        .spacing(10)
        .align_y(Alignment::Center);
        items = items.push(
            mouse_area(
                button(content)
                    .width(Length::Fill)
                    .padding(iced::Padding::from([7, 6]))
                    .style(move |_, _| button::Style {
                        background: on.then_some(Background::Color(Color {
                            a: 0.08,
                            ..look.white
                        })),
                        text_color: look.text,
                        border: Border {
                            radius: 5.0.into(),
                            ..Border::default()
                        },
                        ..button::Style::default()
                    })
                    .on_press(Message::Pick(*choice)),
            )
            .on_enter(Message::Hover(i)),
        );
    }
    // Menus: radius 8, thin border tinted toward the accent.
    let menu = container(items).style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface)),
        border: Border {
            color: Color {
                a: 0.45,
                ..look.accent
            },
            width: 1.0,
            radius: look.radius.into(),
        },
        ..container::Style::default()
    });
    let placed = container(mouse_area(menu).on_press(Message::Nothing))
        .width(Length::Fill)
        .align_x(if m.rtl {
            Alignment::Start
        } else {
            Alignment::End
        })
        .padding(iced::Padding::from([4, m.side_margin]));
    stack![
        mouse_area(
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill)
        )
        .on_press(Message::Close),
        placed
    ]
    .into()
}

fn subscription(_: &Menu) -> Subscription<Message> {
    iced::event::listen_with(|event, _status, _window| {
        use iced::keyboard::{key::Named, Event, Key};
        match event {
            iced::Event::Keyboard(Event::KeyPressed {
                key: Key::Named(named),
                ..
            }) => match named {
                Named::ArrowUp => Some(Message::Up),
                Named::ArrowDown => Some(Message::Down),
                Named::Enter => Some(Message::Enter),
                Named::Escape => Some(Message::Close),
                _ => None,
            },
            _ => None,
        }
    })
}

/// `side_margin`: pixels from the screen edge, so the menu sits under the
/// battery indicator.
pub fn run(side_margin: u16) -> anyhow::Result<()> {
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    let live = std::fs::read_to_string("/proc/cmdline")
        .is_ok_and(|c| c.split_whitespace().any(|w| w == "boot=live"));
    let mut choices = vec![
        Choice::Lock,
        Choice::SignOut,
        Choice::Restart,
        Choice::ShutDown,
    ];
    if live {
        // Live sessions do not lock (decision D12), and signing out would
        // lead to a sign-in screen asking for a password visitors do not
        // know.
        choices.retain(|c| !matches!(c, Choice::Lock | Choice::SignOut));
    }
    iced_layershell::application(
        move || Menu {
            look,
            rtl,
            choices: choices.clone(),
            highlighted: 0,
            side_margin,
        },
        || "meridian-power-menu".to_owned(),
        update,
        view,
    )
    .style(|_: &Menu, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Menu| Theme::Dark)
    .subscription(subscription)
    .settings(Settings {
        layer_settings: LayerShellSettings {
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Overlay,
            exclusive_zone: 0,
            size: None,
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            start_mode: StartMode::Active,
            ..LayerShellSettings::default()
        },
        ..Settings::default()
    })
    .run()
    .map_err(|e| anyhow::anyhow!("menu: {e}"))
}
