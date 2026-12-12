//! Contacts (Milestone 17, decisions D57 and D58): the people you can
//! message on the home network.
//!
//! - **Contacts:** Message (opens Messages on that person), Block, Remove.
//! - **Asked to add you:** answered in Messages (your answer, D57); a
//!   button opens it.
//! - **Waiting for their answer:** requests you sent; Cancel.
//! - **On your home network:** everyone else on the network; Add sends them
//!   a request.
//! - **Blocked:** Unblock.
//!
//! Everything goes through `meridian-daemon` (the home network service),
//! which only ever shows you your own contacts.
//!
//! On organization computers (Milestone 19, your answer) Contacts is the
//! organization's directory: everyone is in everyone's contacts ("Your
//! organization"), with their role.
//! - **Everyone:** Message (starts the chat), Block.
//! - **Admin:** also **Make Admin** / **Make User** (only the first Admin
//!   makes another Admin a User, D62) and **Remove** (from the whole
//!   organization). "Make me a User" to step down.
//! - **Remove** asks "Are you sure?" first (your answer, D74).
//!
//! People anywhere (D75, your answers): on home computers, **Your friend
//! code** (with Copy) to give to people any way you like, and **Add with a
//! friend code** to add someone by theirs. It's the only place codes are
//! typed. They're contacts like anyone else, in the same list.

use std::time::Duration;

mod friend_qr;

use iced::widget::{button, column, container, row, scrollable, text, text_input, Column, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use meridian_homenet::book::{Book, ContactState};
use meridian_shell::home_source::{self, Backend, WorkStatus};
use meridian_shell::style::Look;

struct Contacts {
    look: Look,
    /// None: not in a home network (or the service can't be reached).
    book: Option<Book>,
    network: Option<String>,
    organization: bool,
    /// Work chat: home or work, once loaded.
    backend: Backend,
    search: String,
    problem: Option<String>,
    /// Work chat's status: the role and the Admins (Milestone 19).
    status: Option<WorkStatus>,
    /// Messaging is on (D67): off hides the Message buttons.
    messaging: bool,
    /// Remove was pressed for this person; waiting for "Are you sure?"
    /// (your answer, D74).
    removing: Option<String>,
    /// My friend code (D75), in groups of four; empty until Tor is ready.
    code: String,
    /// Tor: "starting", "ready", "offline" or "off".
    tor: String,
    /// A friend code being typed.
    adding: String,
    /// "Copied" shows after Copy.
    copied: bool,
    /// My QR code, while shown (D96).
    qr: Option<iced::widget::image::Handle>,
    /// What the QR buttons last did ("Saved to Pictures", "Found...").
    qr_note: Option<(String, bool)>,
}

#[derive(Debug, Clone)]
enum Message {
    Loaded(Box<Loaded>),
    Tick,
    Search(String),
    /// An action on my book (see the service's `Act`).
    Act(&'static str, Vec<String>),
    Done(Result<(), String>),
    OpenMessages(String),
    /// Admin: make someone an Admin (true) or a User.
    SetRole(String, bool),
    /// Work: start the chat with a colleague (if needed), then open it.
    Chat(String),
    Chatted(String, Result<(), String>),
    /// Remove pressed (ask first), or the question cancelled (`None`).
    AskRemove(Option<String>),
    /// D75: typing a friend code, Add, and Copy my code.
    Typed(String),
    AddFriend,
    Added(Result<(), String>),
    CopyCode,
    /// D96: my code as a QR code (show or hide), saved as a picture.
    ShowQr,
    SaveQr,
    /// D96: a friend's QR code from a picture file, or from the screen.
    FromPicture,
    Picked(Option<String>),
    ReadScreen,
    Found(Result<String, String>),
}

/// My book; work status; my friend code and Tor's state (home only).
type Loaded = (
    Option<(Book, String, Backend)>,
    Option<WorkStatus>,
    (String, String),
);

async fn load(organization: bool) -> Loaded {
    tokio::task::spawn_blocking(move || {
        let status = if organization {
            home_source::work_status()
        } else {
            None
        };
        let source = if organization {
            home_source::HomeSource::open_work()
        } else {
            home_source::HomeSource::open()
        };
        let book = source.map(|source| {
            let network = meridian_messages::MessageSource::network_name(&source).to_string();
            (source.book, network, source.backend)
        });
        let friend = if organization || book.is_none() {
            (String::new(), String::new())
        } else {
            (
                home_source::friend_code(),
                home_source::status().map(|s| s.tor).unwrap_or_default(),
            )
        };
        (book, status, friend)
    })
    .await
    .unwrap_or((None, None, (String::new(), String::new())))
}

/// A colleague's role, shown under their name (organization computers,
/// once the organization has an Admin).
fn role_note(st: Option<&WorkStatus>, id: &str) -> Option<&'static str> {
    let st = st?;
    st.role.as_ref()?;
    Some(if st.admins.contains_key(id) {
        "Admin"
    } else {
        "User"
    })
}

/// The role button an Admin sees for a colleague, if they may use it:
/// (label, make Admin?). Only the first Admin makes another Admin a User,
/// and the first Admin always stays Admin (D62).
fn role_button(st: Option<&WorkStatus>, id: &str) -> Option<(&'static str, bool)> {
    let st = st?;
    if !st.is_admin() {
        return None;
    }
    match st.admins.get(id) {
        None => Some(("Make Admin", true)),
        Some(true) => None,
        Some(false) if st.is_first_admin() => Some(("Make User", false)),
        Some(false) => None,
    }
}

/// Whether an Admin may remove this colleague from the organization: never
/// the first Admin or themselves; another Admin only by the first Admin.
fn can_remove(st: Option<&WorkStatus>, id: &str) -> bool {
    let Some(st) = st else { return false };
    if !st.is_admin() || st.me.as_deref() == Some(id) {
        return false;
    }
    match st.admins.get(id) {
        None => true,
        Some(true) => false,
        Some(false) => st.is_first_admin(),
    }
}

fn update(c: &mut Contacts, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(loaded) => {
            let (found, status, (code, tor)) = *loaded;
            c.status = status;
            c.code = code;
            c.tor = tor;
            match found {
                Some((book, network, backend)) => {
                    c.book = Some(book);
                    c.network = Some(network);
                    c.backend = backend;
                }
                None => {
                    c.book = None;
                    c.network = None;
                }
            }
        }
        Message::SetRole(who, admin) => {
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || home_source::work_set_role(&who, admin))
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                },
                Message::Done,
            )
        }
        Message::Chat(id) => {
            return Task::perform(
                async move {
                    let who = id.clone();
                    let r = tokio::task::spawn_blocking(move || {
                        home_source::act_on(Backend::Work, "start-chat", &[&who])
                    })
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
                    (id, r)
                },
                |(id, r)| Message::Chatted(id, r),
            )
        }
        Message::Chatted(id, r) => match r {
            Ok(()) => return update(c, Message::OpenMessages(format!("dm:{id}"))),
            Err(e) => c.problem = Some(e),
        },
        Message::Tick => {
            return Task::perform(load(c.organization), |l| Message::Loaded(Box::new(l)))
        }
        Message::Search(t) => c.search = t,
        Message::AskRemove(who) => c.removing = who,
        Message::Typed(t) => c.adding = t,
        Message::AddFriend => {
            let code = c.adding.trim().to_string();
            if code.is_empty() {
                return Task::none();
            }
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || home_source::act("add-friend", &[&code]))
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                },
                Message::Added,
            );
        }
        Message::Added(r) => {
            if r.is_ok() {
                c.adding.clear();
            }
            return update(c, Message::Done(r));
        }
        Message::CopyCode => {
            c.copied = true;
            return iced::clipboard::write(c.code.clone());
        }
        Message::ShowQr => {
            c.qr = match c.qr {
                Some(_) => None,
                None => friend_qr::picture(&c.code, 4).map(|(side, pixels)| {
                    iced::widget::image::Handle::from_rgba(side, side, pixels)
                }),
            };
        }
        Message::SaveQr => {
            let home = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_default();
            c.qr_note = Some(match friend_qr::save(&c.code, &home) {
                Ok(_) => (
                    "Saved in Pictures as \u{201c}My Amana friend code\u{201d}. Send it to \
                     people any way you like."
                        .into(),
                    true,
                ),
                Err(e) => (e, false),
            });
        }
        Message::FromPicture => {
            // Pictures friends send usually land in Downloads.
            let downloads = std::env::var_os("HOME")
                .map(|h| std::path::PathBuf::from(h).join("Downloads"))
                .filter(|d| d.is_dir())
                .map(|d| d.to_string_lossy().into_owned());
            return Task::perform(
                async move {
                    let mut args =
                        vec!["--choose", "open", "--title", "Choose the QR code picture"];
                    if let Some(d) = downloads.as_deref() {
                        args.extend(["--folder", d]);
                    }
                    let out = tokio::process::Command::new("meridian-nexus")
                        .args(args)
                        .output()
                        .await
                        .ok()?;
                    out.status.success().then(|| {
                        String::from_utf8_lossy(&out.stdout)
                            .lines()
                            .next()
                            .unwrap_or_default()
                            .to_string()
                    })
                },
                Message::Picked,
            );
        }
        Message::Picked(Some(path)) if !path.is_empty() => {
            let mine = c.code.clone();
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        friend_qr::find_in_file(std::path::Path::new(&path), &mine)
                    })
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
                },
                Message::Found,
            );
        }
        Message::Picked(_) => {}
        Message::ReadScreen => {
            c.qr_note = Some(("Looking at the screen\u{2026}".into(), true));
            return Task::perform(friend_qr::find_on_screen(c.code.clone()), Message::Found);
        }
        Message::Found(Ok(code)) => {
            c.adding = meridian_homenet::friend::pretty(&code.to_ascii_lowercase());
            c.qr_note = Some((
                "Friend code found. Press Add to send them a request.".into(),
                true,
            ));
        }
        Message::Found(Err(e)) => c.qr_note = Some((e, false)),
        Message::Act(op, args) => {
            c.removing = None;
            let backend = c.backend;
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                        home_source::act_on(backend, op, &refs)
                    })
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
                },
                Message::Done,
            );
        }
        Message::Done(r) => {
            c.problem = r.err();
            return Task::perform(load(c.organization), |l| Message::Loaded(Box::new(l)));
        }
        Message::OpenMessages(conversation) => {
            let mut cmd = std::process::Command::new("meridian-messages");
            if !conversation.is_empty() {
                cmd.arg(conversation);
            }
            let _ = cmd.spawn();
        }
    }
    Task::none()
}

fn small(look: Look, label: &str, msg: Message, main: bool) -> Element<'_, Message> {
    button(text(label.to_string()).size(13))
        .padding([5, 12])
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
                    radius: 6.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .on_press(msg)
        .into()
}

/// "Are you sure?" buttons for removing someone (your answer, D74).
fn sure(look: Look, id: &str) -> Vec<Element<'static, Message>> {
    vec![
        small(look, "Cancel", Message::AskRemove(None), false),
        small(
            look,
            "Remove",
            Message::Act("remove", vec![id.to_string()]),
            true,
        ),
    ]
}

/// One person: their initial, their name, and the buttons.
fn person<'a>(
    look: Look,
    name: &str,
    note: Option<&str>,
    buttons: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let initial = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default();
    let avatar = container(text(initial).size(15).color(look.on_accent))
        .width(34)
        .height(34)
        .center_x(34)
        .center_y(34)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.accent)),
            border: Border {
                radius: 17.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let mut words = Column::new().push(text(name.to_string()).size(15).color(look.text));
    if let Some(n) = note {
        words = words.push(text(n.to_string()).size(12).color(look.text_2));
    }
    let mut line = row![avatar, container(words).width(Length::Fill)]
        .spacing(12)
        .align_y(Alignment::Center);
    for b in buttons {
        line = line.push(b);
    }
    container(line).padding([8, 12]).width(Length::Fill).into()
}

fn section<'a>(
    look: Look,
    title: &str,
    rows: Vec<Element<'a, Message>>,
) -> Option<Element<'a, Message>> {
    if rows.is_empty() {
        return None;
    }
    let mut card = Column::new();
    for r in rows {
        card = card.push(r);
    }
    let col = Column::new()
        .push(container(text(title.to_string()).size(13).color(look.text_2)).padding([4, 12]))
        .push(
            container(card)
                .width(Length::Fill)
                .style(move |_: &Theme| container::Style {
                    background: Some(look.depth()),
                    border: Border {
                        radius: look.radius.into(),
                        color: look.line,
                        width: 1.0,
                    },
                    ..container::Style::default()
                }),
        );
    Some(col.spacing(4).into())
}

/// "Your friend code" and "Add with a friend code" (D75).
fn friend_cards(c: &Contacts) -> Element<'_, Message> {
    let look = c.look;
    let card = |inner: Element<'static, Message>| {
        container(inner)
            .padding([12, 14])
            .width(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(look.depth()),
                border: Border {
                    radius: look.radius.into(),
                    color: look.line,
                    width: 1.0,
                },
                ..container::Style::default()
            })
    };
    let heading =
        |t: &str| container(text(t.to_string()).size(13).color(look.text_2)).padding([4, 12]);
    let mine: Element<'static, Message> = if c.code.is_empty() {
        text(match c.tor.as_str() {
            "offline" => "Amana can't reach Tor right now (is the internet on?). It keeps trying; your code appears once it's connected.",
            _ => "Connecting to Tor… your code appears in a moment.",
        })
        .size(13)
        .color(look.text_2)
        .into()
    } else {
        column![
            row![
                text(c.code.clone()).size(14).color(look.text).width(Length::Fill),
                small(
                    look,
                    if c.copied { "Copied" } else { "Copy" },
                    Message::CopyCode,
                    true
                ),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            text("Give it to people you want to chat with, any way you like. Only someone with your code can ask to add you.")
                .size(12)
                .color(look.text_2),
            // D96: the same code as a QR code.
            row![
                small(
                    look,
                    if c.qr.is_some() { "Hide QR code" } else { "Show QR code" },
                    Message::ShowQr,
                    false
                ),
                small(look, "Save as a picture", Message::SaveQr, false),
            ]
            .spacing(8),
        ]
        .push(c.qr.clone().map(|h| -> Element<'static, Message> {
            // Black on white, so it reads on any theme.
            container(iced::widget::image(h).width(200).height(200))
                .padding(8)
                .style(|_: &Theme| container::Style {
                    background: Some(Background::Color(Color::WHITE)),
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                })
                .into()
        }).unwrap_or_else(|| Space::new().height(0).into()))
        .spacing(8)
        .into()
    };
    let add = column![
        row![
            text_input("Paste or type their friend code", &c.adding)
                .on_input(Message::Typed)
                .on_submit(Message::AddFriend)
                .padding([6, 10])
                .size(14)
                .width(Length::Fill),
            small(look, "Add", Message::AddFriend, true),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        // D96: or from their QR code, without typing.
        row![
            small(
                look,
                "From a QR picture\u{2026}",
                Message::FromPicture,
                false
            ),
            small(look, "Read QR code on screen", Message::ReadScreen, false),
        ]
        .spacing(8),
    ]
    .push(
        c.qr_note
            .clone()
            .map(|(note, good)| -> Element<'static, Message> {
                text(note)
                    .size(12)
                    .color(if good { look.text_2 } else { look.red })
                    .into()
            })
            .unwrap_or_else(|| Space::new().height(0).into()),
    )
    .spacing(8);
    column![
        column![heading("Your friend code"), card(mine)].spacing(4),
        column![heading("Add with a friend code"), card(add.into())].spacing(4),
    ]
    .spacing(16)
    .into()
}

fn view(c: &Contacts) -> Element<'_, Message> {
    let look = c.look;
    let Some(book) = &c.book else {
        let words = if c.organization {
            "Contacts for work come with your organization's chat server. \
             Sign in to work chat in Messages first."
        } else {
            "This computer isn't in a home network yet. Set one up in Settings → \
             Network & Bluetooth → Home network; then add the people at home here."
        };
        return container(column![text(words).size(14).color(look.text_2)].max_width(420))
            .center(Length::Fill)
            .into();
    };
    let wanted = c.search.trim().to_lowercase();
    let matches = |name: &str| wanted.is_empty() || name.to_lowercase().contains(&wanted);
    let by_state = |state: ContactState| {
        let mut list: Vec<_> = book
            .contacts
            .iter()
            .filter(|x| x.state == state && matches(&x.name))
            .collect();
        list.sort_by_key(|x| x.name.to_lowercase());
        list
    };

    let st = c.status.as_ref().filter(|_| c.backend == Backend::Work);
    let role_btn = |id: &str| {
        role_button(st, id).map(|(label, admin)| {
            small(look, label, Message::SetRole(id.to_string(), admin), false)
        })
    };
    let work = c.backend == Backend::Work;
    // Home: my contacts. Work: everyone in the organization's directory
    // (Milestone 19, your answer), except people I blocked.
    let contacts: Vec<Element<'_, Message>> = if work {
        let blocked = |id: &str| {
            book.contact(id)
                .is_some_and(|x| x.state == ContactState::Blocked)
        };
        let mut everyone: Vec<_> = book
            .network
            .iter()
            .filter(|(id, name)| *id != book.me && !blocked(id) && matches(name))
            .collect();
        everyone.sort_by_key(|(_, n)| n.to_lowercase());
        everyone
            .into_iter()
            .map(|(id, name)| {
                let mut buttons = Vec::new();
                if c.messaging {
                    buttons.push(small(look, "Message", Message::Chat(id.clone()), true));
                }
                buttons.extend(role_btn(id));
                buttons.push(small(
                    look,
                    "Block",
                    Message::Act("block", vec![id.clone(), name.clone()]),
                    false,
                ));
                if can_remove(st, id) {
                    buttons.push(small(
                        look,
                        "Remove",
                        Message::AskRemove(Some(id.clone())),
                        false,
                    ));
                }
                if c.removing.as_deref() == Some(id.as_str()) {
                    return person(
                        look,
                        name,
                        Some("Remove from your organization? Are you sure?"),
                        sure(look, id),
                    );
                }
                person(look, name, role_note(st, id), buttons)
            })
            .collect()
    } else {
        by_state(ContactState::Accepted)
            .into_iter()
            .map(|x| {
                if c.removing.as_deref() == Some(x.id.as_str()) {
                    return person(
                        look,
                        &x.name,
                        Some("Remove from your contacts? Are you sure?"),
                        sure(look, &x.id),
                    );
                }
                person(
                    look,
                    &x.name,
                    None,
                    c.messaging
                        .then(|| {
                            small(
                                look,
                                "Message",
                                Message::OpenMessages(format!("dm:{}", x.id)),
                                true,
                            )
                        })
                        .into_iter()
                        .chain([
                            small(
                                look,
                                "Block",
                                Message::Act("block", vec![x.id.clone(), x.name.clone()]),
                                false,
                            ),
                            small(
                                look,
                                "Remove",
                                Message::AskRemove(Some(x.id.clone())),
                                false,
                            ),
                        ])
                        .collect(),
                )
            })
            .collect()
    };
    let asking: Vec<Element<'_, Message>> = by_state(ContactState::Incoming)
        .into_iter()
        .map(|x| {
            person(
                look,
                &x.name,
                Some(if c.messaging {
                    "Wants to add you. Answer in Messages."
                } else {
                    "Wants to add you. To answer, turn Messages on in Appearance Studio."
                }),
                c.messaging
                    .then(|| {
                        small(
                            look,
                            "Open Messages",
                            Message::OpenMessages(String::new()),
                            true,
                        )
                    })
                    .into_iter()
                    .collect(),
            )
        })
        .collect();
    let waiting: Vec<Element<'_, Message>> = by_state(ContactState::Requested)
        .into_iter()
        .filter(|_| !work)
        .map(|x| {
            person(
                look,
                &x.name,
                Some("Waiting for their answer"),
                vec![small(
                    look,
                    "Cancel",
                    Message::Act("remove", vec![x.id.clone()]),
                    false,
                )],
            )
        })
        .collect();
    // Home only: everyone else on the home network, to add.
    let mut others: Vec<_> = book
        .network
        .iter()
        .filter(|(id, name)| !work && *id != book.me && book.contact(id).is_none() && matches(name))
        .collect();
    others.sort_by_key(|(_, n)| n.to_lowercase());
    let others: Vec<Element<'_, Message>> = others
        .into_iter()
        .map(|(id, name)| {
            person(
                look,
                name,
                None,
                vec![small(
                    look,
                    "Add",
                    Message::Act("request", vec![id.clone(), name.clone()]),
                    true,
                )],
            )
        })
        .collect();
    let blocked: Vec<Element<'_, Message>> = by_state(ContactState::Blocked)
        .into_iter()
        .map(|x| {
            person(
                look,
                &x.name,
                Some("Can't message you"),
                vec![small(
                    look,
                    "Unblock",
                    Message::Act("unblock", vec![x.id.clone()]),
                    false,
                )],
            )
        })
        .collect();

    let mut page = Column::new().spacing(16).padding(20).max_width(760);
    // No heading: the title bar already says "Contacts" (your request).
    page = page.push(
        row![
            Space::new().width(Length::Fill),
            text_input("Search", &c.search)
                .on_input(Message::Search)
                .padding([6, 10])
                .size(14)
                .width(220),
        ]
        .align_y(Alignment::Center),
    );
    if let Some(p) = &c.problem {
        page = page.push(text(p.clone()).size(13).color(look.red));
    }
    // People anywhere (D75): my code, and adding someone by theirs.
    if !work {
        page = page.push(friend_cards(c));
    }
    // Roles (Milestone 19): who you are.
    if let Some(st) = st {
        if st.is_first_admin() {
            page = page.push(
                text("You're your organization's first Admin.")
                    .size(13)
                    .color(look.text_2),
            );
        } else if st.is_admin() {
            let me = st.me.clone().unwrap_or_default();
            page = page.push(
                row![
                    text("You're an Admin in your organization.")
                        .size(13)
                        .color(look.text_2)
                        .width(Length::Fill),
                    small(look, "Make me a User", Message::SetRole(me, false), false),
                ]
                .align_y(Alignment::Center),
            );
        } else if st.role.is_none() {
            page = page.push(
                text("Your organization has no Admin yet. Ask IT.")
                    .size(13)
                    .color(look.text_2),
            );
        }
    }
    let empty = contacts.is_empty()
        && asking.is_empty()
        && waiting.is_empty()
        && others.is_empty()
        && blocked.is_empty();
    for (title, rows) in [
        (
            if work {
                "Your organization"
            } else {
                "Contacts"
            },
            contacts,
        ),
        ("Asked to add you", asking),
        ("Waiting for their answer", waiting),
        ("On your home network", others),
        ("Blocked", blocked),
    ] {
        if let Some(s) = section(look, title, rows) {
            page = page.push(s);
        }
    }
    if empty {
        page = page.push(
            text(if wanted.is_empty() && work {
                "Nobody else is in your organization's directory yet."
            } else if wanted.is_empty() {
                "Nobody here yet. Add someone with their friend code above, or the people at home once this computer is in a home network (Settings → Network & Bluetooth → Home network)."
            } else {
                "Nobody found."
            })
            .size(14)
            .color(look.text_2),
        );
    }
    page = page.push(Space::new().height(10));
    scrollable(container(page).center_x(Length::Fill))
        .height(Length::Fill)
        .into()
}

fn subscription(_: &Contacts) -> Subscription<Message> {
    iced::time::every(Duration::from_secs(2)).map(|_| Message::Tick)
}

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();
    let look = Look::load();
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    iced::application(
        move || {
            (
                Contacts {
                    look,
                    book: None,
                    network: None,
                    organization: purpose.is_organization(),
                    backend: Backend::Home,
                    search: String::new(),
                    problem: None,
                    status: None,
                    messaging: meridian_config::appearance::Appearance::load(true).messages,
                    removing: None,
                    code: String::new(),
                    tor: String::new(),
                    adding: String::new(),
                    copied: false,
                    qr: None,
                    qr_note: None,
                },
                Task::perform(load(purpose.is_organization()), |l| {
                    Message::Loaded(Box::new(l))
                }),
            )
        },
        update,
        view,
    )
    .title(|_: &Contacts| "Contacts".to_string())
    .theme(|c: &Contacts| c.look.theme())
    .style(|c: &Contacts, _t: &Theme| iced::theme::Style {
        background_color: c.look.surface,
        text_color: c.look.text,
    })
    .default_font(look.font)
    .subscription(subscription)
    .window(iced::window::Settings {
        // See-through themes, with blur behind (D88).
        transparent: true,
        size: iced::Size::new(720.0, 560.0),
        min_size: Some(iced::Size::new(360.0, 400.0)),
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: "meridian-contacts".into(),
            ..Default::default()
        },
        ..iced::window::Settings::default()
    })
    .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(me: &str, role: Option<&str>, admins: &[(&str, bool)]) -> WorkStatus {
        WorkStatus {
            me: Some(me.into()),
            role: role.map(str::to_string),
            admins: admins.iter().map(|(a, f)| (a.to_string(), *f)).collect(),
            ..WorkStatus::default()
        }
    }

    #[test]
    fn role_buttons_follow_the_rules() {
        let admins = [("@it:x", true), ("@ana:x", false)];
        let first = status("@it:x", Some("admin"), &admins);
        let ana = status("@ana:x", Some("admin"), &admins);
        let user = status("@bo:x", Some("user"), &admins);
        // Any Admin makes a User an Admin.
        assert_eq!(role_button(Some(&ana), "@bo:x"), Some(("Make Admin", true)));
        // Only the first Admin makes another Admin a User.
        assert_eq!(
            role_button(Some(&first), "@ana:x"),
            Some(("Make User", false))
        );
        assert_eq!(role_button(Some(&ana), "@it:x"), None);
        // A User sees no role buttons, only labels.
        assert_eq!(role_button(Some(&user), "@cy:x"), None);
        assert_eq!(role_note(Some(&user), "@ana:x"), Some("Admin"));
        assert_eq!(role_note(Some(&user), "@cy:x"), Some("User"));
        // Before the organization has an Admin: no labels.
        let none = status("@bo:x", None, &[]);
        assert_eq!(role_note(Some(&none), "@cy:x"), None);
    }

    #[test]
    fn who_an_admin_may_remove() {
        let admins = [("@it:x", true), ("@ana:x", false)];
        let first = status("@it:x", Some("admin"), &admins);
        let ana = status("@ana:x", Some("admin"), &admins);
        let user = status("@bo:x", Some("user"), &admins);
        assert!(can_remove(Some(&ana), "@bo:x"));
        assert!(!can_remove(Some(&ana), "@it:x"));
        assert!(!can_remove(Some(&ana), "@ana:x"));
        assert!(can_remove(Some(&first), "@ana:x"));
        assert!(!can_remove(Some(&user), "@cy:x"));
    }
}
