//! Icon packs.

use super::*;
use iced::widget::column;
use meridian_config::words::{t, tf};

pub(super) fn packs_section(a: &App) -> Element<'_, Message> {
    let look = a.look;
    let can = a.can_change() && !a.managed("icon_pack");
    let mut list = Column::new().spacing(8);
    let mut packs: Vec<(String, String, bool)> = vec![
        ("standard".into(), t("Standard tiles").into(), false),
        ("outline".into(), t("Outline").into(), false),
        ("monochrome".into(), t("Monochrome").into(), false),
    ];
    for name in icon_packs::list() {
        packs.push((format!("custom:{name}"), name, true));
    }
    for (key, name, custom) in packs {
        let tiles = a.previews.get(&key).cloned().unwrap_or_default();
        let mut strip = Row::new().spacing(6);
        for t in tiles {
            strip = strip.push(image(t).width(28).height(28));
        }
        let in_use = a.appearance.icon_pack == key;
        let mut parts: Vec<Element<'_, Message>> = vec![
            text(name.clone())
                .size(14)
                .color(look.text)
                .width(180)
                .into(),
            strip.width(Length::Fill).into(),
        ];
        if in_use {
            parts.push(text(t("In use")).size(12).color(look.accent).into());
        } else {
            parts.push(small_button(
                look,
                t("Use"),
                can.then(|| Message::Set("icon_pack", key.clone())),
            ));
        }
        if custom {
            parts.push(small_button(
                look,
                t("Delete"),
                can.then(|| Message::DeletePack(name.clone())),
            ));
        }
        if a.rtl {
            parts.reverse();
        }
        list = list.push(
            Row::with_children(parts)
                .spacing(12)
                .align_y(Alignment::Center),
        );
    }
    // Upload your own.
    let ready = can && !a.pack_folder.trim().is_empty() && !a.pack_name.trim().is_empty();
    list = list.push(
        container(
            column![
                text(t("Upload your own"))
                    .size(14)
                    .font(bold())
                    .color(look.text),
                text(
                    "A folder of PNG or SVG pictures named after the apps they replace, \
                      like brave.png or pdf-reader.svg. Apps without a picture keep the \
                      standard tile."
                )
                .size(12)
                .color(look.text_2),
                row![
                    text_input(t("Folder"), &a.pack_folder)
                        .on_input(Message::PackFolder)
                        .size(13),
                    small_button(look, t("Choose…"), can.then_some(Message::Browse(false))),
                    text_input(t("Pack name"), &a.pack_name)
                        .on_input(Message::PackName)
                        .size(13)
                        .width(180),
                    button(text(t("Make pack")).size(13))
                        .padding(iced::Padding::from([6, 12]))
                        .style(look.primary())
                        .on_press_maybe(ready.then_some(Message::MakePack)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(8),
        )
        .padding(iced::Padding::ZERO.top(10)),
    );
    match &a.report {
        Some(Ok(report)) => {
            let mut r = Column::new().spacing(2);
            r = r.push(
                text(tf(
                    "{v1} matched, {v2} skipped",
                    &[
                        ("v1", &(report.matched.len())),
                        ("v2", &(report.skipped.len())),
                    ],
                ))
                .size(13)
                .color(look.green),
            );
            for (file, app) in &report.matched {
                r = r.push(
                    text(format!("\u{2713} {file} \u{2192} {app}"))
                        .size(12)
                        .color(look.text_2),
                );
            }
            for (file, why) in &report.skipped {
                r = r.push(
                    text(format!("\u{2715} {file}: {why}"))
                        .size(12)
                        .color(look.amber),
                );
            }
            list = list.push(r);
        }
        Some(Err(e)) => list = list.push(text(e.clone()).size(12).color(look.red)),
        None => {}
    }
    // Apps from Flathub: the pack's tiles or their own icons (your answer).
    let can_own = a.can_change() && !a.managed("flathub_icons");
    let own = a.appearance.flathub_own_icons;
    let mut row_own = Row::new().spacing(10).align_y(Alignment::Center);
    row_own = row_own.push(
        column![
            text(t("Apps from Flathub")).size(14).color(look.text),
            text(t("Show them with Amana's icons, or with the icons they come with."))
                .size(12)
                .color(look.text_2),
        ]
        .spacing(2)
        .width(Length::Fill),
    );
    for (key, name) in [("amana", t("Amana icons")), ("own", t("Default Icons"))] {
        row_own = row_own.push(choice(
            look,
            text(name).size(13).color(look.text).into(),
            own == (key == "own"),
            can_own.then(|| Message::Set("flathub_icons", key.to_string())),
        ));
    }
    list = list.push(container(row_own).padding(iced::Padding::ZERO.top(10)));
    card(look, list.into())
}
