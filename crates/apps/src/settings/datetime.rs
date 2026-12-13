//! The Date & Time page.

use super::*;
use iced::widget::column;
use meridian_config::words::t;

/// A searchable list: the first matches as buttons.
pub(super) fn picker<'a>(
    look: Look,
    query: &str,
    on_query: fn(String) -> Message,
    hint: &str,
    all: &'a [String],
    chosen: &[&str],
    pick: fn(String) -> Message,
) -> El<'a> {
    let q = query.trim().to_lowercase();
    let mut col = Column::new()
        .spacing(6)
        .push(input(look, hint, query, on_query));
    if !q.is_empty() {
        let found: Vec<(String, bool, Option<Message>)> = all
            .iter()
            .filter(|z| z.to_lowercase().contains(&q))
            .take(12)
            .map(|z| {
                (
                    z.clone(),
                    chosen.contains(&z.as_str()),
                    Some(pick(z.clone())),
                )
            })
            .collect();
        col = col.push(if found.is_empty() {
            note_text(look, t("Nothing matches."))
        } else {
            segments(look, found)
        });
    }
    col.into()
}

pub(super) fn datetime_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let h24 = a.flag("datetime", "clock_24h");
    vec![
        heading(look, t("Time")),
        card(
            look,
            vec![
                line(
                    a,
                    t("Set the time automatically"),
                    Some(t("From the internet.").into()),
                    segments(
                        look,
                        vec![
                            (
                                t("On").into(),
                                a.clock.automatic,
                                Some(Message::Automatic(true)),
                            ),
                            (
                                t("Off").into(),
                                !a.clock.automatic,
                                Some(Message::Automatic(false)),
                            ),
                        ],
                    ),
                ),
                column![
                    line(
                        a,
                        t("Time zone"),
                        None,
                        text(if a.clock.timezone.is_empty() {
                            "\u{2026}".to_string()
                        } else {
                            a.clock.timezone.replace('_', " ")
                        })
                        .size(14)
                        .color(look.text_2)
                        .into(),
                    ),
                    picker(
                        look,
                        &a.zone_query,
                        Message::ZoneQuery,
                        t("Search for a city or region"),
                        &a.clock.zones,
                        &[a.clock.timezone.as_str()],
                        Message::Zone,
                    ),
                ]
                .spacing(8)
                .into(),
                setting_line(
                    a,
                    "datetime",
                    "clock_24h",
                    t("24-hour clock"),
                    Some(if h24 {
                        "14:05".into()
                    } else {
                        "2:05 PM".into()
                    }),
                    switch(look, h24, "datetime", "clock_24h"),
                ),
            ],
        ),
    ]
}
