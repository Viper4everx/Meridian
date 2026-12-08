//! One person's connection to the organization's Matrix server.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use matrix_sdk::authentication::matrix::MatrixSession;
use matrix_sdk::config::SyncSettings;
use matrix_sdk::room::MessagesOptions;
use matrix_sdk::ruma::api::client::presence::set_presence;
use matrix_sdk::ruma::api::client::room::create_room;
use matrix_sdk::ruma::events::room::encryption::RoomEncryptionEventContent;
use matrix_sdk::ruma::events::room::message::{MessageType, RoomMessageEventContent};
use matrix_sdk::ruma::events::{
    AnySyncMessageLikeEvent, AnySyncTimelineEvent, InitialStateEvent, SyncMessageLikeEvent,
};
use matrix_sdk::ruma::presence::PresenceState;
use matrix_sdk::ruma::{OwnedUserId, RoomId, UserId};
use matrix_sdk::{Client, Room, RoomMemberships, RoomState};
use meridian_homenet::book::{
    Book, Contact, ContactState, Conversation, Invitation, Message, Room as BookRoom,
};
use serde::{Deserialize, Serialize};

/// What goes wrong, in plain words.
#[derive(Debug, thiserror::Error)]
pub enum WorkError {
    #[error("Not signed in to work chat.")]
    NotSignedIn,
    #[error("That account name or password is not right.")]
    SignIn,
    #[error("The chat server can't be reached: {0}")]
    Server(String),
    #[error("{0}")]
    Rule(&'static str),
    #[error("Saving: {0}")]
    Saving(String),
}

impl From<matrix_sdk::Error> for WorkError {
    fn from(e: matrix_sdk::Error) -> Self {
        WorkError::Server(e.to_string())
    }
}

impl From<matrix_sdk::HttpError> for WorkError {
    fn from(e: matrix_sdk::HttpError) -> Self {
        WorkError::Server(e.to_string())
    }
}

impl From<matrix_sdk::StoreError> for WorkError {
    fn from(e: matrix_sdk::StoreError) -> Self {
        WorkError::Server(e.to_string())
    }
}

/// What is kept on disk so the person stays signed in.
#[derive(Serialize, Deserialize)]
struct Saved {
    server: String,
    session: MatrixSession,
}

/// The encrypted key backup after signing in (your request): the keys
/// that unlock your messages are kept on the organization's server,
/// locked with a recovery key only you have, so a new computer can read
/// earlier messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyBackup {
    /// Set up and working on this computer.
    Ready,
    /// Just set up for the first time: show this recovery key once.
    NewKey(String),
    /// The account has a backup, but this computer needs the recovery key.
    NeedKey,
}

#[derive(Clone)]
pub struct WorkChat {
    pub(crate) client: Client,
    dir: PathBuf,
    server: String,
    /// The organization room `ensure_org` last chose (see `org.rs`).
    pub(crate) org_pick: std::sync::Arc<std::sync::Mutex<Option<matrix_sdk::ruma::OwnedRoomId>>>,
}

fn session_file(dir: &Path) -> PathBuf {
    dir.join("session.json")
}

/// Writes a file only this person can read.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("new");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(text.as_bytes())?;
    std::fs::rename(tmp, path)
}

async fn build(dir: &Path, server: &str) -> Result<Client, WorkError> {
    // Cross-signing (one identity for all your computers) and the key
    // backup are set up by themselves; with the recovery key, a new
    // computer downloads all the keys at once.
    let encryption = matrix_sdk::encryption::EncryptionSettings {
        auto_enable_cross_signing: true,
        backup_download_strategy: matrix_sdk::encryption::BackupDownloadStrategy::OneShot,
        auto_enable_backups: true,
    };
    Client::builder()
        .homeserver_url(server)
        .with_encryption_settings(encryption)
        .sqlite_store(dir.join("store"), None)
        .build()
        .await
        .map_err(|e| WorkError::Server(e.to_string()))
}

/// A text message from a timeline event, if it is one: (id, sender, time, text).
fn text_of(
    raw: &matrix_sdk::deserialized_responses::TimelineEvent,
) -> Option<(String, String, u64, String)> {
    let event = raw.raw().deserialize().ok()?;
    let AnySyncTimelineEvent::MessageLike(AnySyncMessageLikeEvent::RoomMessage(
        SyncMessageLikeEvent::Original(ev),
    )) = event
    else {
        return None;
    };
    let MessageType::Text(t) = ev.content.msgtype else {
        return None;
    };
    Some((
        ev.event_id.to_string(),
        ev.sender.to_string(),
        u64::from(ev.origin_server_ts.0),
        t.body,
    ))
}

/// Milliseconds since 1970, like message times.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// When each person was blocked: (from, until; None while still blocked).
/// Matrix hands back what a blocked person sent once they're unblocked;
/// the rule (D57) is that nothing they send while blocked reaches you, so
/// those messages stay hidden.
type BlockTimes = BTreeMap<String, Vec<(u64, Option<u64>)>>;

fn was_blocked(times: &BlockTimes, who: &str, sent: u64) -> bool {
    times.get(who).is_some_and(|spans| {
        spans
            .iter()
            .any(|(from, until)| sent >= *from && until.is_none_or(|u| sent < u))
    })
}

/// What Matrix's presence means here (D77): online is Active; unavailable
/// with the note "dnd" is Do not disturb; anything else is Away.
fn status_from(presence: &PresenceState, note: Option<&str>) -> &'static str {
    match presence {
        PresenceState::Online => "active",
        PresenceState::Unavailable if note == Some("dnd") => "dnd",
        _ => "away",
    }
}

impl WorkChat {
    /// Everyone's status as the server last told, and mine (D77).
    fn status_file(&self) -> PathBuf {
        self.dir.join("statuses.json")
    }

    fn statuses(&self) -> BTreeMap<String, String> {
        std::fs::read_to_string(self.status_file())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn note_statuses(&self, news: &[(String, String)]) {
        if news.is_empty() {
            return;
        }
        let mut all = self.statuses();
        for (who, status) in news {
            all.insert(who.clone(), status.clone());
        }
        if let Ok(text) = serde_json::to_string(&all) {
            let _ = write_private(&self.status_file(), &text);
        }
    }

    /// My status, as I last chose it.
    fn my_status(&self) -> String {
        self.statuses()
            .remove(&self.me())
            .unwrap_or_else(|| "active".into())
    }

    fn block_file(&self) -> PathBuf {
        self.dir.join("blocks.json")
    }

    fn block_times(&self) -> BlockTimes {
        std::fs::read_to_string(self.block_file())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn note_block(&self, who: &str, blocked: bool) {
        let mut times = self.block_times();
        let spans = times.entry(who.to_string()).or_default();
        let now = now_ms();
        if blocked {
            if !spans.iter().any(|(_, until)| until.is_none()) {
                spans.push((now, None));
            }
        } else {
            for span in spans.iter_mut() {
                if span.1.is_none() {
                    span.1 = Some(now);
                }
            }
        }
        if let Ok(text) = serde_json::to_string(&times) {
            let _ = std::fs::write(self.block_file(), text);
        }
    }

    /// Signs in with a work account, and remembers the session in `dir`.
    pub async fn sign_in(
        dir: &Path,
        server: &str,
        user: &str,
        password: &str,
    ) -> Result<Self, WorkError> {
        let _ = std::fs::remove_dir_all(dir.join("store"));
        let client = build(dir, server).await?;
        client
            .matrix_auth()
            .login_username(user, password)
            .initial_device_display_name("Amana")
            .send()
            .await
            .map_err(|_| WorkError::SignIn)?;
        let session = client.matrix_auth().session().ok_or(WorkError::SignIn)?;
        let saved = Saved {
            server: server.to_string(),
            session,
        };
        write_private(
            &session_file(dir),
            &serde_json::to_string(&saved).map_err(|e| WorkError::Saving(e.to_string()))?,
        )
        .map_err(|e| WorkError::Saving(e.to_string()))?;
        Ok(Self {
            client,
            dir: dir.to_path_buf(),
            server: server.to_string(),
            org_pick: Default::default(),
        })
    }

    /// Opens the remembered session, if there is one.
    pub async fn restore(dir: &Path) -> Result<Option<Self>, WorkError> {
        let Ok(text) = std::fs::read_to_string(session_file(dir)) else {
            return Ok(None);
        };
        let Ok(saved) = serde_json::from_str::<Saved>(&text) else {
            return Ok(None);
        };
        let client = build(dir, &saved.server).await?;
        client.restore_session(saved.session).await?;
        Ok(Some(Self {
            client,
            dir: dir.to_path_buf(),
            server: saved.server,
            org_pick: Default::default(),
        }))
    }

    /// Where the key backup stands; sets it up the first time (the recovery
    /// key is then shown once).
    pub async fn key_backup(&self) -> Result<KeyBackup, WorkError> {
        use matrix_sdk::encryption::recovery::RecoveryState;
        self.sync(0).await?;
        self.client
            .encryption()
            .wait_for_e2ee_initialization_tasks()
            .await;
        let recovery = self.client.encryption().recovery();
        Ok(match recovery.state() {
            RecoveryState::Enabled => KeyBackup::Ready,
            RecoveryState::Incomplete => KeyBackup::NeedKey,
            RecoveryState::Disabled | RecoveryState::Unknown => {
                let key = recovery
                    .enable()
                    .wait_for_backups_to_upload()
                    .await
                    .map_err(|e| WorkError::Server(e.to_string()))?;
                KeyBackup::NewKey(key)
            }
        })
    }

    /// Whether this computer still needs the recovery key.
    pub fn needs_key(&self) -> bool {
        self.client.encryption().recovery().state()
            == matrix_sdk::encryption::recovery::RecoveryState::Incomplete
    }

    /// Unlocks the key backup with the recovery key; earlier messages can
    /// then be read on this computer.
    pub async fn recover(&self, recovery_key: &str) -> Result<(), WorkError> {
        self.client
            .encryption()
            .recovery()
            .recover(recovery_key.trim())
            .await
            .map_err(|_| WorkError::Rule("That recovery key is not right."))?;
        Ok(())
    }

    /// The recovery key was lost: throws away the old key backup and this
    /// account's old encryption keys, makes new ones, and answers with the
    /// new recovery key. Messages from before stay locked on new computers
    /// for good; new ones are backed up again. Needs the account password.
    pub async fn new_key(&self, password: &str) -> Result<String, WorkError> {
        use matrix_sdk::encryption::CrossSigningResetAuthType;
        use matrix_sdk::ruma::api::client::uiaa::{MatrixUserIdentifier, UserIdentifier};
        // Check the password first: the reset deletes the old backup
        // before it asks for the password, and a typing mistake must not
        // lose anything. A short sign-in with no keys, signed out at once.
        let check = Client::builder()
            .homeserver_url(&self.server)
            .build()
            .await
            .map_err(|e| WorkError::Server(e.to_string()))?;
        check
            .matrix_auth()
            .login_username(self.me(), password)
            .initial_device_display_name("Amana (password check)")
            .send()
            .await
            .map_err(|_| WorkError::SignIn)?;
        let _ = check.matrix_auth().logout().await;

        let recovery = self.client.encryption().recovery();
        let handle = recovery
            .reset_identity()
            .await
            .map_err(|e| WorkError::Server(e.to_string()))?;
        if let Some(handle) = handle {
            let auth = match handle.auth_type() {
                CrossSigningResetAuthType::Uiaa(uiaa) => uiaa.as_password_auth_data(
                    UserIdentifier::from(MatrixUserIdentifier::new(self.me())),
                    password.to_string(),
                ),
                CrossSigningResetAuthType::OAuth(_) => {
                    return Err(WorkError::Rule(
                        "Your organization's chat server signs in another way. Ask IT.",
                    ))
                }
            };
            handle.reset(auth).await.map_err(|_| WorkError::SignIn)?;
        }
        recovery
            .enable()
            .wait_for_backups_to_upload()
            .await
            .map_err(|e| WorkError::Server(e.to_string()))
    }

    /// Signs out and forgets everything kept on this computer.
    pub async fn sign_out(self) {
        let _ = self.client.matrix_auth().logout().await;
        let _ = std::fs::remove_file(session_file(&self.dir));
        let _ = std::fs::remove_dir_all(self.dir.join("store"));
    }

    pub fn server(&self) -> &str {
        &self.server
    }

    pub fn me(&self) -> String {
        self.client
            .user_id()
            .map(|u| u.to_string())
            .unwrap_or_default()
    }

    /// Fetches what is new from the server (waits up to `wait_ms` for
    /// news). True if anything arrived: room news, contact changes (the
    /// account's lists), or encryption keys (which can unlock a message
    /// that arrived before its key).
    pub async fn sync(&self, wait_ms: u64) -> Result<bool, WorkError> {
        // Syncing also says whether I'm here (D77): Away and Do not
        // disturb stay "unavailable".
        let presence = if self.my_status() == "active" {
            PresenceState::Online
        } else {
            PresenceState::Unavailable
        };
        let settings = SyncSettings::default()
            .timeout(std::time::Duration::from_millis(wait_ms))
            .set_presence(presence);
        let news = self.client.sync_once(settings).await?;
        let me = self.me();
        let statuses: Vec<(String, String)> = news
            .presence
            .iter()
            .filter_map(|raw| raw.deserialize().ok())
            .filter(|ev| ev.sender.as_str() != me)
            .map(|ev| {
                (
                    ev.sender.to_string(),
                    status_from(&ev.content.presence, ev.content.status_msg.as_deref()).to_string(),
                )
            })
            .collect();
        self.note_statuses(&statuses);
        Ok(!news.rooms.is_empty()
            || !news.account_data.is_empty()
            || !news.to_device.is_empty()
            || !statuses.is_empty())
    }

    fn user(id: &str) -> Result<OwnedUserId, WorkError> {
        UserId::parse(id).map_err(|_| WorkError::Rule("That is not a work account."))
    }

    fn room(&self, id: &str) -> Result<Room, WorkError> {
        let room_id = RoomId::parse(id).map_err(|_| WorkError::Rule("There is no such room."))?;
        self.client
            .get_room(&room_id)
            .ok_or(WorkError::Rule("There is no such room."))
    }

    /// People blocked: Matrix's "ignore" list.
    async fn blocked(&self) -> Vec<String> {
        use matrix_sdk::ruma::events::ignored_user_list::IgnoredUserListEventContent;
        match self
            .client
            .account()
            .account_data::<IgnoredUserListEventContent>()
            .await
        {
            Ok(Some(raw)) => raw
                .deserialize()
                .map(|c| c.ignored_users.keys().map(|u| u.to_string()).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// The two-person chat with `other`, if there is one: (room, state).
    pub(crate) async fn direct_with(&self, other: &str) -> Option<Room> {
        let me = self.me();
        for room in self.client.rooms() {
            if room.state() == RoomState::Left {
                continue;
            }
            // A contact chat an Admin made (Milestone 19).
            if room.state() == RoomState::Joined
                && crate::org::pair_other(&room, &me).as_deref() == Some(other)
            {
                return Some(room);
            }
            if room.is_direct().await.unwrap_or(false)
                && room.direct_targets().iter().any(|t| t.as_str() == other)
            {
                return Some(room);
            }
            if room.state() == RoomState::Invited {
                if let Ok(inv) = room.invite_details().await {
                    if inv.inviter_id.as_str() == other && room.is_direct().await.unwrap_or(false) {
                        return Some(room);
                    }
                }
            }
        }
        None
    }

    async fn texts(room: &Room) -> Vec<(String, String, u64, String)> {
        let mut options = MessagesOptions::backward();
        options.limit = matrix_sdk::ruma::uint!(100);
        let Ok(found) = room.messages(options).await else {
            return Vec::new();
        };
        let mut out: Vec<_> = found.chunk.iter().filter_map(text_of).collect();
        out.reverse();
        out
    }

    /// Everything as one book, the same shape home chat uses.
    pub async fn book(&self) -> Result<Book, WorkError> {
        let me = self.me();
        if me.is_empty() {
            return Err(WorkError::NotSignedIn);
        }
        let my_name = self
            .client
            .account()
            .get_display_name()
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| {
                me.trim_start_matches('@')
                    .split(':')
                    .next()
                    .unwrap_or("")
                    .to_string()
            });
        // Contact chats an Admin made: join them first (Milestone 19).
        let _ = self.tidy().await;
        let mut book = Book::new(&me, &my_name);
        let blocked = self.blocked().await;
        let block_times = self.block_times();
        let mut names: BTreeMap<String, String> = BTreeMap::new();

        for room in self.client.rooms() {
            let state = room.state();
            if state == RoomState::Left {
                continue;
            }
            // Contact chats an Admin made: `tidy` joins them, and the Admin
            // who made one for two colleagues doesn't see it.
            let named_pair = room
                .name()
                .and_then(|n| crate::org::pair_from_name(&n))
                .is_some();
            let pair_other = crate::org::pair_other(&room, &me);
            if named_pair && (pair_other.is_none() || state == RoomState::Invited) {
                continue;
            }
            // The organization room holds roles and the look; nobody chats
            // in it.
            if room
                .canonical_alias()
                .is_some_and(|al| crate::org::is_org_alias(al.alias()))
            {
                continue;
            }
            let direct = pair_other.is_some() || room.is_direct().await.unwrap_or(false);
            if state == RoomState::Invited {
                let Ok(inv) = room.invite_details().await else {
                    continue;
                };
                let from = inv.inviter_id.to_string();
                let from_name = inv
                    .inviter
                    .as_ref()
                    .and_then(|m| m.display_name().map(str::to_string))
                    .unwrap_or_else(|| from.clone());
                names.insert(from.clone(), from_name.clone());
                if blocked.contains(&from) {
                    continue;
                }
                if direct {
                    book.contacts.push(Contact {
                        id: from,
                        name: from_name,
                        state: ContactState::Incoming,
                        before_block: None,
                    });
                } else {
                    let name = room
                        .display_name()
                        .await
                        .map(|n| n.to_string())
                        .unwrap_or_else(|_| "Room".into());
                    book.invitations.push(Invitation {
                        room: room.room_id().to_string(),
                        name,
                        from,
                        members: Vec::new(),
                    });
                }
                continue;
            }
            // Joined.
            let joined = room
                .members(RoomMemberships::JOIN)
                .await
                .unwrap_or_default();
            let invited = room
                .members(RoomMemberships::INVITE)
                .await
                .unwrap_or_default();
            for m in joined.iter().chain(invited.iter()) {
                names.insert(
                    m.user_id().to_string(),
                    m.display_name()
                        .map(str::to_string)
                        .unwrap_or_else(|| m.user_id().to_string()),
                );
            }
            let texts = Self::texts(&room).await;
            if direct {
                let Some(other) = pair_other.clone().or_else(|| {
                    room.direct_targets()
                        .into_iter()
                        .map(|t| t.to_string())
                        .find(|t| *t != me)
                }) else {
                    continue;
                };
                // A chat with a colleague counts at once: their computer
                // joins it by itself (Milestone 19 directory).
                let colleague_invited =
                    pair_other.is_some() && invited.iter().any(|m| m.user_id().as_str() == other);
                let state = if blocked.contains(&other) {
                    ContactState::Blocked
                } else if colleague_invited || joined.iter().any(|m| m.user_id().as_str() == other)
                {
                    ContactState::Accepted
                } else {
                    ContactState::Requested
                };
                let name = names.get(&other).cloned().unwrap_or_else(|| other.clone());
                if !book.contacts.iter().any(|c| c.id == other) {
                    book.contacts.push(Contact {
                        id: other.clone(),
                        name,
                        state,
                        before_block: None,
                    });
                }
                if state == ContactState::Accepted {
                    for (id, author, sent, text) in texts {
                        if was_blocked(&block_times, &author, sent) {
                            continue;
                        }
                        book.messages.push(Message {
                            id,
                            conversation: Conversation::Direct(other.clone()),
                            author,
                            sent,
                            text,
                        });
                    }
                }
            } else {
                let id = room.room_id().to_string();
                book.rooms.push(BookRoom {
                    id: id.clone(),
                    name: room
                        .display_name()
                        .await
                        .map(|n| n.to_string())
                        .unwrap_or_else(|_| "Room".into()),
                    owner: String::new(),
                    members: joined.iter().map(|m| m.user_id().to_string()).collect(),
                    invited: invited.iter().map(|m| m.user_id().to_string()).collect(),
                });
                for (mid, author, sent, text) in texts {
                    if blocked.contains(&author) || was_blocked(&block_times, &author, sent) {
                        continue;
                    }
                    book.messages.push(Message {
                        id: mid,
                        conversation: Conversation::Room(id.clone()),
                        author,
                        sent,
                        text,
                    });
                }
            }
        }
        // Blocked people not in any chat any more.
        for b in &blocked {
            if !book.contacts.iter().any(|c| c.id == *b) {
                book.contacts.push(Contact {
                    id: b.clone(),
                    name: names.get(b).cloned().unwrap_or_else(|| b.clone()),
                    state: ContactState::Blocked,
                    before_block: None,
                });
            }
        }
        // In an organization, `network` is the directory: everyone
        // (Contacts lists them; Messages lists only started chats).
        let directory = self.directory().await;
        book.network = if directory.is_empty() {
            names.into_iter().collect()
        } else {
            directory
        };
        // Statuses (D77): mine as chosen, others' as the server told.
        let mut statuses = self.statuses();
        book.my_status = statuses.remove(&me).unwrap_or_default();
        book.statuses = statuses.into_iter().collect();
        Ok(book)
    }

    /// People in the organization's directory matching `term`: (id, name).
    pub async fn search(&self, term: &str) -> Result<Vec<(String, String)>, WorkError> {
        let found = self.client.search_users(term, 20).await?;
        Ok(found
            .results
            .into_iter()
            .filter(|u| u.user_id.as_str() != self.me())
            .map(|u| {
                let name = u.display_name.unwrap_or_else(|| u.user_id.to_string());
                (u.user_id.to_string(), name)
            })
            .collect())
    }

    /// The same actions as home chat (see the home network service's
    /// `Act`): request, answer, block, unblock, remove, create-room, invite,
    /// accept, decline, leave, send.
    pub async fn act(&self, op: &str, args: &[String]) -> Result<(), WorkError> {
        let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
        match op {
            // Everyone in the organization is in everyone's contacts
            // (Milestone 19): a chat starts with the first message.
            "request" | "start-chat" => {
                if self.org_room().await?.is_none() {
                    return Err(WorkError::Rule(
                        "Your organization has no Admin yet. Ask IT.",
                    ));
                }
                self.start_chat(&arg(0)).await?;
            }
            "answer" => {
                let room = self
                    .direct_with(&arg(0))
                    .await
                    .ok_or(WorkError::Rule("There is no request from this person."))?;
                match arg(1).as_str() {
                    "add" => {
                        room.join().await?;
                    }
                    "reject" => room.leave().await?,
                    "block" => {
                        self.client
                            .account()
                            .ignore_user(&Self::user(&arg(0))?)
                            .await?;
                        self.note_block(&arg(0), true);
                        room.leave().await?;
                    }
                    _ => return Err(WorkError::Rule("Unknown answer.")),
                }
            }
            "block" => {
                let user = Self::user(&arg(0))?;
                self.client.account().ignore_user(&user).await?;
                self.note_block(&arg(0), true);
            }
            "unblock" => {
                let user = Self::user(&arg(0))?;
                self.client.account().unignore_user(&user).await?;
                self.note_block(&arg(0), false);
            }
            // Only an Admin removes someone, from the whole organization.
            "remove" => {
                self.remove_member(&arg(0)).await?;
            }
            "create-room" => {
                let name = arg(0);
                if name.trim().is_empty() {
                    return Err(WorkError::Rule("Give the room a name."));
                }
                let invite: Vec<OwnedUserId> = args
                    .iter()
                    .skip(1)
                    .filter_map(|u| UserId::parse(u).ok())
                    .collect();
                let encryption = InitialStateEvent::with_empty_state_key(
                    RoomEncryptionEventContent::with_recommended_defaults(),
                )
                .to_raw_any();
                let mut request = create_room::v3::Request::new();
                request.name = Some(name.trim().to_string());
                request.invite = invite;
                request.preset = Some(create_room::v3::RoomPreset::PrivateChat);
                request.initial_state = vec![encryption];
                self.client.create_room(request).await?;
            }
            "invite" => {
                let room = self.room(&arg(0))?;
                room.invite_user_by_id(&Self::user(&arg(1))?).await?;
            }
            "accept" => {
                self.room(&arg(0))?.join().await?;
            }
            "decline" | "leave" => {
                self.room(&arg(0))?.leave().await?;
            }
            "send" => {
                let text = arg(2);
                if text.trim().is_empty() {
                    return Err(WorkError::Rule("There is nothing to send."));
                }
                let room = match arg(0).as_str() {
                    "direct" => self
                        .direct_with(&arg(1))
                        .await
                        .filter(|r| r.state() == RoomState::Joined)
                        .ok_or(WorkError::Rule("Not in your contacts."))?,
                    _ => self.room(&arg(1))?,
                };
                room.send(RoomMessageEventContent::text_plain(text.trim()))
                    .await?;
            }
            // My status (D77): active, away or dnd.
            "status" => {
                let status = arg(0);
                let (presence, note) = match status.as_str() {
                    "active" => (PresenceState::Online, None),
                    "away" => (PresenceState::Unavailable, None),
                    "dnd" => (PresenceState::Unavailable, Some("dnd".to_string())),
                    _ => return Err(WorkError::Rule("There is no such status.")),
                };
                let me = Self::user(&self.me())?;
                let mut request = set_presence::v3::Request::new(me, presence);
                request.status_msg = note;
                self.client.send(request).await?;
                self.note_statuses(&[(self.me(), status)]);
            }
            _ => return Err(WorkError::Rule("Unknown action.")),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_sent_while_blocked_stay_hidden() {
        let mut times = BlockTimes::new();
        times.insert("@ada:x".into(), vec![(100, Some(200)), (500, None)]);
        assert!(!was_blocked(&times, "@ada:x", 99));
        assert!(was_blocked(&times, "@ada:x", 150));
        assert!(!was_blocked(&times, "@ada:x", 300));
        assert!(was_blocked(&times, "@ada:x", 600));
        assert!(!was_blocked(&times, "@ben:x", 150));
    }
}
