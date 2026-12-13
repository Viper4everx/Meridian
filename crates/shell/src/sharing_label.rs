//! The "you are sharing" label (D69, your answer): a small pill at the top
//! centre, just under the top bar (the bar itself is unchanged), shown
//! while an app sees your screen or one window:
//! **● Sharing your screen with Brave  [Stop]**.
//!
//! `meridian-shell sharing --app ID --what screen|window`, started by the
//! portal when sharing starts and closed by it when sharing ends.
//! **Stop** exits with 0: the portal then ends the sharing for the app.

use iced::widget::{button, container, row, text, Space};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Task, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;

use crate::style::Look;
use meridian_config::words::{t, tf};

const WIDTH: u32 = 420;
const HEIGHT: u32 = 48;
/// Space between the top bar and the label.
const GAP: i32 = 6;

struct Label {
    look: Look,
    line: String,
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    Stop,
}

/// The words on the label.
pub fn line(app: Option<&str>, what: &str) -> String {
    let thing = if what == "window" {
        t("a window")
    } else {
        t("your screen")
    };
    match app {
        Some(app) => tf("Sharing {thing} with {app}", &[("thing", &thing), ("app", &app)]),
        None => tf("Sharing {thing}", &[("thing", &thing)]),
    }
}

fn update(_: &mut Label, message: Message) -> Task<Message> {
    match message {
        Message::Stop => iced::exit(),
        _ => Task::none(),
    }
}

fn view(label: &Label) -> Element<'_, Message> {
    let look = label.look;
    let bold = Font {
        weight: iced::font::Weight::Bold,
        ..look.font
    };
    // The red dot: "something is being recorded" in most apps.
    let dot =
        container(Space::new().width(10).height(10)).style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.red)),
            border: Border {
                radius: 5.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let content = row![
        dot,
        text(label.line.clone())
            .size(13)
            .font(bold)
            .color(look.text),
        Space::new().width(Length::Fill),
        button(text(t("Stop")).size(13).font(bold))
            .padding(iced::Padding::from([5, 14]))
            .style(look.primary())
            .on_press(Message::Stop),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    container(content)
        .padding(iced::Padding::from([0, 14]))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::Center)
        .style(look.card())
        .into()
}

pub fn run(args: &[String]) -> anyhow::Result<()> {
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let app = value("--app").and_then(|id| crate::share::app_name(&id));
    let what = value("--what").unwrap_or_else(|| "screen".into());
    let look = Look::load();
    let line = line(app.as_deref(), &what);
    let top = i32::try_from(look.bar_height).unwrap_or(32) + GAP;
    iced_layershell::application(
        move || Label {
            look,
            line: line.clone(),
        },
        || "meridian-sharing".to_owned(),
        update,
        view,
    )
    .style(|_: &Label, _: &Theme| iced::theme::Style {
        // The pill has rounded corners; outside them is see-through.
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Label| Theme::Dark)
    .settings(Settings {
        layer_settings: LayerShellSettings {
            // Top only: centred left to right, under the bar.
            anchor: Anchor::Top,
            // Above full-screen windows too, so it can't be hidden.
            layer: Layer::Overlay,
            exclusive_zone: 0,
            size: Some((WIDTH, HEIGHT)),
            margin: (top, 0, 0, 0),
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode: StartMode::Active,
            ..LayerShellSettings::default()
        },
        default_font: crate::style::font(),
        ..Settings::default()
    })
    .run()
    .map_err(|e| anyhow::anyhow!("sharing label: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_label_says_what_is_shared_and_with_whom() {
        assert_eq!(
            line(Some("Brave"), "screen"),
            "Sharing your screen with Brave"
        );
        assert_eq!(line(Some("Zoom"), "window"), "Sharing a window with Zoom");
        assert_eq!(line(None, "screen"), "Sharing your screen");
    }
}
