//! The big media panel's Watching view (D105, step 5), like your picture:
//! the film fills the panel under the tabs (the compositor draws it there,
//! see the compositor's video.rs; this view leaves that part see-through),
//! the title at the top left, and a glass deck at the bottom: the seek
//! bar, play/pause, −10 s / +10 s, the time, the volume, subtitles (CC)
//! and the speed (1×, 1.25×, 1.5×, 2×). A click on the picture pauses or
//! plays.
//!
//! Step 7: the button at the deck's end makes it **full screen** (the film
//! over everything, the top bar too; the title and the deck fade after a
//! few seconds without the mouse moving, and come back when it moves;
//! Escape or the same button leaves). **PiP** (top right) puts the film in
//! a small picture in the screen's corner and closes the panel; a click on
//! that picture opens the panel again.

use iced::widget::{button, column, container, mouse_area, row, slider, stack, text, Space};
use iced::{Alignment, Color, Element, Length, Theme};
use meridian_config::words::t;
use meridian_shell::mpris::{self, Status, Track};

use crate::media_full::Message;
use crate::style::Look;
use crate::symbols::{self, Symbol};

/// The video panel's size (a little bigger than music's, as in the spec).
pub(crate) const W: f32 = 660.0;
pub(crate) const H: f32 = 364.0;

/// The speeds the button goes through.
const SPEEDS: [f64; 4] = [1.0, 1.25, 1.5, 2.0];

/// What mpv says about the film (asked when it changes).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Film {
    /// "1080p", "4K"...
    pub(crate) quality: String,
    /// "MKV", "MP4"...
    pub(crate) kind: String,
    pub(crate) speed: f64,
    pub(crate) has_subtitles: bool,
    pub(crate) subtitles_on: bool,
}

impl Default for Film {
    fn default() -> Film {
        Film {
            quality: String::new(),
            kind: String::new(),
            // Normal speed until mpv says otherwise.
            speed: 1.0,
            has_subtitles: false,
            subtitles_on: true,
        }
    }
}

/// "4K" for 2160 lines, "1080p" for 1080...
pub(crate) fn quality(height: i64) -> String {
    match height {
        h if h >= 2000 => "4K".into(),
        h if h >= 1400 => "1440p".into(),
        h if h > 0 => format!("{h}p"),
        _ => String::new(),
    }
}

/// The next speed after `now`.
pub(crate) fn next_speed(now: f64) -> f64 {
    SPEEDS
        .iter()
        .copied()
        .find(|s| *s > now + 0.01)
        .unwrap_or(SPEEDS[0])
}

/// "1×", "1.25×".
fn speed_text(speed: f64) -> String {
    let s = format!("{speed:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s}×")
}

/// Asks mpv about the film (blocking; quick).
pub(crate) fn read_film() -> Film {
    use meridian_shell::player::command;
    let get = |name: &str| command(serde_json::json!(["get_property", name]));
    let height = get("height").and_then(|v| v.as_i64()).unwrap_or(0);
    let kind = get("path")
        .and_then(|v| v.as_str().map(str::to_string))
        .and_then(|p| {
            std::path::Path::new(&p)
                .extension()
                .map(|e| e.to_string_lossy().to_uppercase())
        })
        .unwrap_or_default();
    let has_subtitles = get("track-list").is_some_and(|v| {
        v.as_array().is_some_and(|tracks| {
            tracks
                .iter()
                .any(|t| t.get("type").and_then(|k| k.as_str()) == Some("sub"))
        })
    });
    Film {
        quality: quality(height),
        kind,
        speed: get("speed").and_then(|v| v.as_f64()).unwrap_or(1.0),
        has_subtitles,
        subtitles_on: get("sub-visibility").and_then(|v| v.as_bool()).unwrap_or(true),
    }
}

/// One connection and one turn at a time, so what the panel tells the
/// compositor arrives in the order it was told (a "hide" must never
/// overtake the "show here" after it).
static TALK: tokio::sync::Mutex<Option<zbus::Connection>> = tokio::sync::Mutex::const_new(None);

/// Where the film shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Show {
    /// Nowhere (its sound carries on).
    Hidden,
    /// A box in the panel (x, y, width, height in the panel's points).
    Area(i32, i32, i32, i32),
    /// The whole screen.
    Full,
    /// The screen's corner, without the panel.
    Pip,
}

/// Tells the compositor where the film shows. The panel always says it
/// once when it opens (its first answer), so nothing from before lingers.
pub(crate) async fn show_at(show: Show) {
    let mut talk = TALK.lock().await;
    if talk.is_none() {
        *talk = zbus::Connection::session().await.ok();
    }
    let Some(conn) = talk.as_ref() else {
        return;
    };
    let (service, path, interface) = (
        "org.meridian.Compositor",
        "/org/meridian/Desktops",
        "org.meridian.Desktops1",
    );
    let call = |method: &'static str| conn.call_method(Some(service), path, Some(interface), method, &());
    let result = match show {
        Show::Area(x, y, w, h) => {
            conn.call_method(Some(service), path, Some(interface), "VideoArea", &(x, y, w, h, false))
                .await
        }
        Show::Full => {
            conn.call_method(Some(service), path, Some(interface), "VideoArea", &(0, 0, 0, 0, true))
                .await
        }
        Show::Hidden => call("HideVideo").await,
        Show::Pip => call("VideoPip").await,
    };
    if let Err(e) = result {
        tracing::warn!("video area: {e}");
    }
}

fn glass_button<'a>(label: Element<'a, Message>, press: Message) -> Element<'a, Message> {
    button(label)
        .padding([3, 7])
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(iced::Background::Color(Color { a: 0.14, ..Color::WHITE })),
            border: iced::Border {
                radius: 7.0.into(),
                ..iced::Border::default()
            },
            text_color: Color::WHITE,
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

/// The Watching view (below the tabs).
pub(crate) fn view<'a>(
    look: Look,
    track: &'a Track,
    film: &Film,
    position: i64,
    scrub: Option<f32>,
    full: bool,
    show_controls: bool,
) -> Element<'a, Message> {
    let mono = iced::Font::MONOSPACE;
    let white = Color::WHITE;
    let soft = Color { a: 0.75, ..white };
    let shade = |top: bool| {
        // A soft dark fade, so the words stay readable over any film.
        move |_: &Theme| {
            let (a, b) = (Color { a: 0.55, ..Color::BLACK }, Color::TRANSPARENT);
            let (from, to) = if top { (a, b) } else { (b, a) };
            container::Style {
                background: Some(iced::Background::Gradient(iced::Gradient::Linear(
                    iced::gradient::Linear::new(std::f32::consts::PI)
                        .add_stop(0.0, from)
                        .add_stop(1.0, to),
                ))),
                ..container::Style::default()
            }
        }
    };
    let pip = button(
        row![
            iced::widget::image(symbols::handle(Symbol::Screen, 12, (255, 255, 255)))
                .width(12)
                .height(12),
            text("PiP").size(11).color(white),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([3, 9])
    .style(|_, status| button::Style {
        background: Some(iced::Background::Color(Color {
            a: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                0.25
            } else {
                0.12
            },
            ..Color::WHITE
        })),
        border: iced::Border {
            radius: 11.0.into(),
            color: Color { a: 0.3, ..Color::WHITE },
            width: 1.0,
        },
        ..button::Style::default()
    })
    .on_press(Message::Pip);
    let title = container(
        row![
            text(track.title.clone())
                .size(14)
                .font(iced::Font {
                    weight: iced::font::Weight::Semibold,
                    ..crate::style::font()
                })
                .color(white)
                .wrapping(iced::widget::text::Wrapping::None)
                .width(Length::Fill),
            pip,
        ]
        .align_y(Alignment::Center),
    )
    .padding([12, 16])
    .width(Length::Fill)
    .style(shade(true));

    let played = if track.length > 0 {
        (position as f64 / track.length as f64) as f32
    } else {
        0.0
    };
    let seek = slider(0.0_f32..=1.0, scrub.unwrap_or(played), Message::Scrub)
        .step(0.001_f32)
        .on_release(Message::ScrubDone)
        .style(crate::sound_panel::slider_style(look));
    let playing = track.status == Status::Playing;
    let play = button(
        container(
            iced::widget::image(symbols::handle(
                if playing { Symbol::Pause } else { Symbol::Play },
                14,
                (20, 20, 24),
            ))
            .width(14)
            .height(14),
        )
        .center(Length::Fill),
    )
    .width(28)
    .height(28)
    .padding(0)
    .style(|_, _| button::Style {
        background: Some(iced::Background::Color(Color::WHITE)),
        border: iced::Border {
            radius: 14.0.into(),
            ..iced::Border::default()
        },
        ..button::Style::default()
    })
    .on_press(Message::PlayPause);
    let shown = scrub.map_or(position, |f| (f64::from(f) * track.length as f64) as i64);
    let time = text(format!(
        "{} / {}",
        mpris::time_text(shown),
        mpris::time_text(track.length)
    ))
    .size(11)
    .font(mono)
    .color(soft);
    let skip = |label: &str, by: i32| {
        glass_button(
            text(label.to_string()).size(11).font(mono).color(soft).into(),
            Message::Skip(by),
        )
    };
    let mut right: Vec<Element<'a, Message>> = vec![slider(
        0.0_f32..=1.0,
        track.volume as f32,
        Message::Volume,
    )
    .step(0.01_f32)
    .width(70)
    .style(crate::sound_panel::slider_style(look))
    .into()];
    if film.has_subtitles {
        let on = film.subtitles_on;
        right.push(
            button(text("CC").size(10.5).font(mono).color(white))
                .padding([3, 6])
                .style(move |_, _| button::Style {
                    background: Some(iced::Background::Color(if on {
                        Color { a: 0.35, ..look.accent }
                    } else {
                        Color { a: 0.10, ..Color::WHITE }
                    })),
                    border: iced::Border {
                        radius: 5.0.into(),
                        color: if on { look.accent } else { Color::TRANSPARENT },
                        width: 1.0,
                    },
                    ..button::Style::default()
                })
                .on_press(Message::Subtitles)
                .into(),
        );
    }
    right.push(glass_button(
        text(speed_text(film.speed)).size(11).font(mono).color(soft).into(),
        Message::Speed,
    ));
    // Full screen, or back from it.
    right.push(glass_button(
        iced::widget::image(symbols::handle(
            if full { Symbol::Collapse } else { Symbol::Expand },
            14,
            (255, 255, 255),
        ))
        .width(14)
        .height(14)
        .into(),
        Message::FullScreen(!full),
    ));
    let controls = row![
        play,
        skip("−10s", -10),
        skip("+10s", 10),
        time,
        Space::new().width(Length::Fill),
        iced::widget::Row::with_children(right)
            .spacing(10)
            .align_y(Alignment::Center),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let deck = container(column![seek, controls].spacing(8))
        .padding([10, 14])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(iced::Background::Color(Color {
                a: 0.62,
                ..look.surface
            })),
            border: iced::Border {
                radius: 14.0.into(),
                color: Color { a: 0.18, ..Color::WHITE },
                width: 1.0,
            },
            ..container::Style::default()
        });
    let lower = container(deck).padding(12).width(Length::Fill).style(shade(false));
    stack![
        // The picture itself (drawn by the compositor under this see-
        // through part): a click pauses or plays.
        mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(Message::PlayPause),
        if show_controls {
            Element::from(column![title, Space::new().height(Length::Fill), lower])
        } else {
            // Full screen and the mouse resting: only the film.
            Element::from(Space::new().width(Length::Fill).height(Length::Fill))
        },
    ]
    .into()
}

/// The badge in the tab strip: "1080p · MKV".
pub(crate) fn badge(film: &Film) -> String {
    match (film.quality.is_empty(), film.kind.is_empty()) {
        (false, false) => format!("{} · {}", film.quality, film.kind),
        (false, true) => film.quality.clone(),
        (true, false) => film.kind.clone(),
        (true, true) => String::new(),
    }
}

/// The label for the Watching tab.
pub(crate) fn tab_name() -> &'static str {
    t("Watching")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn films_are_named_like_the_picture() {
        assert_eq!(quality(2160), "4K");
        assert_eq!(quality(1080), "1080p");
        assert_eq!(quality(0), "");
        let film = Film {
            quality: "1080p".into(),
            kind: "MKV".into(),
            ..Film::default()
        };
        assert_eq!(badge(&film), "1080p · MKV");
    }

    #[test]
    fn the_speed_button_goes_round() {
        assert_eq!(next_speed(1.0), 1.25);
        assert_eq!(next_speed(1.5), 2.0);
        assert_eq!(next_speed(2.0), 1.0);
        assert_eq!(speed_text(1.0), "1×");
        assert_eq!(speed_text(1.25), "1.25×");
        assert_eq!(speed_text(1.5), "1.5×");
    }
}
