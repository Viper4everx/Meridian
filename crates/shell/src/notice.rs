//! The live-mode notice (decision D19): a card in the bottom-right corner
//! with Install and Close. Runs only in live sessions (see its systemd unit).

use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Color, Element, Font, Length, Task, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;

use crate::style::Look;
use meridian_config::words::{t, tf};

const WIDTH: u32 = 380;
const HEIGHT: u32 = 164;
const MARGIN: i32 = 16;

struct Notice {
    look: Look,
    os: String,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Install,
    Close,
}

fn update(_: &mut Notice, message: Message) -> Task<Message> {
    match message {
        Message::Install => {
            // A separate systemd unit, so the installer keeps running after
            // this card closes.
            let started = std::process::Command::new("systemd-run")
                .args([
                    "--user",
                    "--collect",
                    "--unit=meridian-installer",
                    "sudo",
                    "-E",
                    "calamares",
                ])
                .status();
            if let Err(err) = started {
                tracing::warn!("could not start the installer: {err}");
            }
            iced::exit()
        }
        Message::Close => iced::exit(),
        _ => Task::none(),
    }
}

fn view(notice: &Notice) -> Element<'_, Message> {
    let look = notice.look;
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    };
    let content = column![
        text(tf("You are trying {v1}", &[("v1", &notice.os)]))
            .size(16)
            .font(bold)
            .color(look.text),
        text(tf("Nothing you do is saved to this computer. Install {v1} to keep your files and settings.", &[("v1", &notice.os)]))
        .size(13)
        .color(look.text_2),
        Space::new().height(Length::Fill),
        row![
            Space::new().width(Length::Fill),
            button(text(t("Close")).size(13))
                .padding(iced::Padding::from([7, 16]))
                .style(look.secondary())
                .on_press(Message::Close),
            button(text(t("Install")).size(13).font(bold))
                .padding(iced::Padding::from([7, 16]))
                .style(look.primary())
                .on_press(Message::Install),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(8);
    container(content)
        .padding(18)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(look.card())
        .into()
}

pub fn run() -> anyhow::Result<()> {
    let look = Look::load();
    let os = crate::style::os_name();
    let rtl = crate::style::is_rtl();
    iced_layershell::application(
        move || Notice {
            look,
            os: os.clone(),
        },
        || "meridian-live-notice".to_owned(),
        update,
        view,
    )
    .style(|_: &Notice, _: &Theme| iced::theme::Style {
        // The card has rounded corners; outside them is see-through.
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Notice| Theme::Dark)
    .settings(Settings {
        layer_settings: LayerShellSettings {
            // Bottom-right; bottom-left for right-to-left languages.
            anchor: Anchor::Bottom | if rtl { Anchor::Left } else { Anchor::Right },
            layer: Layer::Top,
            exclusive_zone: 0,
            size: Some((WIDTH, HEIGHT)),
            margin: (0, MARGIN, MARGIN, MARGIN),
            keyboard_interactivity: KeyboardInteractivity::OnDemand,
            start_mode: StartMode::Active,
            ..LayerShellSettings::default()
        },
        default_font: crate::style::font(),
        ..Settings::default()
    })
    .run()
    .map_err(|e| anyhow::anyhow!("live notice: {e}"))
}
