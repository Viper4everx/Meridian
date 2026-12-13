//! Wallpaper.

use super::*;
use iced::widget::column;
use meridian_config::words::t;

pub(super) fn wallpaper_section(a: &App) -> Element<'_, Message> {
    use meridian_config::appearance::{Wallpaper, WALLPAPERS};
    let look = a.look;
    let can = a.can_change_wallpaper() && !a.managed("wallpaper");
    let current = a.appearance.wallpaper.setting();
    let card_for = |key: String, name: String| -> Element<'_, Message> {
        let picture: Element<'_, Message> = match a.walls.get(&key) {
            Some(h) => image(h.clone()).width(160).height(90).into(),
            // The grey, or a picture not drawn yet.
            None => container(Space::new())
                .width(160)
                .height(90)
                .style(|_: &Theme| container::Style {
                    background: Some(Background::Color(Color::from_rgb8(0x5A, 0x5E, 0x65))),
                    ..container::Style::default()
                })
                .into(),
        };
        choice(
            look,
            column![picture, text(name).size(13).color(look.text)]
                .spacing(6)
                .into(),
            current == key,
            can.then(|| Message::Set("wallpaper", key.clone())),
        )
    };
    let mut row_ = Row::new().spacing(8);
    for (key, name) in WALLPAPERS {
        row_ = row_.push(card_for(key.to_string(), name.to_string()));
    }
    if let Wallpaper::Own(p) = &a.appearance.wallpaper {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        row_ = row_.push(card_for(current.clone(), name));
    }
    let own = row![
        text_input("/home/you/Pictures/photo.jpg", &a.own_picture)
            .on_input(Message::OwnPicture)
            .size(13),
        small_button(look, t("Choose…"), can.then_some(Message::Browse(true))),
        button(text(t("Use my own picture")).size(13))
            .padding(iced::Padding::from([6, 12]))
            .style(look.primary())
            .on_press_maybe(
                (can && !a.own_picture.trim().is_empty()).then_some(Message::UseOwnPicture)
            ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let mut col = column![row_.wrap(), own].spacing(12);
    if a.managed("wallpaper") {
        col = col.push(
            text(t("Managed by your organization"))
                .size(12)
                .color(look.text_2),
        );
    }
    card(look, col.into())
}
