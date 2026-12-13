//! The pieces every page is made of: headings, cards, lines, switches,
//! buttons.

use super::*;
use meridian_config::words::{t, tf};

pub(super) fn bold() -> Font {
    Font {
        weight: iced::font::Weight::Bold,
        ..Font::DEFAULT
    }
}

pub(super) type El<'a> = Element<'a, Message>;

pub(super) fn heading(look: Look, label: &str) -> El<'_> {
    container(text(label).size(14).font(bold()).color(look.text))
        .padding(iced::Padding::from([16, 0]).bottom(6))
        .into()
}

/// A card holding rows, with lines between them.
pub(super) fn card<'a>(look: Look, rows: Vec<El<'a>>) -> El<'a> {
    let mut col = Column::new();
    let n = rows.len();
    for (i, r) in rows.into_iter().enumerate() {
        col = col.push(container(r).padding([10, 14]).width(Length::Fill));
        if i + 1 < n {
            col = col.push(container(Space::new()).width(Length::Fill).height(1).style(
                move |_: &Theme| container::Style {
                    background: Some(Background::Color(look.line)),
                    ..container::Style::default()
                },
            ));
        }
    }
    container(col).width(Length::Fill).style(look.card()).into()
}

/// The padlock and "Managed" (organization computers only).
pub(super) fn managed_badge(look: Look) -> El<'static> {
    row![
        image(symbols::handle(
            Symbol::Padlock,
            14,
            meridian_shell::style::rgb(look.text_2)
        ))
        .width(14)
        .height(14),
        text(t("Managed")).size(12).color(look.text_2)
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .into()
}

/// A row: a label (and a line of explanation) with a control at the end.
pub(super) fn line<'a>(a: &App, label: &'a str, explain: Option<String>, control: El<'a>) -> El<'a> {
    let look = a.look;
    let mut words = Column::new()
        .spacing(2)
        .push(text(label).size(14).color(look.text));
    if let Some(e) = explain {
        words = words.push(text(e).size(12).color(look.text_2));
    }
    let mut items: Vec<El<'a>> = vec![container(words).width(Length::Fill).into(), control];
    if a.rtl {
        items.reverse();
    }
    Row::with_children(items)
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
}

/// A row whose control IT may have locked: the control, or "Managed".
pub(super) fn setting_line<'a>(
    a: &App,
    section: &str,
    key: &str,
    label: &'a str,
    explain: Option<String>,
    control: El<'a>,
) -> El<'a> {
    if a.managed(section, key) {
        line(a, label, explain, managed_badge(a.look))
    } else {
        line(a, label, explain, control)
    }
}

/// Side-by-side choices; the chosen one is filled with the accent.
pub(super) fn segments<'a>(look: Look, items: Vec<(String, bool, Option<Message>)>) -> El<'a> {
    let mut r = Row::new().spacing(4);
    for (label, chosen, press) in items {
        r = r.push(
            button(text(label).size(13))
                .padding([5, 12])
                .style(if chosen {
                    Box::new(look.primary()) as Box<dyn Fn(&Theme, button::Status) -> button::Style>
                } else {
                    Box::new(look.secondary())
                })
                // The chosen one stays pressable (choosing it again changes
                // nothing), so it is not drawn faded like an unavailable one.
                .on_press_maybe(press),
        );
    }
    r.wrap().into()
}

/// On and Off.
pub(super) fn switch<'a>(look: Look, on: bool, section: &'static str, key: &'static str) -> El<'a> {
    segments(
        look,
        vec![
            (
                t("On").into(),
                on,
                Some(Message::Set(section, key, "true".into())),
            ),
            (
                t("Off").into(),
                !on,
                Some(Message::Set(section, key, "false".into())),
            ),
        ],
    )
}

/// Minute choices (0 = never), with IT's maximum respected.
pub(super) fn minutes<'a>(
    a: &App,
    section: &'static str,
    key: &'static str,
    choices: &[i64],
    never: bool,
) -> El<'a> {
    let now = a.number(section, key);
    let limit = a.limit(section, key);
    let mut items: Vec<(String, bool, Option<Message>)> = choices
        .iter()
        .map(|m| {
            let allowed = limit.is_none_or(|l| *m <= l);
            (
                if *m >= 60 {
                    tf("{n} h", &[("n", &(m / 60))])
                } else {
                    tf("{n} min", &[("n", &m)])
                },
                now == *m,
                allowed.then(|| Message::Set(section, key, m.to_string())),
            )
        })
        .collect();
    if never && limit.is_none() {
        items.push((
            t("Never").into(),
            now == 0,
            Some(Message::Set(section, key, "0".into())),
        ));
    }
    segments(a.look, items)
}

pub(super) fn small_button<'a>(look: Look, label: &'a str, press: Option<Message>) -> El<'a> {
    button(text(label).size(13))
        .padding([5, 12])
        .style(look.secondary())
        .on_press_maybe(press)
        .into()
}

pub(super) fn primary_button<'a>(look: Look, label: &'a str, press: Option<Message>) -> El<'a> {
    button(text(label).size(13))
        .padding([6, 14])
        .style(look.primary())
        .on_press_maybe(press)
        .into()
}

pub(super) fn note_text(look: Look, s: impl Into<String>) -> El<'static> {
    text(s.into()).size(12).color(look.text_2).into()
}

pub(super) fn input<'a>(
    look: Look,
    hint: &str,
    value: &str,
    on: fn(String) -> Message,
) -> iced::widget::TextInput<'a, Message> {
    let _ = look;
    text_input(hint, value).on_input(on).padding(8).size(14)
}
