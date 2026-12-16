//! The form for adding or changing a shortcut.

use super::*;
use iced::widget::column;
use meridian_config::words::{t, tf};

pub(super) fn segment<'a>(look: Look, label: &'a str, on: bool, press: Message) -> Element<'a, Message> {
    button(text(label).size(13))
        .padding(iced::Padding::from([6, 14]))
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if on {
                Color {
                    a: 0.22,
                    ..look.accent
                }
            } else if status == button::Status::Hovered {
                look.surface_3
            } else {
                look.surface_2
            })),
            text_color: look.text,
            border: Border {
                color: if on { look.accent } else { look.line },
                width: 1.0,
                radius: 6.0.into(),
            },
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

pub(super) fn pick_row<'a>(
    look: Look,
    on: bool,
    content: Element<'a, Message>,
    press: Message,
) -> Element<'a, Message> {
    button(content)
        .width(Length::Fill)
        .padding(iced::Padding::from([5, 8]))
        .style(move |_, status| button::Style {
            background: (on || status == button::Status::Hovered).then_some(Background::Color(
                if on {
                    Color {
                        a: 0.18,
                        ..look.accent
                    }
                } else {
                    Color {
                        a: 0.06,
                        ..look.ink
                    }
                },
            )),
            text_color: look.text,
            border: Border {
                radius: 5.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

pub(super) fn form_view<'a>(m: &'a App, form: &'a Form) -> Element<'a, Message> {
    let look = m.look;
    let label = |t: &'a str| -> Element<'a, Message> {
        container(text(t).size(13).color(look.text_2))
            .width(100)
            .into()
    };
    // Opens.
    let opens = row![
        label(t("Opens")),
        segment(
            look,
            t("App"),
            form.opens == Opens::App,
            Message::FormOpens(Opens::App)
        ),
        segment(
            look,
            t("File"),
            form.opens == Opens::File,
            Message::FormOpens(Opens::File)
        ),
        segment(
            look,
            t("Web page"),
            form.opens == Opens::Web,
            Message::FormOpens(Opens::Web)
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    // Which one.
    let filter_box = text_input(t("Filter…"), &form.filter)
        .on_input(Message::FormFilter)
        .size(13)
        .padding(6);
    let which: Element<'a, Message> = match form.opens {
        Opens::App => {
            let q = form.filter.trim().to_lowercase();
            let mut list = Column::new().spacing(2);
            for a in m
                .catalogue
                .iter()
                .filter(|a| q.is_empty() || a.name.to_lowercase().contains(&q))
            {
                let mut r = row![].spacing(10).align_y(Alignment::Center);
                if let Some(h) = m.tiles.get(&a.id) {
                    r = r.push(image(h.clone()).width(TILE as f32).height(TILE as f32));
                }
                r = r.push(text(a.name.clone()).size(13));
                list = list.push(pick_row(
                    look,
                    form.app.as_deref() == Some(a.id.as_str()),
                    r.into(),
                    Message::FormApp(a.id.clone()),
                ));
            }
            column![filter_box, meridian_shell::style::scroll(look, list).height(150)]
                .spacing(6)
                .into()
        }
        Opens::File => {
            let q = form.filter.trim().to_lowercase();
            let home = std::env::var("HOME").unwrap_or_default();
            let mut list = Column::new().spacing(2);
            let shown: Vec<&PathBuf> = m
                .files
                .iter()
                .filter(|p| q.is_empty() || p.to_string_lossy().to_lowercase().contains(&q))
                .take(200)
                .collect();
            if shown.is_empty() {
                list = list.push(
                    container(
                        text(t("No files in Documents, Downloads, Pictures, Music or Videos"))
                            .size(13)
                            .color(look.text_2),
                    )
                    .padding(8),
                );
            }
            for p in shown {
                let full = p.to_string_lossy();
                let short = full
                    .strip_prefix(&format!("{home}/"))
                    .unwrap_or(&full)
                    .to_string();
                list = list.push(pick_row(
                    look,
                    form.file.as_ref() == Some(p),
                    text(short).size(13).into(),
                    Message::FormFile(p.clone()),
                ));
            }
            column![filter_box, meridian_shell::style::scroll(look, list).height(150)]
                .spacing(6)
                .into()
        }
        Opens::Web => {
            let hint: Element<'a, Message> =
                if form.web.trim().is_empty() || web_address(&form.web).is_some() {
                    Space::new().height(0).into()
                } else {
                    text(t("Type a web address, like example.org"))
                        .size(12)
                        .color(look.text_2)
                        .into()
                };
            column![
                text_input("example.org", &form.web)
                    .on_input(Message::FormWeb)
                    .size(13)
                    .padding(6),
                hint
            ]
            .spacing(4)
            .into()
        }
    };
    let which = row![label(t("Which one")), container(which).width(Length::Fill)].spacing(8);
    // Keys.
    let recording = m.recording.as_ref().is_some_and(|(t, _)| *t == Target::New);
    let keys_label = form
        .keys
        .as_ref()
        .map_or_else(|| t("Choose keys").to_string(), ToString::to_string);
    let keys = row![
        label(t("Keys")),
        chip(
            look,
            keys_label,
            recording,
            Some(Message::Record(Target::New))
        )
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let ready = form.target().is_some() && form.keys.is_some();
    let name = form.target().map(|t| {
        let app_name = (form.opens == Opens::App).then(|| m.app_name(&t)).flatten();
        auto_name(form.opens, &t, app_name.as_deref())
    });
    let mut col = column![
        text(t("Add a shortcut")).size(15).font(bold()),
        opens,
        which,
        keys,
    ]
    .spacing(12);
    if let Some(n) = note_line(look, m.notes.get(&Target::New).map(|(n, _)| n)) {
        col = col.push(n);
    }
    let save_label = name.map_or_else(|| t("Save").to_string(), |n| tf("Save \"{n}\"", &[("n", &n)]));
    col = col.push(
        row![
            Space::new().width(Length::Fill),
            small_button(look, t("Cancel"), Some(Message::FormCancel)),
            button(text(save_label).size(13))
                .padding(iced::Padding::from([6, 14]))
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(if ready {
                        look.accent
                    } else {
                        look.surface_3
                    })),
                    text_color: if ready { look.on_accent } else { look.text_2 },
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press_maybe(ready.then_some(Message::FormSave)),
        ]
        .spacing(8),
    );
    card(look, container(col).padding(10).into())
}
