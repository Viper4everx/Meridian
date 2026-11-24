//! What the Messages drop-down panel and the expanded Messages window share
//! (blueprint section 5, Milestone 12, decision D40): the sidebar of
//! conversations, the conversation itself with its file cards, and the box
//! to type in. The two programs wrap this in their own window.
//!
//! It talks to messages only through `meridian_messages::MessageSource`
//! (today the made-up source), so a real source can replace it later.
//! Message text is never logged: the audit log gets the conversation only.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use iced::widget::{
    button, column, container, image, mouse_area, row, scrollable, text, text_input, Column, Row,
    Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Task, Theme};
use meridian_access::Label;
use meridian_messages::mock::MockSource;
use meridian_messages::{
    can_post, Body, Conversation, ConversationKind, FileCard, Message, MessageSource, Presence,
};

use crate::dates;
use crate::style::Look;
use crate::symbols::{self, Symbol};

/// The drop-down panel (Channels and Direct messages) or the expanded
/// window (Announcements too).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Compact,
    Expanded,
}

/// Below this width the sidebar and the conversation take turns.
pub const NARROW: f32 = 560.0;
const SIDEBAR_W: f32 = 220.0;
/// The id of the box you type in (focused when a conversation opens).
pub const COMPOSER: &str = "messages-composer";

#[derive(Debug, Clone)]
pub enum Msg {
    Select(String),
    Draft(String),
    Send,
    Presence(Presence),
    /// Look for new messages (every second).
    Tick,
    OpenFile(PathBuf),
    Expand,
    /// Narrow windows: back to the list of conversations.
    ShowList,
    Done,
}

/// What the program around the chat should do after an update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Open the expanded window (the panel's Expand button).
    Expand,
    /// A channel member posted something new (the expanded window plays a
    /// sound for it, D40).
    ChannelMessage,
}

/// A drawn picture: (which, pixels, colour).
type PictureKey = (u8, u32, (u8, u8, u8));

pub struct Chat {
    pub look: Look,
    pub rtl: bool,
    pub mode: Mode,
    /// The width the chat has (the program around it keeps this right).
    pub width: f32,
    /// None on home computers until home-network chat exists (D40).
    source: Option<MockSource>,
    pub selected: String,
    draft: String,
    problem: Option<String>,
    /// Narrow: showing the list of conversations instead of one.
    list_open: bool,
    /// Messages already seen in each conversation (to notice new ones).
    known: BTreeMap<String, usize>,
    pictures: RefCell<HashMap<PictureKey, image::Handle>>,
}

/// Where a conversation goes in the sidebar.
pub fn section(kind: ConversationKind) -> usize {
    match kind {
        ConversationKind::Announcements => 0,
        ConversationKind::Channel | ConversationKind::Shared => 1,
        ConversationKind::Direct => 2,
    }
}

/// Which conversations a mode lists: the drop-down leaves Announcements
/// out so they never interrupt (blueprint).
pub fn listed(mode: Mode, kind: ConversationKind) -> bool {
    mode == Mode::Expanded || kind != ConversationKind::Announcements
}

/// The time next to a message: "14:05" today, "Yesterday", or "24 Nov".
pub fn time_label(sent_ms: u64, now_ms: u64, offset: i64) -> String {
    let (day, mins) = dates::local(sent_ms / 1000, offset);
    let (today, _) = dates::local(now_ms / 1000, offset);
    let days = dates::days_from_civil(today) - dates::days_from_civil(day);
    match days {
        0 => format!("{:02}:{:02}", mins / 60, mins % 60),
        1 => "Yesterday".into(),
        _ => format!(
            "{} {}",
            day.day,
            &dates::MONTHS[usize::from(day.month.saturating_sub(1)).min(11)][..3]
        ),
    }
}

/// Whether a message follows on from the one before (same person, within
/// five minutes): then only its text is shown, under the first.
pub fn follows_on(previous: Option<&Message>, m: &Message) -> bool {
    previous.is_some_and(|p| p.author == m.author && m.sent.saturating_sub(p.sent) < 5 * 60_000)
}

/// The conversation last open, in the panel or the window, so the other
/// continues there (private runtime folder; gone at sign-out).
fn current_file() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("meridian-messages-current"))
}

fn remember_current(id: &str) {
    if let Some(f) = current_file() {
        let _ = std::fs::write(f, id);
    }
}

fn is_live() -> bool {
    Path::new("/run/live").exists()
}

impl Chat {
    /// Opens the chat on `conversation` (or the first with something new).
    pub fn new(look: Look, rtl: bool, mode: Mode, conversation: Option<String>) -> Self {
        let (purpose, _) = meridian_config::read_purpose(Path::new(meridian_config::PURPOSE_FILE));
        let source = if purpose.is_organization() {
            meridian_messages::mock::store_dir().and_then(|d| match MockSource::open(&d) {
                Ok(s) => Some(s),
                Err(e) => {
                    tracing::warn!("messages: {e}");
                    None
                }
            })
        } else {
            None
        };
        let mut chat = Self {
            look,
            rtl,
            mode,
            width: 800.0,
            source,
            selected: String::new(),
            draft: String::new(),
            problem: None,
            list_open: false,
            known: BTreeMap::new(),
            pictures: RefCell::new(HashMap::new()),
        };
        let last = current_file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|t| t.trim().to_string());
        chat.selected = conversation
            .or(last)
            .filter(|id| {
                chat.source
                    .as_ref()
                    .and_then(|s| s.conversation(id))
                    .is_some_and(|c| listed(mode, c.kind))
            })
            .unwrap_or_else(|| chat.first_choice());
        chat.remember_counts();
        if let Some(s) = chat.source.as_mut() {
            s.mark_read(&chat.selected);
        }
        remember_current(&chat.selected);
        chat
    }

    /// Something new in a direct message first, then in a channel, then
    /// the first channel.
    fn first_choice(&self) -> String {
        let Some(s) = &self.source else {
            return String::new();
        };
        let visible = || {
            s.conversations()
                .iter()
                .filter(|c| listed(self.mode, c.kind))
        };
        visible()
            .filter(|c| c.kind == ConversationKind::Direct)
            .find(|c| s.unread(&c.id) > 0)
            .or_else(|| visible().find(|c| s.unread(&c.id) > 0))
            .or_else(|| visible().find(|c| section(c.kind) == 1))
            .or_else(|| visible().next())
            .map(|c| c.id.clone())
            .unwrap_or_default()
    }

    fn remember_counts(&mut self) {
        if let Some(s) = &self.source {
            self.known = s
                .conversations()
                .iter()
                .map(|c| (c.id.clone(), s.messages(&c.id).len()))
                .collect();
        }
    }

    /// The unread direct messages (the top bar's badge).
    pub fn badge(&self) -> usize {
        self.source
            .as_ref()
            .map_or(0, |s| meridian_messages::badge(s))
    }

    pub fn has_source(&self) -> bool {
        self.source.is_some()
    }

    pub fn update(&mut self, msg: Msg) -> (Task<Msg>, Option<Outcome>) {
        match msg {
            Msg::Select(id) => {
                remember_current(&id);
                self.selected = id;
                self.list_open = false;
                self.problem = None;
                if let Some(s) = self.source.as_mut() {
                    s.mark_read(&self.selected);
                }
                return (iced::widget::operation::focus(COMPOSER), None);
            }
            Msg::Draft(t) => {
                self.draft = t;
                self.problem = None;
            }
            Msg::Send => {
                let Some(s) = self.source.as_mut() else {
                    return (Task::none(), None);
                };
                match s.send(&self.selected, &self.draft) {
                    Ok(_) => {
                        self.draft.clear();
                        self.problem = None;
                        let name = s
                            .conversation(&self.selected)
                            .map(|c| c.name.clone())
                            .unwrap_or_default();
                        // Testing the live system: a made-up person answers
                        // a few seconds later (D40). Its own program, so the
                        // reply comes even if this panel closes.
                        if is_live() {
                            let _ = std::process::Command::new("setsid")
                                .args(["-f", "meridian-messages", "reply", &self.selected])
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .spawn();
                        }
                        self.remember_counts();
                        return (record_sent(name), None);
                    }
                    Err(meridian_messages::SendError::Empty) => {}
                    Err(e) => self.problem = Some(e.to_string()),
                }
            }
            Msg::Presence(p) => {
                if let Some(s) = self.source.as_mut() {
                    s.set_presence(p);
                }
            }
            Msg::Tick => {
                let Some(s) = self.source.as_mut() else {
                    return (Task::none(), None);
                };
                if !s.refresh() {
                    return (Task::none(), None);
                }
                // New messages from others in channels: the window's sound.
                let me = s.me().id.clone();
                let mut chime = false;
                for c in s.conversations() {
                    let all = s.messages(&c.id);
                    let before = self.known.get(&c.id).copied().unwrap_or(all.len());
                    let from_others = all.iter().skip(before).any(|m| m.author != me);
                    if from_others
                        && matches!(c.kind, ConversationKind::Channel | ConversationKind::Shared)
                    {
                        chime = true;
                    }
                }
                // What is on screen has been seen.
                let selected = self.selected.clone();
                s.mark_read(&selected);
                self.remember_counts();
                return (Task::none(), chime.then_some(Outcome::ChannelMessage));
            }
            Msg::OpenFile(path) => {
                let program = crate::nexus::files::opener_program(&path, path.is_dir());
                let _ = std::process::Command::new(program).arg(&path).spawn();
            }
            Msg::Expand => return (Task::none(), Some(Outcome::Expand)),
            Msg::ShowList => self.list_open = true,
            Msg::Done => {}
        }
        (Task::none(), None)
    }

    fn picture(&self, s: Symbol, px: u32, colour: Color) -> Element<'_, Msg> {
        let rgb = crate::style::rgb(colour);
        let which = symbols_index(s);
        let handle = self
            .pictures
            .borrow_mut()
            .entry((which, px * 2, rgb))
            .or_insert_with(|| symbols::handle(s, px * 2, rgb))
            .clone();
        image(handle).width(px as f32).height(px as f32).into()
    }

    fn file_icon(&self, name: &str, px: u32) -> Element<'_, Msg> {
        let kind = meridian_icons::FileKind::from_name(name);
        let which = 100
            + meridian_icons::FileKind::all()
                .iter()
                .position(|k| *k == kind)
                .unwrap_or(0) as u8;
        let handle = self
            .pictures
            .borrow_mut()
            .entry((which, px * 2, (0, 0, 0)))
            .or_insert_with(|| {
                let pixels = meridian_icons::file_icon_rgba(kind, px * 2)
                    .unwrap_or_else(|| vec![0; (px * px * 16) as usize]);
                image::Handle::from_rgba(px * 2, px * 2, pixels)
            })
            .clone();
        image(handle).width(px as f32).height(px as f32).into()
    }

    pub fn view(&self) -> Element<'_, Msg> {
        let look = self.look;
        let Some(s) = &self.source else {
            return container(
                column![
                    self.picture(Symbol::Messages, 40, look.text_2),
                    text("Messages").size(18).color(look.text),
                    text(
                        "Chatting with the other computers on your home network \
                         comes in a later update. You'll be able to name your \
                         network and see the computers on it here."
                    )
                    .size(14)
                    .color(look.text_2)
                    .align_x(iced::alignment::Horizontal::Center),
                ]
                .spacing(10)
                .align_x(Alignment::Center)
                .max_width(360),
            )
            .center(Length::Fill)
            .into();
        };
        let narrow = self.width < NARROW;
        if narrow && (self.list_open || self.selected.is_empty()) {
            return self.sidebar(s, true);
        }
        let conversation = self.conversation_view(s, narrow);
        if narrow {
            return conversation;
        }
        let mut parts = vec![self.sidebar(s, false), vertical_line(look), conversation];
        if self.rtl {
            parts.reverse();
        }
        Row::with_children(parts).height(Length::Fill).into()
    }

    fn sidebar<'a>(&'a self, s: &'a MockSource, full: bool) -> Element<'a, Msg> {
        let look = self.look;
        let mut col = Column::new().spacing(2);
        let headings = ["Announcements", "Channels", "Direct messages"];
        for (i, heading) in headings.iter().enumerate() {
            let items: Vec<&Conversation> = s
                .conversations()
                .iter()
                .filter(|c| section(c.kind) == i && listed(self.mode, c.kind))
                .collect();
            if items.is_empty() {
                continue;
            }
            col = col.push(
                container(text(*heading).size(12).color(look.text_2)).padding(iced::Padding {
                    top: 12.0,
                    bottom: 4.0,
                    left: 10.0,
                    right: 10.0,
                }),
            );
            for c in items {
                col = col.push(self.sidebar_row(s, c));
            }
        }
        let list = scrollable(col.padding(8)).height(Length::Fill);
        let status = self.status_choice(s);
        let mut sidebar =
            container(column![list, status])
                .height(Length::Fill)
                .style(move |_: &Theme| container::Style {
                    background: Some(Background::Color(look.surface_2)),
                    ..container::Style::default()
                });
        sidebar = if full {
            sidebar.width(Length::Fill)
        } else {
            sidebar.width(SIDEBAR_W)
        };
        sidebar.into()
    }

    fn sidebar_row<'a>(&'a self, s: &'a MockSource, c: &'a Conversation) -> Element<'a, Msg> {
        let look = self.look;
        let active = c.id == self.selected;
        let unread = s.unread(&c.id);
        let leading: Element<'_, Msg> = match c.kind {
            ConversationKind::Direct => {
                let presence = meridian_messages::other_person(s, c)
                    .map_or(Presence::Away, |p| s.presence(&p.id));
                presence_dot(look, presence)
            }
            ConversationKind::Announcements => self.picture(Symbol::Messages, 14, look.text_2),
            _ => text("#").size(15).color(look.text_2).into(),
        };
        let name = text(c.name.clone())
            .size(14)
            .color(look.text)
            .wrapping(iced::widget::text::Wrapping::None)
            .font(if unread > 0 {
                iced::Font {
                    weight: iced::font::Weight::Bold,
                    ..look.font
                }
            } else {
                look.font
            });
        let mut parts: Vec<Element<'_, Msg>> = vec![
            container(leading).width(16).center_x(16).into(),
            container(name).width(Length::Fill).clip(true).into(),
        ];
        if unread > 0 {
            parts.push(count_pill(look, unread));
        }
        if self.rtl {
            parts.reverse();
        }
        button(
            Row::with_children(parts)
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .padding([6, 10])
        .width(Length::Fill)
        .style(move |_, status| {
            let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: (active || hover).then_some(Background::Color(Color {
                    a: if active { 0.18 } else { 0.08 },
                    ..if active { look.accent } else { look.ink }
                })),
                text_color: look.text,
                border: Border {
                    radius: 6.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .on_press(Msg::Select(c.id.clone()))
        .into()
    }

    /// Active or Away, at the bottom of the sidebar (blueprint).
    fn status_choice<'a>(&'a self, s: &'a MockSource) -> Element<'a, Msg> {
        let look = self.look;
        let mine = s.presence(&s.me().id);
        let choice = |p: Presence, label: &'static str| -> Element<'a, Msg> {
            let on = mine == p;
            button(
                row![presence_dot(look, p), text(label).size(13).color(look.text)]
                    .spacing(6)
                    .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(move |_, status| button::Style {
                background: (on || status == button::Status::Hovered).then_some(Background::Color(
                    Color {
                        a: if on { 0.18 } else { 0.08 },
                        ..if on { look.accent } else { look.ink }
                    },
                )),
                text_color: look.text,
                border: Border {
                    radius: 14.0.into(),
                    color: if on {
                        Color {
                            a: 0.5,
                            ..look.accent
                        }
                    } else {
                        look.line
                    },
                    width: 1.0,
                },
                ..button::Style::default()
            })
            .on_press(Msg::Presence(p))
            .into()
        };
        let mut chips = vec![
            choice(Presence::Active, "Active"),
            choice(Presence::Away, "Away"),
        ];
        if self.rtl {
            chips.reverse();
        }
        container(
            column![
                text(s.me().name.clone()).size(12).color(look.text_2),
                Row::with_children(chips).spacing(6)
            ]
            .spacing(6),
        )
        // Room at the bottom for the panel's resize corner (bottom left),
        // so nothing ever covers it.
        .padding(iced::Padding {
            top: 10.0,
            bottom: 22.0,
            left: 12.0,
            right: 12.0,
        })
        .width(Length::Fill)
        .into()
    }

    fn header<'a>(
        &'a self,
        s: &'a MockSource,
        c: &'a Conversation,
        narrow: bool,
    ) -> Element<'a, Msg> {
        let look = self.look;
        let bold = iced::Font {
            weight: iced::font::Weight::Bold,
            ..look.font
        };
        let mut parts: Vec<Element<'_, Msg>> = Vec::new();
        if narrow {
            parts.push(
                plain(
                    look,
                    self.picture(
                        if self.rtl {
                            Symbol::Chevron
                        } else {
                            Symbol::ChevronLeft
                        },
                        16,
                        look.text,
                    ),
                )
                .on_press(Msg::ShowList)
                .into(),
            );
        }
        let prefix = match c.kind {
            ConversationKind::Channel | ConversationKind::Shared => "# ",
            _ => "",
        };
        let name = text(format!("{prefix}{}", c.name))
            .size(15)
            .font(bold)
            .color(look.text)
            .wrapping(iced::widget::text::Wrapping::None);
        // A person's Active/Away, or a shared channel's badge.
        let detail: Option<Element<'_, Msg>> = match c.kind {
            ConversationKind::Direct => meridian_messages::other_person(s, c).map(|p| {
                let presence = s.presence(&p.id);
                row![
                    presence_dot(look, presence),
                    text(match presence {
                        Presence::Active => "Active",
                        Presence::Away => "Away",
                    })
                    .size(12)
                    .color(look.text_2)
                ]
                .spacing(5)
                .align_y(Alignment::Center)
                .into()
            }),
            ConversationKind::Shared => c
                .shared_with
                .as_ref()
                .map(|with| shared_badge(format!("Shared with {with}"))),
            _ => None,
        };
        // Wide: all on one line. Narrower: the detail goes under the name,
        // so the buttons on the right always keep their room; the name is
        // cut at the edge if it has to be.
        let title: Element<'_, Msg> = match detail {
            Some(d) if self.width >= 760.0 => {
                let mut line = vec![name.into(), d];
                if self.rtl {
                    line.reverse();
                }
                Row::with_children(line)
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .into()
            }
            Some(d) => column![name, d].spacing(4).into(),
            None => name.into(),
        };
        parts.push(container(title).width(Length::Fill).clip(true).into());
        // Narrow: the padlock alone, so the buttons keep their room.
        let mut encrypted = row![self.picture(Symbol::Padlock, 13, look.text_2)]
            .spacing(4)
            .align_y(Alignment::Center);
        if self.width >= 680.0 {
            encrypted = encrypted.push(text("Encrypted").size(12).color(look.text_2));
        }
        parts.push(encrypted.into());
        if self.mode == Mode::Compact {
            parts.push(
                plain(
                    look,
                    row![
                        self.picture(Symbol::Screen, 15, look.text),
                        text("Expand").size(13).color(look.text)
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into(),
                )
                .padding([5, 10])
                .on_press(Msg::Expand)
                .into(),
            );
        }
        if self.rtl {
            parts.reverse();
        }
        container(
            Row::with_children(parts)
                .spacing(10)
                .align_y(Alignment::Center),
        )
        .padding([10, 14])
        .width(Length::Fill)
        .clip(true)
        .into()
    }

    fn conversation_view<'a>(&'a self, s: &'a MockSource, narrow: bool) -> Element<'a, Msg> {
        let look = self.look;
        let Some(c) = s.conversation(&self.selected) else {
            return container(text("Choose a conversation.").size(14).color(look.text_2))
                .center(Length::Fill)
                .into();
        };
        let now = meridian_messages::now_ms();
        let offset = dates::local_offset();
        let messages = s.messages(&c.id);
        let mut list = Column::new().spacing(2).padding([10, 14]);
        if messages.is_empty() {
            list = list.push(
                container(
                    text("No messages yet. Say hello!")
                        .size(14)
                        .color(look.text_2),
                )
                .padding(20)
                .center_x(Length::Fill),
            );
        }
        let mut previous: Option<&Message> = None;
        for m in &messages {
            list = list.push(self.message_view(s, previous, m, now, offset));
            previous = Some(m);
        }
        let list = scrollable(list)
            .anchor_bottom()
            .height(Length::Fill)
            .width(Length::Fill);
        column![
            self.header(s, c, narrow),
            horizontal_line(look),
            list,
            horizontal_line(look),
            self.composer(s, c),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn message_view<'a>(
        &'a self,
        s: &'a MockSource,
        previous: Option<&Message>,
        m: &Message,
        now: u64,
        offset: i64,
    ) -> Element<'a, Msg> {
        let look = self.look;
        let body: Element<'_, Msg> = match &m.body {
            Body::Text(t) => text(t.clone()).size(14).color(look.text).into(),
            Body::File(card) => self.card_view(card.clone()),
        };
        let continued = follows_on(previous, m);
        let name = s
            .person(&m.author)
            .map_or_else(|| m.author.clone(), |p| p.name.clone());
        let content: Element<'_, Msg> = if continued {
            body
        } else {
            let mut top = vec![
                text(name.clone())
                    .size(13)
                    .font(iced::Font {
                        weight: iced::font::Weight::Bold,
                        ..look.font
                    })
                    .color(look.text)
                    .into(),
                text(time_label(m.sent, now, offset))
                    .size(11)
                    .color(look.text_2)
                    .into(),
            ];
            if self.rtl {
                top.reverse();
            }
            column![
                Row::with_children(top)
                    .spacing(8)
                    .align_y(Alignment::Center),
                body
            ]
            .spacing(3)
            .into()
        };
        let leading: Element<'_, Msg> = if continued {
            Space::new().width(32).into()
        } else {
            avatar(&name, &m.author)
        };
        let mut parts = vec![leading, container(content).width(Length::Fill).into()];
        if self.rtl {
            parts.reverse();
        }
        container(Row::with_children(parts).spacing(10))
            .padding(iced::Padding {
                top: if continued { 0.0 } else { 8.0 },
                ..iced::Padding::ZERO
            })
            .into()
    }

    /// A file from Nexus: its icon, name and label; clicking opens the
    /// original (blueprint).
    fn card_view(&self, card: FileCard) -> Element<'_, Msg> {
        let look = self.look;
        let mut info = column![
            text(card.name.clone()).size(14).color(look.text),
            row![
                label_chip(look, card.label),
                text(card.department.clone()).size(12).color(look.text_2)
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(4);
        if let Some(g) = card.grant {
            info = info.push(text(g.name()).size(11).color(look.text_2));
        }
        let mut parts = vec![self.file_icon(&card.name, 36), info.into()];
        let path = card.path;
        if self.rtl {
            parts.reverse();
        }
        button(
            Row::with_children(parts)
                .spacing(10)
                .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if status == button::Status::Hovered {
                look.surface_3
            } else {
                look.surface_2
            })),
            text_color: look.text,
            border: Border {
                radius: 8.0.into(),
                color: look.line,
                width: 1.0,
            },
            ..button::Style::default()
        })
        .on_press(Msg::OpenFile(path))
        .into()
    }

    fn composer<'a>(&'a self, s: &'a MockSource, c: &'a Conversation) -> Element<'a, Msg> {
        let look = self.look;
        if let Err(why) = can_post(c, s.me()) {
            // Announcements: the composer is replaced (blueprint).
            return container(text(why.to_string()).size(13).color(look.text_2))
                .padding([14, 14])
                .center_x(Length::Fill)
                .into();
        }
        let input = text_input(&format!("Message {}", c.name), &self.draft)
            .id(COMPOSER)
            .on_input(Msg::Draft)
            .on_submit(Msg::Send)
            .size(14)
            .padding([9, 12])
            .style(move |_: &Theme, _| text_input::Style {
                background: Background::Color(look.surface_2),
                border: Border {
                    radius: 8.0.into(),
                    color: look.line,
                    width: 1.0,
                },
                icon: look.text_2,
                placeholder: look.text_2,
                value: look.text,
                selection: Color {
                    a: 0.35,
                    ..look.accent
                },
            });
        let send = button(text("Send").size(13))
            .padding([8, 14])
            .style(move |_, status| button::Style {
                background: Some(Background::Color(if status == button::Status::Disabled {
                    Color {
                        a: 0.35,
                        ..look.accent
                    }
                } else {
                    look.accent
                })),
                text_color: look.on_accent,
                border: Border {
                    radius: 8.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            })
            .on_press_maybe((!self.draft.trim().is_empty()).then_some(Msg::Send));
        let mut parts: Vec<Element<'_, Msg>> = vec![input.into(), send.into()];
        if self.rtl {
            parts.reverse();
        }
        let mut col = Column::new().spacing(6).push(
            Row::with_children(parts)
                .spacing(8)
                .align_y(Alignment::Center),
        );
        if let Some(p) = &self.problem {
            col = col.push(text(p.clone()).size(12).color(look.red));
        }
        container(col).padding([10, 14]).into()
    }
}

/// The audit log gets the conversation only, never the text (blueprint).
fn record_sent(conversation: String) -> Task<Msg> {
    Task::perform(
        async move {
            if let Ok(client) = meridian_audit::AuditClient::connect().await {
                let e = meridian_audit::Event::MessageSent { conversation };
                if let Err(err) = client.record(&e).await {
                    tracing::warn!("audit: {err}");
                }
            }
        },
        |()| Msg::Done,
    )
}

fn symbols_index(s: Symbol) -> u8 {
    match s {
        Symbol::Messages => 1,
        Symbol::Padlock => 2,
        Symbol::Screen => 3,
        Symbol::Chevron => 4,
        Symbol::ChevronLeft => 5,
        _ => 0,
    }
}

fn plain<'a>(look: Look, content: Element<'a, Msg>) -> button::Button<'a, Msg> {
    button(content).padding(6).style(move |_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hover.then_some(Background::Color(Color {
                a: 0.08,
                ..look.ink
            })),
            text_color: look.text,
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    })
}

/// Green for Active, amber for Away.
pub fn presence_dot<'a, M: 'a>(look: Look, p: Presence) -> Element<'a, M> {
    let colour = match p {
        Presence::Active => look.green,
        Presence::Away => look.amber,
    };
    container(Space::new().width(8).height(8))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(colour)),
            border: Border {
                radius: 4.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// The red count of unread messages.
pub fn count_pill<'a, M: 'a>(look: Look, n: usize) -> Element<'a, M> {
    container(
        text(if n > 99 {
            "99+".to_string()
        } else {
            n.to_string()
        })
        .size(11)
        .color(Color::WHITE),
    )
    .padding([1, 6])
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(look.red)),
        border: Border {
            radius: 9.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

/// The blue "Shared with …" badge (blueprint).
fn shared_badge<'a>(label: String) -> Element<'a, Msg> {
    let blue = Color::from_rgb8(0x3B, 0x82, 0xF6);
    container(text(label).size(11).color(blue))
        .padding([2, 8])
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color { a: 0.15, ..blue })),
            border: Border {
                radius: 10.0.into(),
                color: Color { a: 0.5, ..blue },
                width: 1.0,
            },
            ..container::Style::default()
        })
        .into()
}

/// The label chip: Internal, Confidential (amber), Restricted (red).
fn label_chip<'a>(look: Look, label: Label) -> Element<'a, Msg> {
    let colour = match label {
        Label::Internal => look.accent,
        Label::Confidential => look.amber,
        Label::Restricted => look.red,
    };
    container(text(label.name()).size(11).color(colour))
        .padding([1, 7])
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color { a: 0.14, ..colour })),
            border: Border {
                radius: 9.0.into(),
                color: Color { a: 0.5, ..colour },
                width: 1.0,
            },
            ..container::Style::default()
        })
        .into()
}

/// A round picture with the person's initials.
fn avatar<'a>(name: &str, seed: &str) -> Element<'a, Msg> {
    const COLOURS: [(u8, u8, u8); 6] = [
        (0x2F, 0x6F, 0xD6),
        (0x1E, 0x8A, 0x5A),
        (0xC0, 0x26, 0x6D),
        (0xE0, 0x78, 0x2B),
        (0x6C, 0x63, 0xFF),
        (0x0F, 0x76, 0x6E),
    ];
    let (r, g, b) = COLOURS[colour_index(seed, COLOURS.len())];
    let initials: String = name
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .collect::<String>()
        .to_uppercase();
    container(text(initials).size(12).color(Color::WHITE))
        .width(32)
        .height(32)
        .center_x(32)
        .center_y(32)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color::from_rgb8(r, g, b))),
            border: Border {
                radius: 16.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// Which colour a person's initials circle gets: the same person always
/// the same colour, spread evenly (an FNV-1a hash of their id).
pub fn colour_index(seed: &str, n: usize) -> usize {
    let mut h: u32 = 0x811C_9DC5;
    for b in seed.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    (h as usize) % n.max(1)
}

fn vertical_line<'a>(look: Look) -> Element<'a, Msg> {
    container(Space::new())
        .width(1)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.line)),
            ..container::Style::default()
        })
        .into()
}

fn horizontal_line<'a>(look: Look) -> Element<'a, Msg> {
    container(Space::new())
        .height(1)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(look.line)),
            ..container::Style::default()
        })
        .into()
}

/// Lets a drag area or the window around the chat ignore a click.
pub fn swallow<'a>(content: Element<'a, Msg>) -> Element<'a, Msg> {
    mouse_area(content).on_press(Msg::Done).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(author: &str, sent: u64) -> Message {
        Message {
            conversation: "c".into(),
            author: author.into(),
            sent,
            body: Body::Text("x".into()),
        }
    }

    #[test]
    fn the_drop_down_leaves_announcements_out() {
        assert!(!listed(Mode::Compact, ConversationKind::Announcements));
        assert!(listed(Mode::Expanded, ConversationKind::Announcements));
        for k in [
            ConversationKind::Channel,
            ConversationKind::Shared,
            ConversationKind::Direct,
        ] {
            assert!(listed(Mode::Compact, k));
        }
        // Shared channels sit with the channels.
        assert_eq!(
            section(ConversationKind::Shared),
            section(ConversationKind::Channel)
        );
    }

    #[test]
    fn times_today_yesterday_and_earlier() {
        // 2026-11-24 15:30 UTC.
        let now = 1_795_534_200_000;
        assert_eq!(time_label(now - 60_000, now, 0), "15:29");
        assert_eq!(time_label(now - 20 * 3_600_000, now, 0), "Yesterday");
        assert_eq!(time_label(now - 3 * 86_400_000, now, 0), "21 Nov");
        // An hour east: later on the clock.
        assert_eq!(time_label(now - 60_000, now, 3600), "16:29");
    }

    #[test]
    fn people_in_a_conversation_get_different_colours() {
        let pick = |id: &str| colour_index(id, 6);
        // The made-up Budget team and the person signed in.
        assert_ne!(pick("amina"), pick("ravi"));
        assert_ne!(pick("ravi"), pick("sofia"));
        assert_ne!(pick("amina"), pick("sofia"));
        assert_eq!(pick("ravi"), pick("ravi"));
    }

    #[test]
    fn messages_follow_on_from_the_same_person_shortly_after() {
        let a = msg("ravi", 1_000_000);
        assert!(follows_on(Some(&a), &msg("ravi", 1_060_000)));
        assert!(!follows_on(Some(&a), &msg("ravi", 1_000_000 + 6 * 60_000)));
        assert!(!follows_on(Some(&a), &msg("sofia", 1_010_000)));
        assert!(!follows_on(None, &a));
    }
}
