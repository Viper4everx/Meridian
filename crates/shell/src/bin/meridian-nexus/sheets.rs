//! Sheets over the window: Share, Connect drive, and the Open/Save bar.

use super::*;
use iced::widget::column;
use meridian_config::words::{t, tf};

pub(super) fn share_view<'a>(h: &'a Nexus, sh: &'a ShareSheet) -> Element<'a, Message> {
    let look = h.look;
    let Some(dir) = &h.directory else {
        return Space::new().into();
    };
    let small_button =
        |label: &'a str, msg: Option<Message>, primary: bool| -> Element<'a, Message> {
            button(text(label).size(14))
                .padding([8, 16])
                .style(move |_, status| {
                    let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
                    let disabled = status == button::Status::Disabled;
                    button::Style {
                        background: Some(Background::Color(if primary && !disabled {
                            Color {
                                a: if hover { 0.85 } else { 1.0 },
                                ..look.accent
                            }
                        } else {
                            Color {
                                a: if hover { 0.14 } else { 0.08 },
                                ..look.ink
                            }
                        })),
                        text_color: if disabled {
                            Color {
                                a: 0.4,
                                ..look.text
                            }
                        } else if primary {
                            look.on_accent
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
                .on_press_maybe(msg)
                .into()
        };
    // The file, its label and department.
    let entry = Entry::of(&sh.path).ok();
    let mut head = Row::new().spacing(12).align_y(Alignment::Center);
    if let Some(e) = &entry {
        head = head.push(h.item_picture(e, 40));
    }
    head = head.push(
        column![
            text(sh.name.clone()).size(16).color(look.text),
            row![
                label_chip(look, sh.info.label),
                text(tf("{name} department", &[("name", &sh.info.department)]))
                    .size(12)
                    .color(look.text_2)
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        ]
        .spacing(4),
    );
    let mut col = Column::new()
        .spacing(12)
        .push(text(t("Share in Messages")).size(18).color(look.text))
        .push(head);

    if let Some(to) = &sh.sent {
        col = col
            .push(
                text(if to.is_empty() {
                    t("Nothing was sent.").to_string()
                } else {
                    tf("Sent to {to}. It is in the conversation as a card that opens the original, not a copy.", &[("to", &to)])
                })
                .size(14)
                .color(look.text_2),
            )
            .push(container(small_button(t("Done"), Some(Message::ShareClose), true)).align_right(Length::Fill));
        return sheet_frame(look, col.into());
    }
    if sh.info.label == Label::Restricted {
        col = col
            .push(
                text(meridian_access::RESTRICTED_EXPLAINED)
                    .size(14)
                    .color(look.text_2),
            )
            .push(
                container(small_button(t("Close"), Some(Message::ShareClose), true))
                    .align_right(Length::Fill),
            );
        return sheet_frame(look, col.into());
    }

    col = col.push(
        text_input(t("Search people and conversations"), &sh.query)
            .on_input(Message::ShareQuery)
            .padding(9)
            .size(14),
    );
    let row_for = |c: &'a meridian_access::Conversation| -> Element<'a, Message> {
        let decision = meridian_access::for_conversation(&sh.info, c, dir);
        let chosen = sh.chosen.get(&c.id);
        let denied = !decision.allowed();
        let name_colour = if denied {
            Color {
                a: 0.45,
                ..look.text
            }
        } else {
            look.text
        };
        let mut info = Column::new()
            .spacing(2)
            .push(text(c.name.clone()).size(14).color(name_colour))
            .push(text(dir.detail(c)).size(12).color(Color {
                a: if denied { 0.5 } else { 1.0 },
                ..look.text_2
            }));
        if let Decision::Denied { reason, exception } = &decision {
            info = info.push(text(reason.clone()).size(12).color(look.amber));
            if *exception {
                if sh.asked.contains(&c.id) {
                    info = info.push(
                        text(t("Exception asked of the file's owner"))
                            .size(12)
                            .color(look.text_2),
                    );
                } else {
                    info = info.push(
                        button(text(t("Ask for exception")).size(12).color(look.accent))
                            .padding(0)
                            .style(|_, _| button::Style::default())
                            .on_press(Message::ShareAsk(c.id.clone())),
                    );
                }
            }
        }
        // A filled circle when chosen, an empty ring otherwise.
        let tick: Element<'a, Message> = container(Space::new())
            .width(18)
            .height(18)
            .style(move |_: &Theme| container::Style {
                background: chosen.is_some().then_some(Background::Color(look.accent)),
                border: Border {
                    radius: 9.0.into(),
                    color: if denied {
                        Color {
                            a: 0.25,
                            ..look.text
                        }
                    } else {
                        look.text_2
                    },
                    width: if chosen.is_some() { 0.0 } else { 1.5 },
                },
                ..container::Style::default()
            })
            .into();
        let mut line = Row::new()
            .spacing(10)
            .align_y(Alignment::Center)
            .push(tick)
            .push(avatar(&c.name, &c.id))
            .push(info.width(Length::Fill));
        // Someone without access: View only or Can edit, this file only.
        if let Some(Some(grant)) = chosen {
            for g in [Grant::ViewOnly, Grant::CanEdit] {
                line = line.push(
                    plain_button(look, text(g.name()).size(12).into(), *grant == g)
                        .padding([4, 8])
                        .on_press(Message::ShareGrant(c.id.clone(), g)),
                );
            }
        }
        let mut b = button(line)
            .padding([6, 8])
            .width(Length::Fill)
            .style(move |_, status| button::Style {
                background: matches!(status, button::Status::Hovered).then_some(Background::Color(
                    Color {
                        a: 0.06,
                        ..look.ink
                    },
                )),
                text_color: look.text,
                border: Border {
                    radius: 6.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            });
        if !denied {
            b = b.on_press(Message::ShareToggle(c.id.clone()));
        }
        b.into()
    };
    let heading = |t: &'a str| -> Element<'a, Message> {
        container(text(t).size(12).color(look.text_2))
            .padding(iced::Padding {
                top: 6.0,
                ..iced::Padding::ZERO
            })
            .into()
    };
    let mut list = Column::new().spacing(2);
    if sh.query.trim().is_empty() {
        if let Some(c) = dir.conversation(&dir.current) {
            list = list.push(heading(t("Current conversation"))).push(row_for(c));
        }
        list = list.push(heading(t("Recent")));
        for id in dir.recent.iter().filter(|id| **id != dir.current) {
            if let Some(c) = dir.conversation(id) {
                list = list.push(row_for(c));
            }
        }
    } else {
        let found = dir.search(&sh.query);
        if found.is_empty() {
            list = list.push(text(t("No one found.")).size(13).color(look.text_2));
        }
        for c in found {
            list = list.push(row_for(c));
        }
    }
    let count = sh.chosen.len();
    col = col
        .push(
            meridian_shell::style::scroll(look, container(list).padding(iced::Padding {
                right: 14.0,
                ..iced::Padding::ZERO
            }))
            .height(Length::Fixed(300.0)),
        )
        .push(
            container(
                row![
                    small_button(t("Cancel"), Some(Message::ShareClose), false),
                    small_button(
                        if count > 1 { t("Send to all") } else { t("Send") },
                        (count > 0).then_some(Message::ShareSend),
                        true
                    ),
                ]
                .spacing(8),
            )
            .align_right(Length::Fill),
        );
    sheet_frame(look, col.into())
}

/// "Connect a drive": address, user name, password and Remember.
pub(super) fn connect_view<'a>(h: &'a Nexus, f: &'a ConnectForm) -> Element<'a, Message> {
    let look = h.look;
    let field = |label: &'a str, input: Element<'a, Message>| -> Element<'a, Message> {
        column![text(label).size(12).color(look.text_2), input]
            .spacing(4)
            .into()
    };
    let mut address = text_input(
        "\\\\nas\\photos, smb://nas/photos or nas:/export",
        &f.address,
    )
    .padding(9)
    .size(14);
    let mut user = text_input(t("Leave empty for a guest share"), &f.user)
        .padding(9)
        .size(14);
    let mut password = text_input("", &f.password).secure(true).padding(9).size(14);
    if !f.busy {
        address = address
            .on_input(Message::ConnectAddress)
            .on_submit(Message::ConnectGo);
        user = user
            .on_input(Message::ConnectUser)
            .on_submit(Message::ConnectGo);
        password = password
            .on_input(Message::ConnectPassword)
            .on_submit(Message::ConnectGo);
    }
    let remember = button(
        row![
            container(Space::new())
                .width(16)
                .height(16)
                .style(move |_: &Theme| container::Style {
                    background: f.remember.then_some(Background::Color(look.accent)),
                    border: Border {
                        radius: 4.0.into(),
                        color: look.text_2,
                        width: if f.remember { 0.0 } else { 1.5 },
                    },
                    ..container::Style::default()
                }),
            text(t("Remember the password (kept where only you can read it)")).size(13)
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(0)
    .style(move |_, _| button::Style {
        text_color: look.text,
        ..button::Style::default()
    })
    .on_press(Message::ConnectRemember);
    let mut col = Column::new()
        .spacing(12)
        .push(text(t("Connect a drive")).size(18).color(look.text))
        .push(
            text(t("A network drive (NAS) shared the Windows way (SMB) or with NFS."))
                .size(13)
                .color(look.text_2),
        )
        .push(field(t("Address"), address.into()))
        .push(field(t("User name"), user.into()))
        .push(field(t("Password"), password.into()))
        .push(remember);
    if let Some(p) = &f.problem {
        col = col.push(text(p.clone()).size(13).color(look.red));
    }
    let go = button(text(if f.busy { t("Connecting…") } else { t("Connect") }).size(14))
        .padding([8, 16])
        .style(move |_, status| button::Style {
            background: Some(Background::Color(Color {
                a: if matches!(status, button::Status::Hovered) {
                    0.85
                } else {
                    1.0
                },
                ..look.accent
            })),
            text_color: look.on_accent,
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .on_press_maybe((!f.busy && !f.address.trim().is_empty()).then_some(Message::ConnectGo));
    let cancel = plain_button(look, text(t("Cancel")).size(14).into(), false)
        .padding([8, 16])
        .on_press(Message::Cancel);
    col = col.push(container(row![cancel, go].spacing(8)).align_right(Length::Fill));
    sheet_frame(look, col.into())
}

pub(super) fn sheet_frame<'a>(look: Look, content: Element<'a, Message>) -> Element<'a, Message> {
    let card = container(content)
        .padding(20)
        .width(Length::Fixed(520.0))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.surface)),
            border: Border {
                radius: look.radius.into(),
                color: look.line,
                width: 1.0,
            },
            ..container::Style::default()
        });
    container(card)
        .center(Length::Fill)
        .style(|_: &Theme| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.35))),
            ..container::Style::default()
        })
        .into()
}

/// The Open or Save window's bottom bar.
pub(super) fn chooser_bar<'a>(h: &'a Nexus, r: &'a chooser::Request) -> Element<'a, Message> {
    let look = h.look;
    let primary = |label: &'a str, msg: Option<Message>| -> Element<'a, Message> {
        button(text(label).size(14))
            .padding([8, 18])
            .style(move |_, status| {
                let disabled = status == button::Status::Disabled;
                button::Style {
                    background: Some(Background::Color(if disabled {
                        Color { a: 0.1, ..look.ink }
                    } else {
                        Color {
                            a: if matches!(status, button::Status::Hovered) {
                                0.85
                            } else {
                                1.0
                            },
                            ..look.accent
                        }
                    })),
                    text_color: if disabled {
                        Color {
                            a: 0.4,
                            ..look.text
                        }
                    } else {
                        look.on_accent
                    },
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .on_press_maybe(msg)
            .into()
    };
    let cancel: Element<'a, Message> = plain_button(look, text(t("Cancel")).size(14).into(), false)
        .padding([8, 16])
        .on_press(Message::ChooseCancel)
        .into();
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    match &r.mode {
        chooser::Mode::Open { folders, .. } => {
            let ready = if *folders {
                h.current_dir().is_some()
            } else {
                h.selected.iter().any(|p| !p.is_dir())
            };
            items.push(
                text(if *folders {
                    t("Choose a folder, or open one and choose it.")
                } else {
                    t("Choose a file, then Open (or double-click it).")
                })
                .size(13)
                .color(look.text_2)
                .width(Length::Fill)
                .into(),
            );
            items.push(cancel);
            items.push(primary(
                if *folders { t("Choose") } else { t("Open") },
                ready.then_some(Message::ChooseDone),
            ));
        }
        chooser::Mode::Save { .. } => {
            items.push(text(t("Name")).size(13).color(look.text_2).into());
            items.push(
                text_input(t("File name"), &h.save_name)
                    .on_input(Message::SaveName)
                    .on_submit(Message::ChooseDone)
                    .padding(8)
                    .size(14)
                    .width(Length::Fill)
                    .into(),
            );
            items.push(cancel);
            let ready = h.current_dir().is_some() && !h.save_name.trim().is_empty();
            items.push(primary(t("Save"), ready.then_some(Message::ChooseDone)));
        }
    }
    if h.rtl {
        items.reverse();
    }
    container(
        Row::with_children(items)
            .spacing(10)
            .align_y(Alignment::Center),
    )
    .padding([10, 14])
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.surface)),
        border: Border {
            color: look.line,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    })
    .into()
}
