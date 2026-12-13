//! Notification cards (Milestone 9 part 1): a new notification shows for a
//! few seconds as a card under the top bar on the right. Started by the
//! notifications service (systemd unit meridian-cards.service) when there is
//! a card to show; ends by itself once no cards are left. Clicking a card
//! does what the app offers (and closes it); ✕ just closes the card. A card
//! can also have up to two buttons (Milestone 16: "Restart now" / "Later").

use std::time::Duration;

use futures_util::StreamExt;
use iced::widget::{button, column, container, image, row, text, Column, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use iced_layershell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_layershell::settings::{LayerShellSettings, Settings, StartMode};
use iced_layershell::to_layer_message;

use crate::style::Look;
use crate::symbols::{self, Symbol};

const W: u32 = 340;
const CARD_H: u32 = 78;
/// Extra height for a card's row of buttons.
const BUTTONS_H: u32 = 38;
const GAP: u32 = 8;
/// At most this many cards at once (the newest).
const MAX: usize = 4;
const NAME: &str = "org.meridian.Settings";
const PATH: &str = "/org/meridian/Notifications";
const IFACE: &str = "org.meridian.Notifications1";

type NoteRow = (u32, String, String, String, u64, String, bool);
/// A card's buttons: (action key, label).
type Buttons = Vec<(String, String)>;

struct Cards {
    look: Look,
    cards: Vec<(NoteRow, Buttons)>,
    /// Polls without any card in a row; ends the program after a few.
    empty_polls: u8,
    height: u32,
    /// When to look again (D100): when the next card runs out, in ms from
    /// the last look, with a count so the same wait starts afresh.
    wake: (u64, u64),
}

#[to_layer_message]
#[derive(Debug, Clone)]
enum Message {
    /// The cards, and the time until the first runs out (ms).
    Loaded(Vec<(NoteRow, Buttons)>, Option<u64>),
    Poll,
    Activate(u32),
    Press(u32, String),
    Hide(u32),
    Nothing,
}

async fn load() -> (Vec<(NoteRow, Buttons)>, Option<u64>) {
    let result = async {
        let conn = zbus::Connection::session().await?;
        let cards: Vec<(NoteRow, u64)> = conn
            .call_method(Some(NAME), PATH, Some(IFACE), "Cards", &())
            .await?
            .body()
            .deserialize()?;
        // Older services have no buttons: none then.
        let buttons: Vec<(u32, Buttons)> = match conn
            .call_method(Some(NAME), PATH, Some(IFACE), "CardButtons", &())
            .await
        {
            Ok(reply) => reply.body().deserialize().unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        let first_out = cards.iter().map(|(_, left)| *left).min();
        zbus::Result::Ok((
            cards
                .into_iter()
                .map(|(r, _)| {
                    let b = buttons
                        .iter()
                        .find(|(id, _)| *id == r.0)
                        .map(|(_, b)| b.clone())
                        .unwrap_or_default();
                    (r, b)
                })
                .collect(),
            first_out,
        ))
    }
    .await;
    result.unwrap_or_default()
}

/// Waits `wake.1` ms, then asks for a fresh look (D100: one timer for the
/// next card to run out, not a look twice a second).
fn wake_up(wake: &(u64, u64)) -> impl futures_util::Stream<Item = Message> {
    let ms = wake.1;
    futures_util::stream::once(async move {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        Message::Poll
    })
}

async fn press(id: u32, key: String) {
    let result = async {
        let conn = zbus::Connection::session().await?;
        conn.call_method(Some(NAME), PATH, Some(IFACE), "Press", &(id, key))
            .await?;
        zbus::Result::Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!("Press: {err}");
    }
}

async fn call(method: &'static str, id: u32) {
    let result = async {
        let conn = zbus::Connection::session().await?;
        conn.call_method(Some(NAME), PATH, Some(IFACE), method, &(id,))
            .await?;
        zbus::Result::Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!("{method}: {err}");
    }
}

fn changes() -> impl futures_util::Stream<Item = Message> {
    iced::stream::channel(8, async |mut out| {
        let Ok(conn) = zbus::Connection::session().await else {
            return;
        };
        let Ok(rule) = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(IFACE)
            .map(|b| b.build())
        else {
            return;
        };
        let Ok(mut stream) = zbus::MessageStream::for_match_rule(rule, &conn, Some(16)).await
        else {
            return;
        };
        while stream.next().await.is_some() {
            let _ = out.try_send(Message::Poll);
        }
    })
}

/// The surface's height for cards, each given as "has buttons".
fn height_for(cards: &[bool]) -> u32 {
    let shown = &cards[..cards.len().min(MAX)];
    if shown.is_empty() {
        return CARD_H;
    }
    let n = u32::try_from(shown.len()).unwrap_or(1);
    let with_buttons = u32::try_from(shown.iter().filter(|b| **b).count()).unwrap_or(0);
    n * CARD_H + with_buttons * BUTTONS_H + (n - 1) * GAP
}

fn update(c: &mut Cards, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(cards, first_out) => {
            c.cards = cards.into_iter().take(MAX).collect();
            // Look again when the first card runs out (a little after), or
            // soon when none is left (to end after a few empty looks).
            c.wake = (c.wake.0 + 1, first_out.map_or(500, |ms| ms + 50));
            if c.cards.is_empty() {
                c.empty_polls += 1;
                // Nothing left for a moment: done.
                if c.empty_polls >= 3 {
                    return iced::exit();
                }
            } else {
                c.empty_polls = 0;
            }
            let shape: Vec<bool> = c.cards.iter().map(|(_, b)| !b.is_empty()).collect();
            let h = height_for(&shape);
            if h != c.height {
                c.height = h;
                return Task::done(Message::SizeChange((W, h)));
            }
        }
        Message::Poll => {
            return Task::perform(load(), |(cards, first)| Message::Loaded(cards, first))
        }
        Message::Press(id, key) => {
            c.cards.retain(|(r, _)| r.0 != id);
            return Task::perform(press(id, key), |()| Message::Poll);
        }
        Message::Activate(id) => {
            c.cards.retain(|(r, _)| r.0 != id);
            return Task::perform(call("Activate", id), |()| Message::Poll);
        }
        Message::Hide(id) => {
            c.cards.retain(|(r, _)| r.0 != id);
            return Task::perform(call("HideCard", id), |()| Message::Poll);
        }
        _ => {}
    }
    Task::none()
}

fn card<'a>(look: Look, r: &'a NoteRow, buttons: &'a Buttons) -> Element<'a, Message> {
    let (id, app, summary, body, _, _, _) = r;
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::DEFAULT
    };
    let close = button(
        image(symbols::handle(
            Symbol::Close,
            12,
            crate::style::rgb(look.text_2),
        ))
        .width(12)
        .height(12),
    )
    .padding(4)
    .style(move |_, status| button::Style {
        background: (status == button::Status::Hovered)
            .then_some(Background::Color(Color { a: 0.1, ..look.ink })),
        border: Border {
            radius: 5.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    })
    .on_press(Message::Hide(*id));
    let mut lines = Column::new()
        .spacing(3)
        .push(
            row![
                text(app.clone()).size(11).color(look.text_2),
                Space::new().width(Length::Fill),
                close
            ]
            .align_y(Alignment::Center),
        )
        .push(text(summary.clone()).size(13).font(bold));
    if !body.is_empty() {
        lines = lines.push(
            text(crate::desktop_menu::one_line(body, 48))
                .size(12)
                .color(look.text_2),
        );
    }
    if !buttons.is_empty() {
        let mut row_of = iced::widget::Row::new()
            .spacing(8)
            .push(Space::new().width(Length::Fill));
        // The last button is the main one (accent), like dialogs.
        let last = buttons.len() - 1;
        for (i, (key, label)) in buttons.iter().enumerate() {
            let main = i == last;
            row_of = row_of.push(
                button(text(label.clone()).size(12))
                    .padding(iced::Padding::from([5, 12]))
                    .style(move |_, status| {
                        let hover = status == button::Status::Hovered;
                        button::Style {
                            background: Some(Background::Color(if main {
                                if hover {
                                    meridian_shell::style::over(Color::WHITE, 0.12, look.accent)
                                } else {
                                    look.accent
                                }
                            } else {
                                Color {
                                    a: if hover { 0.18 } else { 0.1 },
                                    ..look.ink
                                }
                            })),
                            text_color: if main { look.on_accent } else { look.text },
                            border: Border {
                                radius: (look.radius * 0.6).into(),
                                ..Border::default()
                            },
                            ..button::Style::default()
                        }
                    })
                    .on_press(Message::Press(*id, key.clone())),
            );
        }
        lines = lines.push(Space::new().height(Length::Fill)).push(row_of);
    }
    let height = if buttons.is_empty() {
        CARD_H
    } else {
        CARD_H + BUTTONS_H
    };
    button(lines)
        .width(Length::Fill)
        .height(height as f32)
        .padding(iced::Padding::from([8, 12]))
        .style(move |_, status| button::Style {
            // Depth, and an accent-tinted hover (the visual pass, D29).
            background: Some(if status == button::Status::Hovered {
                Background::Color(meridian_shell::style::over(
                    look.accent,
                    0.18,
                    meridian_shell::style::solid(look.surface),
                ))
            } else {
                look.depth()
            }),
            text_color: look.text,
            border: Border {
                color: Color {
                    a: 0.45,
                    ..look.accent
                },
                width: 1.0,
                radius: look.radius.into(),
            },
            ..button::Style::default()
        })
        .on_press(Message::Activate(*id))
        .into()
}

fn view(c: &Cards) -> Element<'_, Message> {
    let mut col = column![].spacing(GAP as f32);
    for (r, b) in &c.cards {
        col = col.push(card(c.look, r, b));
    }
    container(col).width(Length::Fill).into()
}

fn subscription(c: &Cards) -> Subscription<Message> {
    Subscription::batch([
        Subscription::run(changes),
        // Cards run out of time: look again when the first one does.
        Subscription::run_with(c.wake, wake_up),
    ])
}

pub fn run() -> anyhow::Result<()> {
    let look = Look::load();
    let rtl = crate::style::is_rtl();
    // Right-to-left languages: on the left, mirroring the bar.
    let side = if rtl { Anchor::Left } else { Anchor::Right };
    let margin = (look.bar_bottom as i32 + 8, 8, 0, 8);
    iced_layershell::application(
        move || {
            (
                Cards {
                    look,
                    cards: Vec::new(),
                    empty_polls: 0,
                    height: CARD_H,
                    wake: (0, 500),
                },
                Task::perform(load(), |(cards, first)| Message::Loaded(cards, first)),
            )
        },
        || "meridian-notification-cards".to_owned(),
        update,
        view,
    )
    .style(|_: &Cards, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .theme(|_: &Cards| Theme::Dark)
    .subscription(subscription)
    .settings(Settings {
        layer_settings: LayerShellSettings {
            anchor: Anchor::Top | side,
            layer: Layer::Overlay,
            exclusive_zone: 0,
            size: Some((W, CARD_H)),
            margin,
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode: StartMode::Active,
            ..LayerShellSettings::default()
        },
        default_font: crate::style::font(),
        ..Settings::default()
    })
    .run()
    .map_err(|e| anyhow::anyhow!("cards: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_surface_fits_the_cards() {
        assert_eq!(height_for(&[]), CARD_H);
        assert_eq!(height_for(&[false]), CARD_H);
        assert_eq!(height_for(&[false, false]), 2 * CARD_H + GAP);
        assert_eq!(height_for(&[false; 9]), 4 * CARD_H + 3 * GAP);
        // A card with buttons is taller.
        assert_eq!(height_for(&[true, false]), 2 * CARD_H + BUTTONS_H + GAP);
    }
}
