//! The Language and Keyboard pages.

use super::*;
use iced::widget::column;

pub(super) fn locale_choices<'a>(a: &'a App, now: &str, pick: fn(String) -> Message) -> El<'a> {
    let items = a
        .language
        .locales
        .iter()
        .map(|l| {
            (
                settings_sys::locale_label(l).to_string(),
                l == now,
                Some(pick(l.clone())),
            )
        })
        .collect();
    segments(a.look, items)
}

pub(super) fn language_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let lang = &a.language;
    let formats = if lang.formats.is_empty() {
        lang.language.as_str()
    } else {
        lang.formats.as_str()
    };
    vec![
        heading(look, "Language"),
        card(
            look,
            vec![
                column![
                    text("Language").size(14).color(look.text),
                    note_text(look, "Right-to-left languages turn the desktop around. Changes apply right away; apps already open switch when you open them again."),
                    locale_choices(a, &lang.language, Message::LanguagePick),
                ]
                .spacing(6)
                .into(),
                column![
                    text("Formats").size(14).color(look.text),
                    note_text(look, "Dates, numbers, money and measurements."),
                    locale_choices(a, formats, Message::FormatsPick),
                ]
                .spacing(6)
                .into(),
            ],
        ),
        heading(look, "Keyboard layouts"),
        card(look, vec![layouts_block(a)]),
    ]
}

pub(super) fn layouts_block(a: &App) -> El<'_> {
    let look = a.look;
    let current: Vec<&str> = a
        .language
        .layouts
        .split(',')
        .filter(|s| !s.is_empty())
        .collect();
    let in_use: Vec<(String, bool, Option<Message>)> = current
        .iter()
        .map(|l| {
            (
                format!("{l}  \u{2715}"),
                false,
                (current.len() > 1).then(|| Message::Layout((*l).to_string())),
            )
        })
        .collect();
    column![
        text("In use").size(14).color(look.text),
        note_text(look, "Changes apply right away."),
        if in_use.is_empty() {
            note_text(look, "us")
        } else {
            segments(look, in_use)
        },
        picker(
            look,
            &a.layout_query,
            Message::LayoutQuery,
            "Add a layout (for example fr or de)",
            &a.language.all_layouts,
            &current,
            Message::Layout,
        ),
    ]
    .spacing(6)
    .into()
}

pub(super) fn keyboard_page(a: &App) -> Vec<El<'_>> {
    let look = a.look;
    let style = a.text("switcher", "style");
    vec![
        heading(look, "Keyboard layouts"),
        card(look, vec![layouts_block(a)]),
        heading(look, "Window switcher"),
        card(
            look,
            vec![
                line(
                    a,
                    "Shown",
                    Some("The switcher is always on.".into()),
                    text("Always on").size(13).color(look.text_2).into(),
                ),
                setting_line(
                    a,
                    "switcher",
                    "style",
                    "Style",
                    None,
                    segments(
                        look,
                        vec![
                            (
                                "Icons".into(),
                                style == "icons",
                                Some(Message::Set("switcher", "style", quoted("icons"))),
                            ),
                            (
                                "List".into(),
                                style == "list",
                                Some(Message::Set("switcher", "style", quoted("list"))),
                            ),
                        ],
                    ),
                ),
                line(
                    a,
                    "Colors",
                    Some("Button and border colors are in Appearance Studio.".into()),
                    small_button(look, "Open", Some(Message::OpenAppearance)),
                ),
            ],
        ),
        heading(look, "Shortcuts"),
        card(
            look,
            vec![line(
                a,
                "Keyboard shortcuts",
                None,
                small_button(look, "Open Shortcuts", Some(Message::OpenShortcuts)),
            )],
        ),
    ]
}
