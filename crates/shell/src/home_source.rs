//! Messages on home computers (Milestone 17, D57/D58): the home network's
//! chat behind the same `MessageSource` interface the made-up source uses,
//! plus what only home chat has (contact requests, room invitations,
//! creating rooms).
//!
//! It talks to `meridian-daemon` (`org.meridian.HomeNet1`, system bus),
//! which keeps each person's book and only ever gives a person their own.
//!
//! Organization computers use the same screens for work chat (Milestone 18,
//! D58): the user daemon's `org.meridian.WorkChat1` (session bus) gives the
//! same book, from the organization's own chat server. [`Backend`] says
//! which one a source talks to.
//!
//! Conversation ids: `everyone`, `room:ID`, `dm:PERSON`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use meridian_homenet::book::{Book, ContactState, Conversation as HConv, EVERYONE};
use meridian_messages::{
    Body, Conversation, ConversationKind, Message, MessageSource, Person, Presence, SendError,
};

const NAME: &str = "org.meridian.Daemon";
const PATH: &str = "/org/meridian/HomeNet";
const IFACE: &str = "org.meridian.HomeNet1";

const WORK_NAME: &str = "org.meridian.Settings";
const WORK_PATH: &str = "/org/meridian/WorkChat";
const WORK_IFACE: &str = "org.meridian.WorkChat1";

/// Which chat a source talks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// The home network (Milestone 17), on home computers.
    Home,
    /// The organization's chat server (Milestone 18), on organization
    /// computers.
    Work,
}

/// Calls the home network service and waits for the answer.
pub fn call(method: &'static str, args: (String, Vec<String>)) -> Result<String, String> {
    call_on(Backend::Home, method, args)
}

/// Calls the chat service and waits for the answer. Runs on its own thread
/// with its own small runtime, so it works from anywhere (including inside
/// the screen's own runtime).
pub fn call_on(
    backend: Backend,
    method: &'static str,
    args: (String, Vec<String>),
) -> Result<String, String> {
    std::thread::spawn(move || -> Result<String, String> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        rt.block_on(async move {
            let reply = if backend == Backend::Work {
                let conn = zbus::Connection::session()
                    .await
                    .map_err(|e| e.to_string())?;
                let at = |m| (Some(WORK_NAME), WORK_PATH, Some(WORK_IFACE), m);
                match method {
                    "Status" | "Book" | "SignOut" | "KeySaved" => {
                        let (n, p, i, m) = at(method);
                        conn.call_method(n, p, i, m, &()).await
                    }
                    "Search" | "Recover" | "NewKey" => {
                        let (n, p, i, m) = at(method);
                        conn.call_method(n, p, i, m, &(args.0,)).await
                    }
                    "SetRole" => {
                        let (n, p, i, m) = at(method);
                        let admin = args.1.first().is_some_and(|r| r == "admin");
                        conn.call_method(n, p, i, m, &(args.0, admin)).await
                    }
                    "SignIn" => {
                        let (n, p, i, m) = at(method);
                        let password = args.1.first().cloned().unwrap_or_default();
                        conn.call_method(n, p, i, m, &(args.0, password)).await
                    }
                    _ => {
                        let (n, p, i, _) = at(method);
                        conn.call_method(n, p, i, "Act", &(args.0, args.1)).await
                    }
                }
            } else {
                let conn = zbus::Connection::system()
                    .await
                    .map_err(|e| e.to_string())?;
                match method {
                    "Status" | "Book" | "Leave" | "ShowCode" | "FriendCode" => {
                        conn.call_method(Some(NAME), PATH, Some(IFACE), method, &())
                            .await
                    }
                    "Create" | "Join" => {
                        conn.call_method(Some(NAME), PATH, Some(IFACE), method, &(args.0,))
                            .await
                    }
                    _ => {
                        conn.call_method(Some(NAME), PATH, Some(IFACE), "Act", &(args.0, args.1))
                            .await
                    }
                }
            };
            let reply = reply.map_err(|e| match e {
                zbus::Error::MethodError(_, Some(detail), _) => detail,
                other => other.to_string(),
            })?;
            Ok(reply.body().deserialize::<String>().unwrap_or_default())
        })
    })
    .join()
    .map_err(|_| "the request stopped".to_string())?
}

/// The service's network status.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
pub struct Status {
    pub network: Option<String>,
    pub computer: String,
    pub computers: usize,
    pub code: Option<String>,
    /// Tor (D75): "starting", "ready", "offline" or "off".
    #[serde(default)]
    pub tor: String,
}

/// My friend code (D75), in groups of four; empty until Tor has made my
/// address.
pub fn friend_code() -> String {
    call("FriendCode", (String::new(), Vec::new())).unwrap_or_default()
}

pub fn status() -> Option<Status> {
    let text = match call("Status", (String::new(), Vec::new())) {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!("home network: status: {e}");
            return None;
        }
    };
    match serde_json::from_str(&text) {
        Ok(s) => Some(s),
        Err(e) => {
            tracing::warn!("home network: status not understood: {e}");
            None
        }
    }
}

/// Runs one action on my book (see the service's `Act`).
pub fn act(op: &str, args: &[&str]) -> Result<(), String> {
    act_on(Backend::Home, op, args)
}

/// Runs one action on my book, on home or work chat.
pub fn act_on(backend: Backend, op: &str, args: &[&str]) -> Result<(), String> {
    call_on(
        backend,
        "Act",
        (op.to_string(), args.iter().map(|a| a.to_string()).collect()),
    )
    .map(|_| ())
}

/// Work chat's status (Milestone 18).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
pub struct WorkStatus {
    pub organization: bool,
    /// The chat server IT set (None: not set up yet).
    pub server: Option<String>,
    pub signed_in: bool,
    pub me: Option<String>,
    /// True on a new computer until the recovery key is typed in: earlier
    /// encrypted messages can't be read yet.
    #[serde(default)]
    pub needs_key: bool,
    /// The new recovery key, until the person says they saved it.
    #[serde(default)]
    pub unsaved_key: Option<String>,
    /// Milestone 19: this person's role, "admin" or "user"; None until the
    /// organization's first Admin has signed in.
    #[serde(default)]
    pub role: Option<String>,
    /// The Admins: account → whether it is the first Admin.
    #[serde(default)]
    pub admins: std::collections::BTreeMap<String, bool>,
}

impl WorkStatus {
    pub fn is_admin(&self) -> bool {
        self.role.as_deref() == Some("admin")
    }

    /// Whether this person is the organization's first Admin.
    pub fn is_first_admin(&self) -> bool {
        self.me
            .as_ref()
            .is_some_and(|me| self.admins.get(me).copied().unwrap_or(false))
    }
}

/// An Admin makes `who` an Admin or a User (Milestone 19).
pub fn work_set_role(who: &str, admin: bool) -> Result<(), String> {
    let role = if admin { "admin" } else { "user" };
    call_on(
        Backend::Work,
        "SetRole",
        (who.to_string(), vec![role.to_string()]),
    )
    .map(|_| ())
}

pub fn work_status() -> Option<WorkStatus> {
    let text = call_on(Backend::Work, "Status", (String::new(), Vec::new()))
        .map_err(|e| tracing::warn!("work chat: status: {e}"))
        .ok()?;
    serde_json::from_str(&text).ok()
}

/// What happened to the key backup when signing in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyStep {
    /// Nothing to do.
    Ready,
    /// A new key backup was made: show this recovery key to the person once.
    NewKey(String),
    /// This is a new computer: ask for the recovery key.
    NeedKey,
}

/// Signs in to work chat with the work account.
pub fn work_sign_in(user: &str, password: &str) -> Result<KeyStep, String> {
    let text = call_on(
        Backend::Work,
        "SignIn",
        (user.to_string(), vec![password.to_string()]),
    )?;
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    if let Some(key) = v.get("recovery_key").and_then(|k| k.as_str()) {
        return Ok(KeyStep::NewKey(key.to_string()));
    }
    if v.get("needs_key").and_then(|k| k.as_bool()) == Some(true) {
        return Ok(KeyStep::NeedKey);
    }
    Ok(KeyStep::Ready)
}

/// The person saved their recovery key: it's no longer shown.
pub fn work_key_saved() {
    if let Err(e) = call_on(Backend::Work, "KeySaved", (String::new(), Vec::new())) {
        tracing::warn!("work chat: key saved: {e}");
    }
}

/// The recovery key was lost: makes a new one with the work password.
pub fn work_new_key(password: &str) -> Result<String, String> {
    call_on(Backend::Work, "NewKey", (password.to_string(), Vec::new()))
        .map(|k| k.trim().to_string())
}

/// Unlocks earlier messages on a new computer with the recovery key.
pub fn work_recover(key: &str) -> Result<(), String> {
    call_on(Backend::Work, "Recover", (key.to_string(), Vec::new())).map(|_| ())
}

/// People in the organization's directory: (id, name).
pub fn work_search(term: &str) -> Result<Vec<(String, String)>, String> {
    let text = call_on(Backend::Work, "Search", (term.to_string(), Vec::new()))?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn read_file(backend: Backend) -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let name = match backend {
        Backend::Home => "home-chat-read.json",
        Backend::Work => "work-chat-read.json",
    };
    Some(PathBuf::from(home).join(".local/state/meridian").join(name))
}

pub struct HomeSource {
    pub backend: Backend,
    network: String,
    pub book: Book,
    raw: String,
    me: Person,
    people: Vec<Person>,
    conversations: Vec<Conversation>,
    /// How many messages of each conversation have been seen.
    read: HashMap<String, usize>,
    /// The newest copy of my book, fetched in the background when the
    /// service says something changed, so the window never waits for the
    /// service while it checks for news (it waited before, and keys typed
    /// meanwhile were lost).
    latest: Arc<Mutex<Option<String>>>,
}

/// Wakes the screen when a newer copy of my book is waiting (see
/// [`news`]).
static NEWS: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Waits for news, then says so; the screen takes the new copy with
/// `refresh`. Nothing runs while nothing changes.
pub fn news() -> impl futures_util::Stream<Item = ()> {
    futures_util::stream::unfold((), |()| async {
        NEWS.notified().await;
        Some(((), ()))
    })
}

/// Keeps my book up to date while the source is open: fetched once at the
/// start, then again only when the chat service says something changed
/// (its `Changed` signal), plus once a minute in case a signal was missed
/// (the service restarted, say). One connection is kept the whole time.
fn fetch_in_background(backend: Backend, latest: Weak<Mutex<Option<String>>>) {
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        rt.block_on(async move {
            // Starts again after a lost connection, a little later.
            while latest.strong_count() > 0 {
                watch(backend, &latest).await;
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        });
    });
}

/// One connection's worth of [`fetch_in_background`]; returns when the
/// connection is lost or the source is closed.
async fn watch(backend: Backend, latest: &Weak<Mutex<Option<String>>>) {
    use futures_util::StreamExt;
    let (conn, name, path, iface) = if backend == Backend::Work {
        (zbus::Connection::session().await, WORK_NAME, WORK_PATH, WORK_IFACE)
    } else {
        (zbus::Connection::system().await, NAME, PATH, IFACE)
    };
    let Ok(conn) = conn else { return };
    let Ok(rule) = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(iface)
        .and_then(|b| b.path(path))
        .and_then(|b| b.member("Changed"))
        .map(|b| b.build())
    else {
        return;
    };
    let Ok(mut signals) = zbus::MessageStream::for_match_rule(rule, &conn, Some(16)).await else {
        return;
    };
    // The copy last handed over: the service tells everyone when anyone's
    // book changes, so the screen is only woken when mine did.
    let mut last = String::new();
    loop {
        let Some(slot) = latest.upgrade() else { return };
        if let Ok(reply) = conn
            .call_method(Some(name), path, Some(iface), "Book", &())
            .await
        {
            let raw = reply.body().deserialize::<String>().unwrap_or_default();
            if raw != last {
                last.clone_from(&raw);
                if let Ok(mut s) = slot.lock() {
                    *s = Some(raw);
                }
                NEWS.notify_one();
            }
        }
        drop(slot);
        tokio::select! {
            signal = signals.next() => match signal {
                Some(Ok(_)) => {}
                _ => return,
            },
            () = tokio::time::sleep(std::time::Duration::from_secs(60)) => {}
        }
    }
}

fn person(id: &str, name: &str) -> Person {
    Person {
        id: id.to_string(),
        name: name.to_string(),
        department: String::new(),
        director: false,
        external: false,
    }
}

/// The ids Messages uses for a home conversation, and back.
pub fn conv_id(c: &HConv) -> String {
    match c {
        HConv::Room(r) if r == EVERYONE => EVERYONE.to_string(),
        HConv::Room(r) => format!("room:{r}"),
        HConv::Direct(p) => format!("dm:{p}"),
    }
}

pub fn from_id(id: &str) -> Option<HConv> {
    if id == EVERYONE {
        Some(HConv::Room(EVERYONE.into()))
    } else if let Some(r) = id.strip_prefix("room:") {
        Some(HConv::Room(r.into()))
    } else {
        id.strip_prefix("dm:").map(|p| HConv::Direct(p.into()))
    }
}

/// Anybody to chat with (see [`HomeSource::others`]).
fn has_others(book: &Book) -> bool {
    book.network.iter().any(|(id, _)| *id != book.me)
        || book
            .contacts
            .iter()
            .any(|c| c.state == ContactState::Accepted)
        || !book.rooms.is_empty()
}

impl HomeSource {
    /// The chat this computer uses: the home network on a personal
    /// computer, work chat on an organization computer once its server is
    /// set (the top bar's unread count and the status panel's Do not
    /// disturb tile, D102). `None` when there is none.
    pub fn open_mine() -> Option<Self> {
        let (purpose, _) =
            meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
        if !purpose.is_organization() {
            return Self::open();
        }
        match work_status() {
            Some(w) if w.server.is_some() => Self::open_work(),
            _ => None,
        }
    }

    /// Opens home chat; None when the service can't be reached. Works
    /// without a home network too: friends anywhere (D75).
    pub fn open() -> Option<Self> {
        let status = status()?;
        Self::start(Backend::Home, status.network.unwrap_or_default())
    }

    /// Opens work chat; None when not signed in (or the service can't be
    /// reached).
    pub fn open_work() -> Option<Self> {
        let status = work_status()?;
        if !status.signed_in {
            return None;
        }
        // The network's name is the server's (like "chat.example.org").
        let server = status.server.unwrap_or_default();
        let name = server
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_string();
        Self::start(Backend::Work, name)
    }

    fn start(backend: Backend, network: String) -> Option<Self> {
        let mut s = Self {
            backend,
            network,
            book: Book::default(),
            raw: String::new(),
            me: person("", ""),
            people: Vec::new(),
            conversations: Vec::new(),
            read: read_file(backend)
                .and_then(|f| std::fs::read_to_string(f).ok())
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default(),
            latest: Arc::new(Mutex::new(None)),
        };
        s.reload();
        fetch_in_background(backend, Arc::downgrade(&s.latest));
        Some(s)
    }

    /// Fetches my book again (waiting for the answer); true if anything
    /// changed.
    fn reload(&mut self) -> bool {
        let Ok(raw) = call_on(self.backend, "Book", (String::new(), Vec::new())) else {
            return false;
        };
        self.apply(raw)
    }

    /// Takes in a copy of my book; true if anything changed.
    fn apply(&mut self, raw: String) -> bool {
        if raw == self.raw {
            return false;
        }
        let Ok(book) = serde_json::from_str::<Book>(&raw) else {
            return false;
        };
        self.raw = raw;
        self.me = person(&book.me, &book.my_name);
        self.people = book.network.iter().map(|(id, n)| person(id, n)).collect();
        for c in &book.contacts {
            if !self.people.iter().any(|p| p.id == c.id) {
                self.people.push(person(&c.id, &c.name));
            }
        }
        // People met in rooms, from anywhere (D75).
        for l in &book.links {
            if !self.people.iter().any(|p| p.id == l.id) {
                self.people.push(person(&l.id, &book.name_of(&l.id)));
            }
        }
        // Everyone, then rooms, then my contacts. Nobody else on the
        // home network: no rooms at all (your request). Work chat has no
        // Everyone room; its rooms live on the organization's server.
        let home = self.backend == Backend::Home;
        let alone = home && !has_others(&book);
        let on_network = book.network.iter().any(|(id, _)| *id != book.me);
        let mut list = Vec::new();
        if home && on_network {
            list.push(Conversation {
                id: EVERYONE.into(),
                name: "Everyone".into(),
                kind: ConversationKind::Channel,
                members: book.network.iter().map(|(id, _)| id.clone()).collect(),
                shared_with: None,
            });
        }
        for r in &book.rooms {
            if !alone && r.members.contains(&book.me) {
                list.push(Conversation {
                    id: format!("room:{}", r.id),
                    name: r.name.clone(),
                    kind: ConversationKind::Channel,
                    members: r.members.clone(),
                    shared_with: None,
                });
            }
        }
        let mut contacts: Vec<_> = book
            .contacts
            .iter()
            .filter(|c| c.state == ContactState::Accepted)
            .collect();
        contacts.sort_by_key(|c| c.name.to_lowercase());
        for c in contacts {
            list.push(Conversation {
                id: format!("dm:{}", c.id),
                name: c.name.clone(),
                kind: ConversationKind::Direct,
                members: vec![book.me.clone(), c.id.clone()],
                shared_with: None,
            });
        }
        self.conversations = list;
        self.book = book;
        true
    }

    fn save_read(&self) {
        if let Some(f) = read_file(self.backend) {
            if let Some(dir) = f.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(f, serde_json::to_string(&self.read).unwrap_or_default());
        }
    }

    /// Whether there is anybody to chat with: someone on the home network,
    /// a contact from anywhere, or a room (always, for work chat: the
    /// organization is there).
    pub fn others(&self) -> bool {
        self.backend == Backend::Work || has_others(&self.book)
    }

    /// Contact requests waiting for my answer: (id, name).
    pub fn requests(&self) -> Vec<(String, String)> {
        self.book
            .contacts
            .iter()
            .filter(|c| c.state == ContactState::Incoming)
            .map(|c| (c.id.clone(), c.name.clone()))
            .collect()
    }

    /// Room invitations waiting for my answer: (room, room name, from).
    pub fn invitations(&self) -> Vec<(String, String, String)> {
        self.book
            .invitations
            .iter()
            .map(|i| (i.room.clone(), i.name.clone(), self.book.name_of(&i.from)))
            .collect()
    }

    /// My contacts I can invite: (id, name). Work chat: everyone in the
    /// organization's directory (Milestone 19).
    pub fn contacts(&self) -> Vec<(String, String)> {
        if self.backend == Backend::Work {
            let blocked = |id: &str| {
                self.book
                    .contact(id)
                    .is_some_and(|c| c.state == ContactState::Blocked)
            };
            let mut out: Vec<_> = self
                .book
                .network
                .iter()
                .filter(|(id, _)| *id != self.book.me && !blocked(id))
                .cloned()
                .collect();
            out.sort_by_key(|(_, n)| n.to_lowercase());
            return out;
        }
        let mut out: Vec<_> = self
            .book
            .contacts
            .iter()
            .filter(|c| c.state == ContactState::Accepted)
            .map(|c| (c.id.clone(), c.name.clone()))
            .collect();
        out.sort_by_key(|(_, n)| n.to_lowercase());
        out
    }

    /// Something was changed through the service: look again now.
    pub fn changed(&mut self) {
        self.raw.clear();
        self.reload();
    }
}

impl MessageSource for HomeSource {
    fn network_name(&self) -> &str {
        &self.network
    }

    fn me(&self) -> &Person {
        &self.me
    }

    fn person(&self, id: &str) -> Option<&Person> {
        if id == self.me.id {
            return Some(&self.me);
        }
        self.people.iter().find(|p| p.id == id)
    }

    fn conversations(&self) -> &[Conversation] {
        &self.conversations
    }

    fn messages(&self, conversation: &str) -> Vec<Message> {
        let Some(c) = from_id(conversation) else {
            return Vec::new();
        };
        self.book
            .conversation(&c)
            .into_iter()
            .map(|m| Message {
                conversation: conversation.to_string(),
                author: m.author.clone(),
                sent: m.sent,
                body: Body::Text(m.text.clone()),
            })
            .collect()
    }

    fn send(&mut self, conversation: &str, text: &str) -> Result<Message, SendError> {
        if text.trim().is_empty() {
            return Err(SendError::Empty);
        }
        let (kind, target) = match from_id(conversation) {
            Some(HConv::Direct(p)) => ("direct", p),
            Some(HConv::Room(r)) => ("room", r),
            None => return Err(SendError::NoSuchConversation),
        };
        act_on(self.backend, "send", &[kind, &target, text]).map_err(SendError::Saving)?;
        self.changed();
        self.mark_read(conversation);
        Ok(Message {
            conversation: conversation.to_string(),
            author: self.me.id.clone(),
            sent: 0,
            body: Body::Text(text.to_string()),
        })
    }

    fn mark_read(&mut self, conversation: &str) {
        let n = self.messages(conversation).len();
        if self.read.get(conversation) != Some(&n) {
            self.read.insert(conversation.to_string(), n);
            self.save_read();
        }
    }

    fn unread(&self, conversation: &str) -> usize {
        let all = self.messages(conversation);
        let seen = self.read.get(conversation).copied().unwrap_or(0);
        all.iter()
            .skip(seen)
            .filter(|m| m.author != self.me.id)
            .count()
    }

    /// Who hasn't received this conversation's messages after half a
    /// minute: their computer is off or asleep (D96).
    fn not_delivered(&self, conversation: &str) -> Vec<String> {
        let Some(c) = from_id(conversation) else {
            return Vec::new();
        };
        self.book
            .not_delivered(&c, meridian_messages::now_ms(), 30_000)
            .into_iter()
            .map(|id| {
                self.person(&id)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "Someone".to_string())
            })
            .collect()
    }

    /// Active, Away or Do not disturb, as each person last said (D77).
    fn presence(&self, person: &str) -> Presence {
        Presence::from_code(self.book.status_of(person))
    }

    /// Tells my contacts (through the chat service).
    fn set_presence(&mut self, presence: Presence) {
        match act_on(self.backend, "status", &[presence.code()]) {
            Ok(()) => self.changed(),
            Err(e) => tracing::warn!("status: {e}"),
        }
    }

    /// Uses the copy fetched in the background: never waits.
    fn refresh(&mut self) -> bool {
        let newest = self.latest.lock().ok().and_then(|mut s| s.take());
        match newest {
            Some(raw) => self.apply(raw),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pretend work chat service: counts how often the book is asked
    /// for and hands out whatever book it holds.
    struct FakeChat {
        asked: Arc<std::sync::atomic::AtomicUsize>,
        book: Arc<Mutex<String>>,
    }

    #[zbus::interface(name = "org.meridian.WorkChat1")]
    impl FakeChat {
        fn book(&self) -> String {
            self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.book.lock().map(|b| b.clone()).unwrap_or_default()
        }
        #[zbus(signal)]
        async fn changed(emitter: &zbus::object_server::SignalEmitter<'_>) -> zbus::Result<()>;
    }

    /// News comes when the service says so, and only then: no asking every
    /// second. Needs a session bus (run with `dbus-run-session`).
    #[test]
    #[ignore = "needs a D-Bus session bus"]
    fn news_comes_from_the_changed_signal() -> Result<(), Box<dyn std::error::Error>> {
        use futures_util::StreamExt;
        use std::sync::atomic::Ordering::SeqCst;
        let rt = tokio::runtime::Runtime::new()?;
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let book = Arc::new(Mutex::new(serde_json::to_string(&Book::new("me", "Me"))?));
        let fake = FakeChat {
            asked: asked.clone(),
            book: book.clone(),
        };
        let conn = rt.block_on(
            zbus::connection::Builder::session()?
                .name(WORK_NAME)?
                .serve_at(WORK_PATH, fake)?
                .build(),
        )?;
        let iface = rt.block_on(
            conn.object_server()
                .interface::<_, FakeChat>(WORK_PATH),
        )?;
        let Some(mut source) = HomeSource::start(Backend::Work, "test".into()) else {
            return Err("no source".into());
        };
        let mut news = Box::pin(news());
        // The first look, then quiet: a few seconds pass with no asking.
        rt.block_on(async { tokio::time::sleep(std::time::Duration::from_secs(4)).await });
        let quiet = asked.load(SeqCst);
        assert!(quiet <= 2, "asked {quiet} times");
        let mut woken = |wait_ms| {
            rt.block_on(async {
                tokio::time::timeout(std::time::Duration::from_millis(wait_ms), news.next())
                    .await
                    .is_ok()
            })
        };
        let emit = || {
            rt.block_on(async {
                let _ = FakeChat::changed(iface.signal_emitter()).await;
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            });
        };
        // The first copy woke the screen once.
        assert!(woken(100));
        source.refresh();
        // Someone else's book changed: the service says so, mine is the
        // same, so the screen isn't woken.
        emit();
        assert_eq!(asked.load(SeqCst), quiet + 1);
        assert!(!woken(300));
        assert!(!source.refresh());
        // My book changed: woken, and the new copy is there.
        let mut newer = Book::new("me", "Me again");
        newer.network.push(("ada".into(), "Ada".into()));
        if let Ok(mut b) = book.lock() {
            *b = serde_json::to_string(&newer)?;
        }
        emit();
        assert!(woken(2000));
        assert!(source.refresh());
        assert_eq!(source.me().name, "Me again");
        Ok(())
    }

    #[test]
    fn conversation_ids_go_both_ways() {
        for c in [
            HConv::Room(EVERYONE.into()),
            HConv::Room("r1".into()),
            HConv::Direct("ada".into()),
        ] {
            assert_eq!(from_id(&conv_id(&c)), Some(c));
        }
        assert_eq!(from_id("nonsense"), None);
    }
}

#[cfg(test)]
mod probe {
    /// Asking a service that isn't there must answer quickly, not hang.
    #[test]
    #[ignore]
    fn status_answers() {
        let start = std::time::Instant::now();
        let r = super::call("Status", (String::new(), Vec::new()));
        eprintln!("PROBE {:?} after {:?}", r, start.elapsed());
    }
}
