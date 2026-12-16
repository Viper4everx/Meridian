//! The sidebar (Home places, shared drives, devices, Trash) and the path
//! buttons.

use super::*;
use meridian_config::words::t;

/// A folder in the path at the bottom. The current one is marked: the
/// theme's own way (Swiss Ink's yellow highlighter with an ink edge, D88)
/// or a soft accent tint.
pub(super) fn crumb_button<'a>(
    look: Look,
    content: Element<'a, Message>,
    current: bool,
) -> button::Button<'a, Message> {
    match (current, look.crumb) {
        (true, Some(fill)) => button(content).style(move |_, _| button::Style {
            background: Some(Background::Color(fill)),
            text_color: look.crumb_text.unwrap_or(look.text),
            border: Border {
                radius: if look.dashed {
                    iced::border::Radius {
                        top_left: 8.0,
                        top_right: 3.0,
                        bottom_right: 10.0,
                        bottom_left: 4.0,
                    }
                } else {
                    (look.radius * 0.6).clamp(3.0, 14.0).into()
                },
                // The theme's outline (D95), if it has one.
                color: look.crumb_box.unwrap_or(Color::TRANSPARENT),
                width: if look.crumb_box.is_some() { 1.5 } else { 0.0 },
            },
            ..button::Style::default()
        }),
        _ => plain_button(look, content, current),
    }
}

pub(super) fn plain_button<'a>(
    look: Look,
    content: Element<'a, Message>,
    active: bool,
) -> button::Button<'a, Message> {
    button(content).style(move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: (active || hover).then_some(Background::Color(Color {
                a: if active { 0.16 } else { 0.08 },
                ..if active { look.accent } else { look.ink }
            })),
            text_color: if status == button::Status::Disabled {
                Color {
                    a: 0.4,
                    ..look.text
                }
            } else {
                look.text
            },
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    })
}

/// A place in the sidebar: the theme's selected look (D95) when `active`,
/// a soft tint under the pointer.
pub(super) fn side_button<'a>(
    look: Look,
    content: Element<'a, Message>,
    active: bool,
) -> button::Button<'a, Message> {
    button(content).style(move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let fill = if active {
            Some(look.side_fill.unwrap_or(Color {
                a: 0.16,
                ..look.accent
            }))
        } else if hover {
            Some(Color {
                a: 0.08,
                ..look.ink
            })
        } else {
            None
        };
        button::Style {
            background: fill.map(Background::Color),
            text_color: look.text,
            border: Border {
                radius: (look.radius * 0.6).clamp(0.0, 14.0).into(),
                color: look
                    .side_box
                    .filter(|_| active)
                    .unwrap_or(Color::TRANSPARENT),
                width: if active && look.side_box.is_some() {
                    1.0
                } else {
                    0.0
                },
            },
            ..button::Style::default()
        }
    })
}

pub(super) fn sidebar(h: &Nexus) -> Element<'_, Message> {
    let look = h.look;
    // Section names in small capitals, bold (D94).
    let heading = |t: &'static str| -> Element<'_, Message> {
        let bold = iced::Font {
            weight: iced::font::Weight::Bold,
            ..look.font
        };
        container(
            text(t.to_uppercase())
                .size(11)
                .font(bold)
                .color(look.side_heading)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .padding(iced::Padding {
            top: 14.0,
            bottom: 4.0,
            left: 10.0,
            right: 10.0,
        })
        .into()
    };
    // The selected place in the theme's own way (D95, from your theme
    // pictures): a fill, a bar down its left side, an outline, its own
    // text colour; or the soft tint of before.
    let entry =
        |sym: Symbol, label: String, to: Option<Location>, active: bool| -> Element<'_, Message> {
            let ink = match look.side_text {
                Some(c) if active => c,
                _ => look.text,
            };
            let weight = if active && look.side_text.is_some() {
                iced::font::Weight::Bold
            } else {
                iced::font::Weight::Normal
            };
            let content = row![
                h.symbol(sym, 18, ink),
                text(label).size(14).color(ink).font(iced::Font {
                    weight,
                    ..look.font
                })
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            let bar = look.side_bar.filter(|_| active);
            let content: Element<'_, Message> = match bar {
                Some(c) => row![
                    container(Space::new().width(3).height(20)).style(move |_: &Theme| {
                        container::Style {
                            background: Some(Background::Color(c)),
                            border: Border {
                                radius: 2.0.into(),
                                ..Border::default()
                            },
                            ..container::Style::default()
                        }
                    }),
                    content
                ]
                .spacing(7)
                .align_y(Alignment::Center)
                .into(),
                None => content.into(),
            };
            let mut b = side_button(look, content, active)
                .padding([6, 10])
                .width(Length::Fill);
            if bar.is_some() {
                b = b.padding(iced::Padding {
                    top: 6.0,
                    bottom: 6.0,
                    left: 0.0,
                    right: 10.0,
                });
            }
            if let Some(to) = to {
                b = b.on_press(Message::Go(to));
            }
            b.into()
        };
    let current_home = places::home_folder_of(&h.location, &h.folders);
    let mut col = Column::new().spacing(2).push(heading(t("Home"))).push(entry(
        Symbol::Star,
        t("Starred").into(),
        Some(Location::Starred),
        h.location == Location::Starred,
    ));
    // Inside Music or Videos, Media is the place that lights up (D109).
    let in_media = h.location == Location::Media
        || h.current_dir().is_some_and(|here| {
            places::media_folders(&h.home)
                .iter()
                .any(|m| here.starts_with(m))
        });
    for (i, (label, path)) in h.folders.iter().enumerate() {
        // Music shows as Media: the Music and Videos folders (D109).
        if *label == "Music" {
            col = col.push(entry(
                Symbol::Music,
                t("Media").to_string(),
                Some(Location::Media),
                in_media,
            ));
            continue;
        }
        let sym = match *label {
            "Documents" => Symbol::Document,
            "Gallery" => Symbol::Picture,
            _ => Symbol::Download,
        };
        col = col.push(entry(
            sym,
            t(label).to_string(),
            Some(Location::Folder(path.clone())),
            current_home == Some(i),
        ));
    }
    col = col.push(heading(t("Shared Drives")));
    // Online services (Google Drive, Box, Dropbox) are left out until the
    // person connects them (your request); signing in to them comes in a
    // later update, so none show yet.
    let here = match &h.location {
        Location::Folder(p) => Some(p.clone()),
        _ => None,
    };
    let inside = |m: &Path| here.as_ref().is_some_and(|p| p.starts_with(m));
    for (i, d) in h.drives.iter().enumerate() {
        let at = saved_drives::mount_point(h.uid, d);
        col = col.push(
            plain_button(
                look,
                row![
                    h.symbol(Symbol::Server, 18, look.text),
                    text(d.label.clone()).size(14)
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into(),
                inside(&at),
            )
            .padding([6, 10])
            .width(Length::Fill)
            .on_press(Message::OpenDrive(i)),
        );
    }
    col = col.push(
        plain_button(
            look,
            row![
                h.symbol(Symbol::Server, 18, look.text),
                // On one line, even in the narrower sidebar (D94); a drive
                // symbol and "+ Connect drive", as in your theme pictures.
                text(t("+ Connect drive"))
                    .size(14)
                    .wrapping(iced::widget::text::Wrapping::None)
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into(),
            false,
        )
        .padding([6, 10])
        .width(Length::Fill)
        .on_press(Message::ConnectOpen),
    );
    // Nothing at all while nothing is plugged in (decision D36).
    if !h.devices.is_empty() {
        col = col.push(heading(t("Storage Devices")));
    }
    for (i, d) in h.devices.iter().enumerate() {
        let blocked = h.usb_rule == Rule::Block;
        let colour = if blocked {
            Color {
                a: 0.45,
                ..look.text
            }
        } else {
            look.text
        };
        let note = match h.usb_rule {
            Rule::Block => Some(t("Blocked by IT")),
            Rule::ReadOnly => Some(t("Read-only (IT)")),
            Rule::Allow => None,
        };
        let mut label = Column::new().push(text(d.title()).size(14).color(colour));
        if let Some(n) = note {
            label = label.push(text(n).size(11).color(look.text_2));
        }
        let open = plain_button(
            look,
            row![h.symbol(Symbol::Usb, 18, colour), label]
                .spacing(10)
                .align_y(Alignment::Center)
                .into(),
            d.mounted.as_deref().is_some_and(inside),
        )
        .padding([6, 10])
        .width(Length::Fill)
        .on_press(Message::OpenDevice(i));
        let eject = plain_button(look, h.symbol(Symbol::Eject, 16, look.text_2), false)
            .padding(6)
            .on_press(Message::Eject(i));
        col = col.push(row![open, eject].align_y(Alignment::Center));
    }
    col = col.push(Space::new().height(Length::Fill)).push(entry(
        Symbol::Trash,
        t("Trash").into(),
        Some(Location::Trash),
        h.location == Location::Trash,
    ));
    container(col.padding(8))
        .width(SIDEBAR_W)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            // As an island (D88), the island draws the rounded background.
            background: (!look.islands).then_some(Background::Color(look.surface_2)),
            ..container::Style::default()
        })
        .into()
}

pub(super) fn title_of(h: &Nexus) -> String {
    match &h.location {
        Location::Trash => t("Trash").into(),
        Location::Starred => t("Starred").into(),
        Location::Media => t("Media").into(),
        Location::Cloud(id) => places::CLOUD_SERVICES
            .iter()
            .find(|(k, _)| k == id)
            .map(|(_, n)| (*n).to_string())
            .unwrap_or_default(),
        Location::Folder(p) => {
            if let Some((label, _)) = h.folders.iter().find(|(_, f)| f == p) {
                t(label).to_string()
            } else if p == &h.home {
                t("Home").into()
            } else {
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.to_string_lossy().into_owned())
            }
        }
    }
}
