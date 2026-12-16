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
    button, column, container, image, mouse_area, row, text, text_input, Column, Row,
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
use meridian_config::words::{t, tf};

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
const WORK_PASSWORD: &str = "work-chat-password";

#[derive(Debug, Clone)]
pub enum Msg {
    Select(String),
    Draft(String),
    Send,
    Presence(Presence),
    /// The small speaker button: mute or unmute every Messages sound (D77).
    Mute,
    /// Look for new messages (every second).
    Tick,
    OpenFile(PathBuf),
    Expand,
    /// Narrow windows: back to the list of conversations.
    ShowList,
    /// Home chat (Milestone 17): answer a contact request ("add",
    /// "reject" or "block"), answer a room invitation, the new-room form,
    /// and searching contacts.
    HomeAnswer(String, &'static str),
    HomeInvitation(String, bool),
    NewRoomOpen,
    NewRoomName(String),
    NewRoomPick(String),
    NewRoomCreate,
    NewRoomCancel,
    /// Categories (D75), expanded window only: open the form for a new one
    /// (`None`) or to change one, its name, picking people, Save, Delete,
    /// Cancel.
    CategoryOpen(Option<String>),
    CategoryName(String),
    CategoryPick(String),
    CategorySave,
    CategoryDelete,
    CategoryCancel,
    Search(String),
    /// Work chat (Milestone 18): the sign-in form and its answer.
    WorkAccount(String),
    WorkPassword(String),
    WorkSignIn,
    WorkSignedIn(Result<crate::home_source::KeyStep, String>),
    /// The key backup: "I've saved it", the recovery key box, Unlock and its
    /// answer, "Not now", and the card that opens the box again.
    KeySaved,
    KeyText(String),
    KeyUnlock,
    KeyUnlocked(Result<(), String>),
    KeyLater,
    KeyOpen,
    /// A lost recovery key: the page to make a new one, its password box,
    /// "Make a new key" and its answer, and Back.
    KeyLost,
    KeyPassword(String),
    KeyMakeNew,
    KeyMade(Result<String, String>),
    /// Tab (or Shift+Tab): the next (or previous) box.
    NextField(bool),
    Done,
}

/// What the program around the chat should do after an update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Open the expanded window (the panel's Expand button).
    Expand,
    /// A channel member posted something new (the expanded window plays a
    /// sound for it, D40, unless muted or Do not disturb, D77).
    ChannelMessage,
}

/// Where the conversations come from: the made-up source (organization
/// computers whose IT hasn't set a chat server), or home or work chat
/// (Milestones 17 and 18; `Home` holds either, see its `backend`).
// Only one source exists at a time: its size doesn't matter.
#[allow(clippy::large_enum_variant)]
pub enum Source {
    Mock(MockSource),
    Home(crate::home_source::HomeSource),
}

impl Source {
    pub fn get(&self) -> &dyn MessageSource {
        match self {
            Source::Mock(m) => m,
            Source::Home(h) => h,
        }
    }

    pub fn get_mut(&mut self) -> &mut dyn MessageSource {
        match self {
            Source::Mock(m) => m,
            Source::Home(h) => h,
        }
    }
}

/// A drawn picture: (which, pixels, colour).
type PictureKey = (u8, u32, (u8, u8, u8));

pub struct Chat {
    pub look: Look,
    pub rtl: bool,
    pub mode: Mode,
    /// The width the chat has (the program around it keeps this right).
    pub width: f32,
    /// None on home computers that are not in a home network yet.
    source: Option<Source>,
    /// Home chat: the "new room" form (name, chosen contacts), when open.
    new_room: Option<(String, Vec<String>)>,
    /// Home chat: what is typed in "Search contacts".
    search: String,
    pub selected: String,
    draft: String,
    problem: Option<String>,
    /// Narrow: showing the list of conversations instead of one.
    list_open: bool,
    /// Messages already seen in each conversation (to notice new ones).
    known: BTreeMap<String, usize>,
    pictures: RefCell<HashMap<PictureKey, image::Handle>>,
    /// Work chat, not signed in yet: the sign-in form.
    work: Option<WorkForm>,
    /// The key backup page, when it's showing.
    key: Option<KeyPage>,
    /// A new computer whose earlier messages are still locked.
    needs_key: bool,
    /// The person's categories (D75).
    categories: crate::categories::Categories,
    /// The category form, when open.
    category_form: Option<CategoryForm>,
    /// The speaker button muted Messages (D77).
    pub muted: bool,
}

/// Making or changing a category.
#[derive(Debug, Clone, Default)]
struct CategoryForm {
    /// None: a new one.
    editing: Option<String>,
    name: String,
    picked: Vec<String>,
}

/// The key backup pages (Milestone 18).
enum KeyPage {
    /// Shown once, right after the backup is made.
    Show(String),
    /// A new computer: type the recovery key.
    Ask { key: String, busy: bool },
    /// The key was lost: make a new one (with the work password).
    Lost { password: String, busy: bool },
}

/// The work chat sign-in form.
#[derive(Default)]
struct WorkForm {
    server: String,
    account: String,
    password: String,
    busy: bool,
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
        0 => meridian_config::clock::time(mins / 60, mins % 60),
        1 => t("Yesterday").into(),
        _ => format!(
            "{} {}",
            day.day,
            dates::short_month(day.month)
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
        // Organization computers whose IT set a chat server: work chat
        // (Milestone 18). Not signed in yet: the sign-in form.
        let work_status = if purpose.is_organization() {
            crate::home_source::work_status().filter(|w| w.server.is_some())
        } else {
            None
        };
        let mut work = None;
        let needs_key = work_status
            .as_ref()
            .is_some_and(|w| w.signed_in && w.needs_key);
        // A recovery key not saved yet: shown again until "I've saved it".
        let key = work_status
            .as_ref()
            .filter(|w| w.signed_in)
            .and_then(|w| w.unsaved_key.clone())
            .map(KeyPage::Show);
        let source = if let Some(w) = work_status {
            if !w.signed_in {
                work = Some(WorkForm {
                    server: w.server.unwrap_or_default(),
                    ..WorkForm::default()
                });
            }
            crate::home_source::HomeSource::open_work().map(Source::Home)
        } else if purpose.is_organization() {
            meridian_messages::mock::store_dir().and_then(|d| match MockSource::open(&d) {
                Ok(s) => Some(Source::Mock(s)),
                Err(e) => {
                    tracing::warn!("messages: {e}");
                    None
                }
            })
        } else {
            // Home computers: the home network (Milestone 17).
            crate::home_source::HomeSource::open().map(Source::Home)
        };
        let mut chat = Self {
            look,
            rtl,
            mode,
            width: 800.0,
            source,
            new_room: None,
            search: String::new(),
            selected: String::new(),
            draft: String::new(),
            problem: None,
            list_open: false,
            known: BTreeMap::new(),
            pictures: RefCell::new(HashMap::new()),
            work,
            key,
            needs_key,
            categories: crate::categories::Categories::default(),
            category_form: None,
            muted: crate::message_sounds::muted(),
        };
        chat.categories = crate::categories::Categories::load(chat.is_work());
        let last = current_file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|t| t.trim().to_string());
        chat.selected = conversation
            .or(last)
            .filter(|id| {
                chat.source
                    .as_ref()
                    .and_then(|s| s.get().conversation(id))
                    .is_some_and(|c| listed(mode, c.kind))
            })
            .unwrap_or_else(|| chat.first_choice());
        chat.remember_counts();
        if let Some(s) = chat.source.as_mut().map(Source::get_mut) {
            s.mark_read(&chat.selected);
        }
        remember_current(&chat.selected);
        chat
    }

    /// Something new in a direct message first, then in a channel, then
    /// the first channel.
    fn first_choice(&self) -> String {
        let Some(s) = self.source.as_ref().map(Source::get) else {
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
        if let Some(s) = self.source.as_ref().map(Source::get) {
            self.known = s
                .conversations()
                .iter()
                .map(|c| (c.id.clone(), s.messages(&c.id).len()))
                .collect();
        }
    }

    /// The unread direct messages (the top bar's badge).
    /// When to look for news. Home and work chat say when something
    /// changed, so nothing runs in between; the made-up source is files on
    /// this computer, looked at once a second.
    /// Whether there are any conversations or messages to show yet.
    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }

    /// A height that fits the open conversation list and messages without
    /// leaving a big empty box when there are only a few.
    pub fn preferred_height(&self) -> f32 {
        let base = 132.0_f32;
        let conv_rows = self.known.len() as f32 * 44.0;
        let msg_count = self.known.get(&self.selected).copied().unwrap_or(0) as f32;
        let msg_rows = msg_count * 52.0;
        (base + conv_rows.max(msg_rows)).max(240.0)
    }

    pub fn news(&self) -> iced::Subscription<Msg> {
        match self.source {
            Some(Source::Home(_)) => iced::Subscription::batch([
                iced::Subscription::run(crate::home_source::news).map(|()| Msg::Tick),
                // Looks again now and then, so "Not delivered yet" (D96)
                // shows once half a minute has passed.
                iced::time::every(std::time::Duration::from_secs(15)).map(|_| Msg::Tick),
            ]),
            Some(Source::Mock(_)) => {
                iced::time::every(std::time::Duration::from_secs(1)).map(|_| Msg::Tick)
            }
            None => iced::Subscription::none(),
        }
    }

    pub fn badge(&self) -> usize {
        self.source
            .as_ref()
            .map_or(0, |s| meridian_messages::badge(s.get()))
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
                if let Some(s) = self.source.as_mut().map(Source::get_mut) {
                    s.mark_read(&self.selected);
                }
                return (iced::widget::operation::focus(COMPOSER), None);
            }
            Msg::Draft(t) => {
                self.draft = t;
                self.problem = None;
            }
            Msg::Send => {
                let Some(s) = self.source.as_mut().map(Source::get_mut) else {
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
                if let Some(s) = self.source.as_mut().map(Source::get_mut) {
                    s.set_presence(p);
                }
            }
            Msg::Mute => {
                self.muted = !self.muted;
                crate::message_sounds::set_muted(self.muted);
            }
            Msg::Tick => {
                let Some(s) = self.source.as_mut().map(Source::get_mut) else {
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
            Msg::Search(t) => self.search = t,
            Msg::HomeAnswer(id, answer) => self.home_act("answer", &[&id, answer]),
            Msg::HomeInvitation(room, yes) => {
                self.home_act(if yes { "accept" } else { "decline" }, &[&room]);
                if yes && self.problem.is_none() {
                    return self.update(Msg::Select(format!("room:{room}")));
                }
            }
            Msg::CategoryOpen(which) => {
                self.problem = None;
                // One form at a time: the new-room form closes.
                self.new_room = None;
                self.category_form = Some(match which.and_then(|id| self.categories.get(&id)) {
                    Some(c) => CategoryForm {
                        editing: Some(c.id.clone()),
                        name: c.name.clone(),
                        picked: c.people.clone(),
                    },
                    None => CategoryForm::default(),
                });
            }
            Msg::CategoryName(n) => {
                if let Some(f) = self.category_form.as_mut() {
                    f.name = n;
                }
            }
            Msg::CategoryPick(id) => {
                if let Some(f) = self.category_form.as_mut() {
                    if let Some(i) = f.picked.iter().position(|p| *p == id) {
                        f.picked.remove(i);
                    } else {
                        f.picked.push(id);
                    }
                }
            }
            Msg::CategorySave => {
                if let Some(f) = self.category_form.clone() {
                    let r = match &f.editing {
                        Some(id) => self.categories.change(id, &f.name, &f.picked),
                        None => self.categories.add(&f.name, &f.picked).map(|_| ()),
                    };
                    match r {
                        Ok(()) => {
                            self.save_categories();
                            self.category_form = None;
                        }
                        Err(e) => self.problem = Some(e.to_string()),
                    }
                }
            }
            Msg::CategoryDelete => {
                if let Some(id) = self.category_form.as_ref().and_then(|f| f.editing.clone()) {
                    self.categories.delete(&id);
                    self.save_categories();
                }
                self.category_form = None;
            }
            Msg::CategoryCancel => {
                self.category_form = None;
                self.problem = None;
            }
            Msg::NewRoomOpen => {
                // One form at a time: the category form closes.
                self.category_form = None;
                self.new_room = Some((String::new(), Vec::new()));
            }
            Msg::NewRoomCancel => self.new_room = None,
            Msg::NewRoomName(n) => {
                if let Some((name, _)) = self.new_room.as_mut() {
                    *name = n;
                }
            }
            Msg::NewRoomPick(id) => {
                if let Some((_, picked)) = self.new_room.as_mut() {
                    if let Some(i) = picked.iter().position(|p| *p == id) {
                        picked.remove(i);
                    } else {
                        picked.push(id);
                    }
                }
            }
            Msg::NewRoomCreate => {
                if let Some((name, picked)) = self.new_room.clone() {
                    let mut args: Vec<&str> = vec![&name];
                    args.extend(picked.iter().map(String::as_str));
                    self.home_act("create-room", &args);
                    if self.problem.is_none() {
                        self.new_room = None;
                    }
                }
            }
            Msg::WorkAccount(t) => {
                if let Some(f) = self.work.as_mut() {
                    f.account = t;
                }
                self.problem = None;
            }
            Msg::WorkPassword(t) => {
                if let Some(f) = self.work.as_mut() {
                    f.password = t;
                }
                self.problem = None;
            }
            Msg::NextField(back) => {
                let task = if back {
                    iced::widget::operation::focus_previous()
                } else {
                    iced::widget::operation::focus_next()
                };
                return (task, None);
            }
            Msg::WorkSignIn => {
                if let Some(f) = self.work.as_mut() {
                    // Enter in the account box goes on to the password.
                    if !f.busy && f.password.is_empty() && !f.account.trim().is_empty() {
                        return (iced::widget::operation::focus(WORK_PASSWORD), None);
                    }
                    if f.busy || f.account.trim().is_empty() || f.password.is_empty() {
                        return (Task::none(), None);
                    }
                    f.busy = true;
                    let (user, password) = (f.account.clone(), f.password.clone());
                    return (
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    crate::home_source::work_sign_in(&user, &password)
                                })
                                .await
                                .unwrap_or_else(|e| Err(e.to_string()))
                            },
                            Msg::WorkSignedIn,
                        ),
                        None,
                    );
                }
            }
            Msg::WorkSignedIn(result) => match result {
                Ok(step) => {
                    use crate::home_source::KeyStep;
                    match step {
                        KeyStep::Ready => {}
                        KeyStep::NewKey(k) => self.key = Some(KeyPage::Show(k)),
                        KeyStep::NeedKey => {
                            self.needs_key = true;
                            self.key = Some(KeyPage::Ask {
                                key: String::new(),
                                busy: false,
                            });
                        }
                    }
                    self.work = None;
                    self.problem = None;
                    self.source = crate::home_source::HomeSource::open_work().map(Source::Home);
                    self.selected = self.first_choice();
                    self.remember_counts();
                }
                Err(e) => {
                    if let Some(f) = self.work.as_mut() {
                        f.busy = false;
                        f.password.clear();
                    }
                    self.problem = Some(work_problem(&e));
                }
            },
            Msg::KeySaved => {
                self.key = None;
                self.problem = None;
                return (
                    Task::perform(
                        async {
                            let _ = tokio::task::spawn_blocking(crate::home_source::work_key_saved)
                                .await;
                        },
                        |()| Msg::Done,
                    ),
                    None,
                );
            }
            Msg::KeyLater => {
                self.key = None;
                self.problem = None;
            }
            Msg::KeyOpen => {
                self.key = Some(KeyPage::Ask {
                    key: String::new(),
                    busy: false,
                });
                self.problem = None;
            }
            Msg::KeyLost => {
                self.key = Some(KeyPage::Lost {
                    password: String::new(),
                    busy: false,
                });
                self.problem = None;
            }
            Msg::KeyPassword(t) => {
                if let Some(KeyPage::Lost { password, .. }) = self.key.as_mut() {
                    *password = t;
                }
                self.problem = None;
            }
            Msg::KeyMakeNew => {
                if let Some(KeyPage::Lost { password, busy }) = self.key.as_mut() {
                    if *busy || password.is_empty() {
                        return (Task::none(), None);
                    }
                    *busy = true;
                    let typed = password.clone();
                    return (
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    crate::home_source::work_new_key(&typed)
                                })
                                .await
                                .unwrap_or_else(|e| Err(e.to_string()))
                            },
                            Msg::KeyMade,
                        ),
                        None,
                    );
                }
            }
            Msg::KeyMade(result) => match result {
                Ok(k) => {
                    self.needs_key = false;
                    self.problem = None;
                    self.key = Some(KeyPage::Show(k));
                }
                Err(e) => {
                    if let Some(KeyPage::Lost { busy, password }) = self.key.as_mut() {
                        *busy = false;
                        password.clear();
                    }
                    self.problem = Some(if e.contains("password") {
                        t("Incorrect Password, Try Again").to_string()
                    } else if e.contains("Ask IT") {
                        t("Your organization's chat server signs in another way. Ask IT.").to_string()
                    } else {
                        t("Couldn't reach the chat server. Try again in a moment.").to_string()
                    });
                }
            },
            Msg::KeyText(t) => {
                if let Some(KeyPage::Ask { key, .. }) = self.key.as_mut() {
                    *key = t;
                }
                self.problem = None;
            }
            Msg::KeyUnlock => {
                if let Some(KeyPage::Ask { key, busy }) = self.key.as_mut() {
                    if *busy || key.trim().is_empty() {
                        return (Task::none(), None);
                    }
                    *busy = true;
                    let typed = key.trim().to_string();
                    return (
                        Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    crate::home_source::work_recover(&typed)
                                })
                                .await
                                .unwrap_or_else(|e| Err(e.to_string()))
                            },
                            Msg::KeyUnlocked,
                        ),
                        None,
                    );
                }
            }
            Msg::KeyUnlocked(result) => match result {
                Ok(()) => {
                    self.key = None;
                    self.needs_key = false;
                    self.problem = None;
                }
                Err(e) => {
                    if let Some(KeyPage::Ask { busy, .. }) = self.key.as_mut() {
                        *busy = false;
                    }
                    self.problem = Some(if e.contains("not right") {
                        t("That recovery key is not right. Check it and try again.").to_string()
                    } else {
                        t("Couldn't reach the chat server. Try again in a moment.").to_string()
                    });
                }
            },
            Msg::Done => {}
        }
        (Task::none(), None)
    }

    /// Home or work chat: one action on my book, then look again.
    fn home_act(&mut self, op: &str, args: &[&str]) {
        let backend = self
            .home()
            .map_or(crate::home_source::Backend::Home, |h| h.backend);
        match crate::home_source::act_on(backend, op, args) {
            Ok(()) => {
                self.problem = None;
                if let Some(Source::Home(h)) = self.source.as_mut() {
                    h.changed();
                }
            }
            Err(e) => self.problem = Some(e),
        }
    }

    /// Work chat (categories are kept apart from home chat's).
    fn is_work(&self) -> bool {
        self.home()
            .is_some_and(|h| h.backend == crate::home_source::Backend::Work)
    }

    fn save_categories(&mut self) {
        if let Err(e) = self.categories.save(self.is_work()) {
            self.problem = Some(tf("Couldn't save the categories: {e}", &[("e", &e)]));
        }
    }

    /// A category's heading, with Edit (D75).
    fn category_heading<'a>(&'a self, c: &'a crate::categories::Category) -> Element<'a, Msg> {
        let look = self.look;
        let edit = button(text(t("Edit")).size(12).color(look.text_2))
            .padding([2, 8])
            .style(move |_, status| button::Style {
                background: (status == button::Status::Hovered).then_some(Background::Color(
                    Color {
                        a: 0.08,
                        ..look.ink
                    },
                )),
                text_color: look.text_2,
                border: Border {
                    radius: 6.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            })
            .on_press(Msg::CategoryOpen(Some(c.id.clone())));
        container(
            row![
                text(c.name.clone())
                    .size(12)
                    .color(look.text_2)
                    .width(Length::Fill),
                edit
            ]
            .align_y(Alignment::Center),
        )
        .padding(iced::Padding {
            top: 8.0,
            bottom: 2.0,
            left: 10.0,
            right: 4.0,
        })
        .into()
    }

    /// The form to make or change a category (D75); opened from the menu
    /// ("New category") or a category's "Edit".
    fn category_form<'a>(&'a self, h: &'a crate::home_source::HomeSource) -> Element<'a, Msg> {
        let look = self.look;
        let Some(f) = &self.category_form else {
            return Column::new().into();
        };
        let mut form = Column::new().spacing(6).push(
            text_input(t("Category name, like Family"), &f.name)
                .on_input(Msg::CategoryName)
                .on_submit(Msg::CategorySave)
                .padding([6, 10])
                .size(13),
        );
        let contacts = h.contacts();
        if contacts.is_empty() {
            form = form.push(
                text(t("Add contacts first to put them in it."))
                    .size(12)
                    .color(look.text_2),
            );
        } else {
            form = form.push(text(t("People in it:")).size(12).color(look.text_2));
            for (id, who) in contacts {
                let on = f.picked.contains(&id);
                form = form.push(
                    iced::widget::checkbox(on)
                        .label(who)
                        .size(14)
                        .text_size(13)
                        .on_toggle(move |_| Msg::CategoryPick(id.clone())),
                );
            }
        }
        let mut buttons = Vec::new();
        if f.editing.is_some() {
            buttons.push(home_button(look, t("Delete"), Msg::CategoryDelete, false));
        }
        buttons.push(home_button(look, t("Cancel"), Msg::CategoryCancel, false));
        buttons.push(home_button(look, t("Save"), Msg::CategorySave, true));
        form = form.push(Row::with_children(buttons).spacing(6));
        container(form)
            .padding(8)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.06,
                    ..look.ink
                })),
                border: Border {
                    radius: 8.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into()
    }

    fn home(&self) -> Option<&crate::home_source::HomeSource> {
        match &self.source {
            Some(Source::Home(h)) => Some(h),
            _ => None,
        }
    }

    /// Home chat, at the top of the sidebar: search, requests, invitations.
    fn home_top<'a>(&'a self, h: &'a crate::home_source::HomeSource) -> Column<'a, Msg> {
        let look = self.look;
        let mut col = Column::new().spacing(4);
        col = col.push(
            text_input(t("Search contacts"), &self.search)
                .on_input(Msg::Search)
                .padding([6, 10])
                .size(13),
        );
        if self.needs_key {
            col = col.push(home_card(
                look,
                t("Earlier messages are locked on this computer.").to_string(),
                vec![(t("Enter recovery key"), Msg::KeyOpen, true)],
            ));
        }
        let requests = h.requests();
        let invitations = h.invitations();
        if !requests.is_empty() || !invitations.is_empty() {
            col = col.push(
                container(text(t("Requests")).size(12).color(look.text_2)).padding(iced::Padding {
                    top: 10.0,
                    bottom: 2.0,
                    left: 2.0,
                    right: 2.0,
                }),
            );
        }
        for (id, name) in requests {
            col = col.push(home_card(
                look,
                tf("{name} wants to add you as a contact", &[("name", &name)]),
                vec![
                    (t("Add"), Msg::HomeAnswer(id.clone(), "add"), true),
                    (t("Reject"), Msg::HomeAnswer(id.clone(), "reject"), false),
                    (t("Block"), Msg::HomeAnswer(id, "block"), false),
                ],
            ));
        }
        for (room, name, from) in invitations {
            col = col.push(home_card(
                look,
                tf("{from} invited you to the room {name}", &[("from", &from), ("name", &name)]),
                vec![
                    (t("Join"), Msg::HomeInvitation(room.clone(), true), true),
                    (t("Decline"), Msg::HomeInvitation(room, false), false),
                ],
            ));
        }
        col
    }

    /// Home chat: the form for a new room, opened from the menu ("New
    /// room").
    fn home_new_room<'a>(&'a self, h: &'a crate::home_source::HomeSource) -> Element<'a, Msg> {
        let look = self.look;
        let Some((name, picked)) = &self.new_room else {
            return Column::new().into();
        };
        let mut form = Column::new().spacing(6).push(
            text_input(t("Room name"), name)
                .on_input(Msg::NewRoomName)
                .on_submit(Msg::NewRoomCreate)
                .padding([6, 10])
                .size(13),
        );
        let contacts = h.contacts();
        if contacts.is_empty() {
            form = form.push(
                text(t("Add contacts first to invite them."))
                    .size(12)
                    .color(look.text_2),
            );
        } else {
            form = form.push(text(t("Invite:")).size(12).color(look.text_2));
            for (id, who) in contacts {
                let on = picked.contains(&id);
                form = form.push(
                    iced::widget::checkbox(on)
                        .label(who)
                        .size(14)
                        .text_size(13)
                        .on_toggle(move |_| Msg::NewRoomPick(id.clone())),
                );
            }
        }
        form = form.push(
            row![
                home_button(look, t("Cancel"), Msg::NewRoomCancel, false),
                home_button(look, t("Create"), Msg::NewRoomCreate, true),
            ]
            .spacing(6),
        );
        container(form)
            .padding(8)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.06,
                    ..look.ink
                })),
                border: Border {
                    radius: 8.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .into()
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

    /// Work chat: sign in once with the work account (the server is IT's).
    fn work_form<'a>(&'a self, f: &'a WorkForm) -> Element<'a, Msg> {
        let look = self.look;
        let mut col = column![
            self.picture(Symbol::Messages, 40, look.text_2),
            text(t("Sign in to work chat")).size(18).color(look.text),
            text(tf("Use your work account. Your organization's chat server: {v1}", &[("v1", &f.server)]))
            .size(13)
            .color(look.text_2)
            .align_x(iced::alignment::Horizontal::Center),
            text_input(t("Work account"), &f.account)
                .on_input(Msg::WorkAccount)
                .on_submit(Msg::WorkSignIn)
                .padding([8, 10])
                .size(14),
            text_input(t("Password"), &f.password)
                .id(WORK_PASSWORD)
                .on_input(Msg::WorkPassword)
                .on_submit(Msg::WorkSignIn)
                .secure(true)
                .padding([8, 10])
                .size(14),
        ]
        .spacing(10)
        .align_x(Alignment::Center)
        .max_width(340);
        if let Some(p) = &self.problem {
            col = col.push(text(p.clone()).size(13).color(look.red));
        }
        col = col.push(home_button(
            look,
            if f.busy { t("Signing in…") } else { t("Sign in") },
            Msg::WorkSignIn,
            true,
        ));
        container(col).center(Length::Fill).into()
    }

    /// The key backup pages: the new recovery key (shown once), or the box
    /// to type it on a new computer.
    fn key_page<'a>(&'a self, page: &'a KeyPage) -> Element<'a, Msg> {
        let look = self.look;
        let mut col = column![self.picture(Symbol::Messages, 40, look.text_2)]
            .spacing(10)
            .align_x(Alignment::Center)
            .max_width(380);
        let center = iced::alignment::Horizontal::Center;
        match page {
            KeyPage::Show(k) => {
                col = col
                    .push(text(t("Your recovery key")).size(18).color(look.text))
                    .push(
                        text(
                            t("Write this key down and keep it somewhere safe. You need it \
                             to read your earlier work messages on a new computer. \
                             Nobody else can unlock them for you, not even IT."),
                        )
                        .size(13)
                        .color(look.text_2)
                        .align_x(center),
                    )
                    .push(
                        container(
                            text(k.clone())
                                .size(15)
                                .font(iced::Font::MONOSPACE)
                                .color(look.text)
                                .align_x(center),
                        )
                        .padding(12)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(Color {
                                a: 0.08,
                                ..look.ink
                            })),
                            border: Border {
                                radius: 8.0.into(),
                                ..Border::default()
                            },
                            ..container::Style::default()
                        }),
                    )
                    .push(home_button(look, t("I've saved it"), Msg::KeySaved, true));
            }
            KeyPage::Ask { key, busy } => {
                col = col
                    .push(text(t("Unlock earlier messages")).size(18).color(look.text))
                    .push(
                        text(
                            t("This is a new computer. To read the work messages you got \
                             before, type the recovery key you wrote down when you first \
                             signed in."),
                        )
                        .size(13)
                        .color(look.text_2)
                        .align_x(center),
                    )
                    .push(
                        text_input(t("Recovery key"), key)
                            .on_input(Msg::KeyText)
                            .on_submit(Msg::KeyUnlock)
                            .padding([8, 10])
                            .size(14),
                    );
                if let Some(p) = &self.problem {
                    col = col.push(text(p.clone()).size(13).color(look.red));
                }
                col = col.push(
                    row![
                        home_button(look, t("Not now"), Msg::KeyLater, false),
                        home_button(
                            look,
                            if *busy { t("Unlocking…") } else { t("Unlock") },
                            Msg::KeyUnlock,
                            true
                        ),
                    ]
                    .spacing(8),
                );
                col = col.push(
                    button(text(t("Lost your recovery key?")).size(12).color(look.text_2))
                        .style(|_, _| button::Style::default())
                        .padding([2, 4])
                        .on_press(Msg::KeyLost),
                );
            }
            KeyPage::Lost { password, busy } => {
                col = col
                    .push(text(t("Make a new recovery key")).size(18).color(look.text))
                    .push(
                        text(
                            t("If you can't find your recovery key, you can make a new one. \
                             Your earlier work messages will then stay locked on this \
                             computer and on any new computer, for good. New messages \
                             are kept safe with the new key."),
                        )
                        .size(13)
                        .color(look.text_2)
                        .align_x(center),
                    )
                    .push(
                        text_input(t("Work password"), password)
                            .on_input(Msg::KeyPassword)
                            .on_submit(Msg::KeyMakeNew)
                            .secure(true)
                            .padding([8, 10])
                            .size(14),
                    );
                if let Some(p) = &self.problem {
                    col = col.push(text(p.clone()).size(13).color(look.red));
                }
                col = col.push(
                    row![
                        home_button(look, t("Back"), Msg::KeyOpen, false),
                        home_button(
                            look,
                            if *busy {
                                t("Making a new key…")
                            } else {
                                t("Make a new key")
                            },
                            Msg::KeyMakeNew,
                            true
                        ),
                    ]
                    .spacing(8),
                );
            }
        }
        container(col).center(Length::Fill).into()
    }

    pub fn view(&self) -> Element<'_, Msg> {
        let look = self.look;
        if let Some(f) = &self.work {
            return self.work_form(f);
        }
        if let Some(page) = &self.key {
            return self.key_page(page);
        }
        let Some(s) = self.source.as_ref().map(Source::get) else {
            return container(
                column![
                    self.picture(Symbol::Messages, 40, look.text_2),
                    text(t("Messages")).size(18).color(look.text),
                    text(
                        t("This computer isn't in a home network yet. Set one up in \
                         Settings → Network & Bluetooth → Home network, then chat \
                         with your contacts on the other computers at home.")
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
        let window = Row::with_children(parts).height(Length::Fill);
        match self.menu() {
            Some(menu) => column![menu, window].into(),
            None => window.into(),
        }
    }

    /// The menu under the title bar of the expanded window (your request):
    /// "New room" and "New category", once there's someone to chat with.
    fn menu(&self) -> Option<Element<'_, Msg>> {
        let look = self.look;
        if self.mode != Mode::Expanded || !self.home().is_some_and(|h| h.others()) {
            return None;
        }
        let item = |label: &'static str, msg: Msg| {
            button(text(label).size(13).color(look.text))
                .padding([4, 10])
                .style(move |_, status| button::Style {
                    background: (status == button::Status::Hovered).then_some(Background::Color(
                        Color {
                            a: 0.08,
                            ..look.ink
                        },
                    )),
                    text_color: look.text,
                    border: Border {
                        radius: 6.0.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press(msg)
        };
        let mut items = vec![
            item(t("New room"), Msg::NewRoomOpen).into(),
            item(t("New category"), Msg::CategoryOpen(None)).into(),
        ];
        if self.rtl {
            items.reverse();
        }
        let bar = container(Row::with_children(items).spacing(2))
            .width(Length::Fill)
            .align_x(if self.rtl {
                iced::alignment::Horizontal::Right
            } else {
                iced::alignment::Horizontal::Left
            })
            .padding([3, 6])
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(look.surface_2)),
                ..container::Style::default()
            });
        let line = container(Space::new())
            .width(Length::Fill)
            .height(1)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(look.line)),
                ..container::Style::default()
            });
        Some(column![bar, line].into())
    }

    fn sidebar<'a>(&'a self, s: &'a dyn MessageSource, full: bool) -> Element<'a, Msg> {
        let look = self.look;
        let mut col = Column::new().spacing(2);
        let home = self.home();
        if let Some(h) = home {
            col = col.push(self.home_top(h));
            // The forms the menu opens ("New room", "New category"), at
            // the top of the list (your request).
            if self.mode == Mode::Expanded && h.others() {
                if self.new_room.is_some() {
                    col = col.push(self.home_new_room(h));
                }
                if self
                    .category_form
                    .as_ref()
                    .is_some_and(|f| f.editing.is_none())
                {
                    col = col.push(self.category_form(h));
                }
            }
        }
        let headings = if home.is_some() {
            [t("Announcements"), t("Rooms"), t("Contacts")]
        } else {
            [t("Announcements"), t("Channels"), t("Direct messages")]
        };
        let wanted = self.search.trim().to_lowercase();
        for (i, heading) in headings.iter().enumerate() {
            let items: Vec<&Conversation> = s
                .conversations()
                .iter()
                .filter(|c| section(c.kind) == i && listed(self.mode, c.kind))
                .filter(|c| wanted.is_empty() || c.name.to_lowercase().contains(&wanted))
                .collect();
            let expanded = self.mode == Mode::Expanded;
            // Categories (D75): the expanded window sorts contacts into
            // them; anyone in none stays under "Contacts".
            let grouped = expanded && home.is_some() && i == 2;
            let person_of =
                |c: &Conversation| c.id.strip_prefix("dm:").unwrap_or_default().to_string();
            let items: Vec<&Conversation> = if grouped {
                for cat in self.categories.sorted() {
                    let editing = self
                        .category_form
                        .as_ref()
                        .is_some_and(|f| f.editing.as_deref() == Some(cat.id.as_str()));
                    if editing {
                        if let Some(h) = home {
                            col = col.push(self.category_form(h));
                        }
                        continue;
                    }
                    col = col.push(self.category_heading(cat));
                    for c in items.iter().filter(|c| cat.people.contains(&person_of(c))) {
                        col = col.push(self.sidebar_row(s, c));
                    }
                }
                items
                    .into_iter()
                    .filter(|c| !self.categories.sorted_somewhere(&person_of(c)))
                    .collect()
            } else {
                items
            };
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
        if home.is_some_and(|h| !h.others()) {
            col = col.push(
                container(
                    text(t("Nobody to chat with yet. Add people in Contacts: at home, or anywhere with their QR code."))
                        .size(12)
                        .color(look.text_2),
                )
                .padding([10, 10]),
            );
        }
        if home.is_some() && !wanted.is_empty() {
            col = col.push(
                container(
                    text(t("Only your contacts are searched. Add people in Contacts."))
                        .size(12)
                        .color(look.text_2),
                )
                .padding([6, 10]),
            );
        }
        if let Some(problem) = &self.problem {
            if home.is_some() {
                col = col.push(
                    container(text(problem.clone()).size(12).color(look.red)).padding([6, 10]),
                );
            }
        }
        let list = crate::style::scroll(look, col.padding(8)).height(Length::Fill);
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

    fn sidebar_row<'a>(
        &'a self,
        s: &'a dyn MessageSource,
        c: &'a Conversation,
    ) -> Element<'a, Msg> {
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

    /// Your own status (Active when there is no chat).
    pub fn my_presence(&self) -> Presence {
        self.source
            .as_ref()
            .map(Source::get)
            .map_or(Presence::Active, |s| s.presence(&s.me().id))
    }

    /// Your status (Active, Away or Do not disturb) and the speaker button,
    /// at the bottom of the sidebar (blueprint; D77).
    fn status_choice<'a>(&'a self, s: &'a dyn MessageSource) -> Element<'a, Msg> {
        let look = self.look;
        let mine = s.presence(&s.me().id);
        // One button that goes Active → Away → Do not disturb (your
        // requests).
        let (label, other) = (mine.label(), mine.next());
        let mut inside = vec![
            presence_dot(look, mine),
            text(label).size(13).color(look.text).into(),
        ];
        if self.rtl {
            inside.reverse();
        }
        let toggle: Element<'a, Msg> = button(
            Row::with_children(inside)
                .spacing(6)
                .align_y(Alignment::Center),
        )
        .padding([5, 12])
        .style(move |_, status| button::Style {
            background: Some(Background::Color(Color {
                a: if status == button::Status::Hovered {
                    0.14
                } else {
                    0.07
                },
                ..look.ink
            })),
            text_color: look.text,
            border: Border {
                radius: 14.0.into(),
                color: look.line,
                width: 1.0,
            },
            ..button::Style::default()
        })
        .on_press(Msg::Presence(other))
        .into();
        // The small speaker button (D77): mutes every Messages sound.
        let speaker = if self.muted {
            Symbol::SpeakerMuted
        } else {
            Symbol::Speaker(2)
        };
        let mute: Element<'a, Msg> = button(self.picture(speaker, 16, look.text_2))
            .padding(6)
            .style(move |_, status| button::Style {
                background: (status == button::Status::Hovered).then_some(Background::Color(
                    Color {
                        a: 0.12,
                        ..look.ink
                    },
                )),
                border: Border {
                    radius: 14.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            })
            .on_press(Msg::Mute)
            .into();
        let mut controls = vec![toggle, mute];
        if self.rtl {
            controls.reverse();
        }
        let controls = Row::with_children(controls)
            .spacing(6)
            .align_y(Alignment::Center);
        // Home and work chat: no name above (your earlier request).
        let body: Element<'a, Msg> = if self.home().is_some() {
            controls.into()
        } else {
            column![
                text(s.me().name.clone()).size(12).color(look.text_2),
                controls
            ]
            .spacing(6)
            .into()
        };
        container(body)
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
        s: &'a dyn MessageSource,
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
                    text(presence.label()).size(12).color(look.text_2)
                ]
                .spacing(5)
                .align_y(Alignment::Center)
                .into()
            }),
            ConversationKind::Shared => c
                .shared_with
                .as_ref()
                .map(|with| shared_badge(tf("Shared with {with}", &[("with", &with)]))),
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
            encrypted = encrypted.push(text(t("Encrypted")).size(12).color(look.text_2));
        }
        parts.push(encrypted.into());
        if self.mode == Mode::Compact {
            parts.push(self.expand_button());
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

    /// Expand: opens the larger Messages window (the panel only).
    fn expand_button(&self) -> Element<'_, Msg> {
        let look = self.look;
        plain(
            look,
            row![
                self.picture(Symbol::Screen, 15, look.text),
                text(t("Expand")).size(13).color(look.text)
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        )
        .padding([5, 10])
        .on_press(Msg::Expand)
        .into()
    }

    fn conversation_view<'a>(&'a self, s: &'a dyn MessageSource, narrow: bool) -> Element<'a, Msg> {
        let look = self.look;
        let Some(c) = s.conversation(&self.selected) else {
            let empty = container(text(t("Choose a conversation.")).size(14).color(look.text_2))
                .center(Length::Fill);
            if self.mode != Mode::Compact {
                return empty.into();
            }
            // Expand is here too, so the larger window (with its menu: "New
            // room", "New category")
            // can be opened before there are any conversations.
            let mut top = vec![
                Space::new().width(Length::Fill).into(),
                self.expand_button(),
            ];
            if self.rtl {
                top.reverse();
            }
            return column![
                container(Row::with_children(top).align_y(Alignment::Center))
                    .padding([10, 14])
                    .width(Length::Fill),
                empty,
            ]
            .into();
        };
        let now = meridian_messages::now_ms();
        let offset = dates::local_offset();
        let messages = s.messages(&c.id);
        let mut list = Column::new().spacing(2).padding([10, 14]);
        if messages.is_empty() {
            list = list.push(
                container(
                    text(t("No messages yet. Say hello!"))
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
        let list = crate::style::scroll(look, list)
            .anchor_bottom()
            .height(Length::Fill)
            .width(Length::Fill);
        let mut parts = column![self.header(s, c, narrow), horizontal_line(look), list];
        // Their computer is off or asleep (D96).
        if let Some(note) = meridian_messages::not_delivered_note(&s.not_delivered(&c.id)) {
            parts = parts.push(
                container(text(note).size(12).color(look.text_2))
                    .padding([6, 14])
                    .width(Length::Fill),
            );
        }
        parts
            .push(horizontal_line(look))
            .push(self.composer(s, c))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn message_view<'a>(
        &'a self,
        s: &'a dyn MessageSource,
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

    fn composer<'a>(&'a self, s: &'a dyn MessageSource, c: &'a Conversation) -> Element<'a, Msg> {
        let look = self.look;
        if let Err(why) = can_post(c, s.me()) {
            // Announcements: the composer is replaced (blueprint).
            return container(text(why.to_string()).size(13).color(look.text_2))
                .padding([14, 14])
                .center_x(Length::Fill)
                .into();
        }
        let input = text_input(&tf("Message {v1}", &[("v1", &c.name)]), &self.draft)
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
        let send = button(text(t("Send")).size(13))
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
        Symbol::Speaker(_) => 6,
        Symbol::SpeakerMuted => 7,
        _ => 0,
    }
}

/// A small button for home chat's cards and forms; `main` is the accent one.
fn home_button<'a>(look: Look, label: &'a str, msg: Msg, main: bool) -> Element<'a, Msg> {
    button(text(label).size(12))
        .padding([4, 10])
        .style(move |_, status| {
            let hover = status == button::Status::Hovered;
            button::Style {
                background: Some(Background::Color(if main {
                    if hover {
                        crate::style::over(Color::WHITE, 0.12, look.accent)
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

/// A request or invitation with its answers.
/// The server's answer to a failed sign-in, in plain words.
fn work_problem(e: &str) -> String {
    let lower = e.to_lowercase();
    if lower.contains("forbidden") || lower.contains("invalid") || lower.contains("password") {
        t("Incorrect Password, Try Again").to_string()
    } else if lower.contains("connect") || lower.contains("dns") || lower.contains("timed out") {
        t("Can't reach your organization's chat server. Check the network and try again.").to_string()
    } else {
        e.to_string()
    }
}

fn home_card<'a>(
    look: Look,
    words: String,
    answers: Vec<(&'a str, Msg, bool)>,
) -> Element<'a, Msg> {
    let mut buttons = Row::new().spacing(6);
    for (label, msg, main) in answers {
        buttons = buttons.push(home_button(look, label, msg, main));
    }
    container(column![text(words).size(13).color(look.text), buttons].spacing(6))
        .padding(8)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(Color {
                a: 0.12,
                ..look.accent
            })),
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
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

/// Green for Active, amber for Away, red for Do not disturb.
pub fn presence_dot<'a, M: 'a>(look: Look, p: Presence) -> Element<'a, M> {
    let colour = match p {
        Presence::Active => look.green,
        Presence::Away => look.amber,
        Presence::DoNotDisturb => look.red,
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
        // 12-hour, the default (D98).
        assert_eq!(time_label(now - 60_000, now, 0), "3:29 PM");
        assert_eq!(time_label(now - 20 * 3_600_000, now, 0), "Yesterday");
        assert_eq!(time_label(now - 3 * 86_400_000, now, 0), "21 Nov");
        // An hour east: later on the clock.
        assert_eq!(time_label(now - 60_000, now, 3600), "4:29 PM");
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
