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
//! On organization computers (Milestone 18) the same lists come from work
//! chat, and instead of "On your home network", searching finds people in
//! the organization's directory ("In your organization").

use std::time::Duration;

use iced::widget::{button, column, container, row, scrollable, text, text_input, Column, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Subscription, Task, Theme};
use meridian_homenet::book::{Book, ContactState};
use meridian_shell::home_source::{self, Backend};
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
    /// Work chat: people found in the organization's directory.
    found: Vec<(String, String)>,
    problem: Option<String>,
}

#[derive(Debug, Clone)]
enum Message {
    Loaded(Option<(Book, String, Backend)>),
    Found(String, Vec<(String, String)>),
    Tick,
    Search(String),
    /// An action on my book (see the service's `Act`).
    Act(&'static str, Vec<String>),
    Done(Result<(), String>),
    OpenMessages(String),
}

async fn load(organization: bool) -> Option<(Book, String, Backend)> {
    tokio::task::spawn_blocking(move || {
        let source = if organization {
            home_source::HomeSource::open_work()?
        } else {
            home_source::HomeSource::open()?
        };
        let network = meridian_messages::MessageSource::network_name(&source).to_string();
        Some((source.book, network, source.backend))
    })
    .await
    .ok()
    .flatten()
}

fn update(c: &mut Contacts, message: Message) -> Task<Message> {
    match message {
        Message::Loaded(found) => match found {
            Some((book, network, backend)) => {
                c.book = Some(book);
                c.network = Some(network);
                c.backend = backend;
            }
            None => {
                c.book = None;
                c.network = None;
            }
        },
        Message::Tick => return Task::perform(load(c.organization), Message::Loaded),
        Message::Search(t) => {
            c.search = t.clone();
            if c.backend == Backend::Work && t.trim().chars().count() >= 2 {
                return Task::perform(
                    async move {
                        let term = t.trim().to_string();
                        let found = tokio::task::spawn_blocking({
                            let term = term.clone();
                            move || home_source::work_search(&term).unwrap_or_default()
                        })
                        .await
                        .unwrap_or_default();
                        (t, found)
                    },
                    |(t, found)| Message::Found(t, found),
                );
            }
            c.found.clear();
        }
        Message::Found(term, found) => {
            // Only the answer for what is typed now.
            if term == c.search {
                c.found = found;
            }
        }
        Message::Act(op, args) => {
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
            )
        }
        Message::Done(r) => {
            c.problem = r.err();
            return Task::perform(load(c.organization), Message::Loaded);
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
        return container(
            column![text(words).size(14).color(look.text_2)].max_width(420),
        )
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

    let contacts: Vec<Element<'_, Message>> = by_state(ContactState::Accepted)
        .into_iter()
        .map(|x| {
            person(
                look,
                &x.name,
                None,
                vec![
                    small(look, "Message", Message::OpenMessages(format!("dm:{}", x.id)), true),
                    small(
                        look,
                        "Block",
                        Message::Act("block", vec![x.id.clone(), x.name.clone()]),
                        false,
                    ),
                    small(look, "Remove", Message::Act("remove", vec![x.id.clone()]), false),
                ],
            )
        })
        .collect();
    let asking: Vec<Element<'_, Message>> = by_state(ContactState::Incoming)
        .into_iter()
        .map(|x| {
            person(
                look,
                &x.name,
                Some("Wants to add you. Answer in Messages."),
                vec![small(
                    look,
                    "Open Messages",
                    Message::OpenMessages(String::new()),
                    true,
                )],
            )
        })
        .collect();
    let waiting: Vec<Element<'_, Message>> = by_state(ContactState::Requested)
        .into_iter()
        .map(|x| {
            person(
                look,
                &x.name,
                Some("Waiting for their answer"),
                vec![small(look, "Cancel", Message::Act("remove", vec![x.id.clone()]), false)],
            )
        })
        .collect();
    let work = c.backend == Backend::Work;
    // Home: everyone on the home network. Work: who the directory search
    // found.
    let pool = if work { &c.found } else { &book.network };
    let mut others: Vec<_> = pool
        .iter()
        .filter(|(id, name)| {
            *id != book.me && book.contact(id).is_none() && (work || matches(name))
        })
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
                vec![small(look, "Unblock", Message::Act("unblock", vec![x.id.clone()]), false)],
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
    let empty = contacts.is_empty()
        && asking.is_empty()
        && waiting.is_empty()
        && others.is_empty()
        && blocked.is_empty();
    for (title, rows) in [
        ("Contacts", contacts),
        ("Asked to add you", asking),
        ("Waiting for their answer", waiting),
        (
            if work {
                "In your organization"
            } else {
                "On your home network"
            },
            others,
        ),
        ("Blocked", blocked),
    ] {
        if let Some(s) = section(look, title, rows) {
            page = page.push(s);
        }
    }
    if empty {
        page = page.push(
            text(if wanted.is_empty() && work {
                "No contacts yet. Search for people in your organization to add them."
            } else if wanted.is_empty() {
                "Nobody else is on the home network yet. When other computers join, the people on them show up here."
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
                    found: Vec::new(),
                    problem: None,
                },
                Task::perform(load(purpose.is_organization()), Message::Loaded),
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
