//! Work chat for the person signed in (Milestone 18, D58): on the session
//! bus as `org.meridian.WorkChat1` at `/org/meridian/WorkChat`.
//!
//! Organization computers only. The chat server's address comes from IT's
//! policy (`[messages] chat_server`); the person signs in once with their
//! work account and stays signed in (kept in
//! `~/.local/state/meridian/workchat/`, readable only by them). News is
//! fetched from the server all the time; `Changed` tells Messages and
//! Contacts to look again. Message text is never logged.
//!
//! Roles (Milestone 19, D60–D62): the person's role (Admin or User) and the
//! organization's look come from the organization room on the chat server.
//! A new look from the Admins is written into this person's settings
//! (IT's policy still wins); a User can't change the look here.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use meridian_config::settings::{Layers, SettingsDirs};
use meridian_workchat::{KeyBackup, Role, WorkChat};
use tokio::sync::Mutex;
use tracing::{info, warn};
use zbus::object_server::SignalEmitter;

pub const PATH: &str = "/org/meridian/WorkChat";

fn dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".local/state/meridian/workchat")
}

/// The new recovery key, kept until the person says they saved it, so
/// Messages can show it again if it was closed first. Readable only by them.
fn unsaved_key_file() -> PathBuf {
    dir().join("recovery-key-unsaved")
}

fn keep_unsaved_key(key: &str) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(unsaved_key_file())
        .and_then(|mut f| f.write_all(key.as_bytes()));
    if let Err(e) = written {
        warn!(%e, "work chat: couldn't keep the recovery key until it's saved");
    }
}

fn unsaved_key() -> Option<String> {
    std::fs::read_to_string(unsaved_key_file())
        .ok()
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
}

fn purpose() -> meridian_config::Purpose {
    meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE)).0
}

/// The chat server IT set, if any.
fn chat_server() -> Option<String> {
    let layers = Layers::load(&SettingsDirs::installed(true), purpose());
    layers
        .get("messages", "chat_server")
        .and_then(|e| e.value.as_str().map(str::to_string))
        .filter(|s| !s.trim().is_empty())
}

/// The first Admin's work account, from IT's policy (Milestone 19).
fn first_admin() -> String {
    let layers = Layers::load(&SettingsDirs::installed(true), purpose());
    layers
        .get("messages", "first_admin")
        .and_then(|e| e.value.as_str().map(|s| s.trim().to_string()))
        .unwrap_or_default()
}

/// The organization look: setting ("section.key") → value as TOML text.
pub type Look = BTreeMap<String, serde_json::Value>;

/// What the organization room says, as last read.
#[derive(Clone, Default)]
struct Org {
    /// The organization room exists (the first Admin has signed in).
    ready: bool,
    /// The Admins: account → whether it is the first Admin.
    admins: BTreeMap<String, bool>,
    look: Option<Look>,
}

/// The one service of this session, so the settings service can ask for
/// the person's role.
static SHARED: OnceLock<WorkChatService> = OnceLock::new();

/// This person's role, if they are signed in to work chat and the
/// organization room exists.
pub async fn my_role() -> Option<Role> {
    SHARED.get()?.role().await
}

/// An Admin changed the look on this computer: save it for the whole
/// organization.
pub async fn publish_look(look: Look) {
    let Some(service) = SHARED.get() else { return };
    if service.role().await != Some(Role::Admin) {
        return;
    }
    let Ok(chat) = service.current().await else { return };
    match chat.set_org_look(&look).await {
        Ok(()) => {
            info!("saved the organization's look");
            service.org.lock().await.look = Some(look);
        }
        Err(e) => warn!(%e, "work chat: could not save the organization's look"),
    }
}

/// IT's audit log gets what was done and with whom, never message text
/// (the design note, D58). Sending is recorded by Messages itself.
async fn record(action: &str, target: &str) {
    let event = meridian_audit::Event::ChatAction {
        action: action.to_string(),
        target: target.to_string(),
    };
    let result = match meridian_audit::AuditClient::connect().await {
        Ok(client) => client.record(&event).await,
        Err(e) => Err(e),
    };
    if let Err(e) = result {
        warn!("work chat: could not record {action}: {e}");
    }
}

/// What an action is called in the audit log, and with whom.
fn audit_words(op: &str, args: &[String]) -> Option<(&'static str, String)> {
    let first = args.first().cloned().unwrap_or_default();
    let action = match (op, args.get(1).map(String::as_str)) {
        // Only an Admin adds contacts, and at once (Milestone 19).
        ("request", _) => "added a contact",
        ("pair", _) => "added two colleagues to each other's contacts",
        ("answer", Some("add")) => "added a contact",
        ("answer", Some("reject")) => "rejected a contact request",
        ("answer", Some("block")) | ("block", _) => "blocked a person",
        ("unblock", _) => "unblocked a person",
        ("remove", _) => "removed a contact",
        ("create-room", _) => "created a room",
        ("invite", _) => "invited someone to a room",
        ("accept", _) => "joined a room",
        ("decline", _) => "declined a room invitation",
        ("leave", _) => "left a room",
        _ => return None,
    };
    let target = if op == "pair" {
        format!("{first} ↔ {}", args.get(1).cloned().unwrap_or_default())
    } else if op == "invite" {
        format!("{} → {first}", args.get(1).cloned().unwrap_or_default())
    } else {
        first
    };
    Some((action, target))
}

fn failed(e: impl std::fmt::Display) -> zbus::fdo::Error {
    zbus::fdo::Error::Failed(e.to_string())
}

#[derive(Clone, Default)]
pub struct WorkChatService {
    chat: Arc<Mutex<Option<WorkChat>>>,
    /// The book as JSON, made again only when something changed (screens
    /// ask every second; asking the server each time would load it).
    book: Arc<Mutex<Option<String>>>,
    org: Arc<Mutex<Org>>,
}

impl WorkChatService {
    /// Makes the book again from what the computer already has.
    async fn rebuild(&self, chat: &WorkChat) -> zbus::fdo::Result<String> {
        let book = chat.book().await.map_err(failed)?;
        let json = serde_json::to_string(&book).map_err(failed)?;
        *self.book.lock().await = Some(json.clone());
        Ok(json)
    }

    /// Reads roles and the look from the organization room again (and
    /// joins it, or makes it for the first Admin).
    async fn refresh_org(&self, chat: &WorkChat) {
        let read = async {
            let ready = chat.ensure_org(&first_admin()).await?;
            if !ready {
                return Ok(Org::default());
            }
            Ok::<_, meridian_workchat::WorkError>(Org {
                ready,
                admins: chat.admins().await?,
                look: chat.org_look().await?,
            })
        };
        match read.await {
            Ok(org) => *self.org.lock().await = org,
            Err(e) => warn!(%e, "work chat: couldn't read the organization room"),
        }
    }

    async fn role(&self) -> Option<Role> {
        let me = self.chat.lock().await.as_ref()?.me();
        let org = self.org.lock().await;
        if !org.ready {
            return None;
        }
        Some(if org.admins.contains_key(&me) {
            Role::Admin
        } else {
            Role::User
        })
    }

    async fn current(&self) -> zbus::fdo::Result<WorkChat> {
        self.chat
            .lock()
            .await
            .clone()
            .ok_or_else(|| failed("Not signed in to work chat."))
    }
}

#[zbus::interface(name = "org.meridian.WorkChat1")]
impl WorkChatService {
    /// JSON: {"organization": bool, "server": IT's server or null,
    /// "signed_in": bool, "me": the account, "needs_key": bool,
    /// "unsaved_key": the new recovery key until it's saved, or null,
    /// "role": "admin", "user" or null (no organization room yet),
    /// "admins": {account: is the first Admin}}.
    async fn status(&self) -> String {
        let chat = self.chat.lock().await.clone();
        let role = match self.role().await {
            Some(Role::Admin) => Some("admin"),
            Some(Role::User) => Some("user"),
            None => None,
        };
        let admins = self.org.lock().await.admins.clone();
        serde_json::json!({
            "organization": purpose().is_organization(),
            "server": chat_server(),
            "signed_in": chat.is_some(),
            "me": chat.as_ref().map(WorkChat::me),
            // This computer can't read earlier messages until the
            // recovery key is entered (the key backup).
            "needs_key": chat.as_ref().is_some_and(WorkChat::needs_key),
            // The new recovery key, until the person says they saved it.
            "unsaved_key": chat.as_ref().and_then(|_| unsaved_key()),
            "role": role,
            "admins": admins,
        })
        .to_string()
    }

    /// Signs in with the work account, on the server IT set. Answers with
    /// the key backup's state as JSON: {"recovery_key": "…"} the first
    /// time (shown once, never logged), {"needs_key": true} on a new
    /// computer, or {} when all is set.
    async fn sign_in(
        &self,
        user: String,
        password: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<String> {
        if !purpose().is_organization() {
            return Err(zbus::fdo::Error::NotSupported(
                "Work chat is for organization computers.".into(),
            ));
        }
        let server = chat_server().ok_or_else(|| {
            failed("Your IT department hasn't set up work chat on this computer yet.")
        })?;
        let chat = WorkChat::sign_in(&dir(), &server, user.trim(), &password)
            .await
            .map_err(failed)?;
        info!("signed in to work chat");
        *self.book.lock().await = None;
        record("signed in to work chat", &chat.me()).await;
        let backup = match chat.key_backup().await {
            Ok(b) => b,
            Err(e) => {
                warn!(%e, "work chat: the key backup couldn't be set up now");
                KeyBackup::Ready
            }
        };
        let answer = match backup {
            KeyBackup::NewKey(key) => {
                record("set up the key backup", &chat.me()).await;
                keep_unsaved_key(&key);
                serde_json::json!({ "recovery_key": key })
            }
            KeyBackup::NeedKey => serde_json::json!({ "needs_key": true }),
            KeyBackup::Ready => serde_json::json!({}),
        };
        self.refresh_org(&chat).await;
        *self.chat.lock().await = Some(chat);
        let _ = Self::changed(&emitter).await;
        Ok(answer.to_string())
    }

    /// Unlocks the key backup with the recovery key, so this computer can
    /// read earlier messages.
    async fn recover(
        &self,
        recovery_key: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let chat = self.current().await?;
        chat.recover(&recovery_key).await.map_err(failed)?;
        record(
            "unlocked earlier messages with the recovery key",
            &chat.me(),
        )
        .await;
        let _ = chat.sync(0).await;
        let _ = self.rebuild(&chat).await;
        let _ = Self::changed(&emitter).await;
        Ok(())
    }

    /// The recovery key was lost: makes a new one (needs the work
    /// password). Earlier messages stay locked on new computers for good.
    /// Answers with the new key, which is kept until "I've saved it".
    async fn new_key(
        &self,
        password: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<String> {
        let chat = self.current().await?;
        let key = chat.new_key(&password).await.map_err(failed)?;
        record("made a new recovery key (the old one was lost)", &chat.me()).await;
        keep_unsaved_key(&key);
        let _ = self.rebuild(&chat).await;
        let _ = Self::changed(&emitter).await;
        Ok(key)
    }

    /// The person saved their recovery key: stop keeping it.
    async fn key_saved(&self) {
        let _ = std::fs::remove_file(unsaved_key_file());
    }

    async fn sign_out(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) {
        let _ = std::fs::remove_file(unsaved_key_file());
        if let Some(chat) = self.chat.lock().await.take() {
            record("signed out of work chat", &chat.me()).await;
            *self.book.lock().await = None;
            *self.org.lock().await = Org::default();
            chat.sign_out().await;
        }
        let _ = Self::changed(&emitter).await;
    }

    /// My contacts, rooms, invitations and messages, as JSON (the same
    /// shape as home chat's book).
    async fn book(&self) -> zbus::fdo::Result<String> {
        let chat = self.current().await?;
        if let Some(json) = self.book.lock().await.clone() {
            return Ok(json);
        }
        self.rebuild(&chat).await
    }

    /// People in the organization's directory: JSON list of [id, name].
    async fn search(&self, term: String) -> zbus::fdo::Result<String> {
        let chat = self.current().await?;
        let found = chat.search(&term).await.map_err(failed)?;
        serde_json::to_string(&found).map_err(failed)
    }

    /// The same actions as home chat (request, answer, block, …).
    async fn act(
        &self,
        op: String,
        args: Vec<String>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let chat = self.current().await?;
        chat.act(&op, &args).await.map_err(failed)?;
        if let Some((action, target)) = audit_words(&op, &args) {
            record(action, &target).await;
        }
        // Pick up what the server did right away.
        let _ = chat.sync(0).await;
        let _ = self.rebuild(&chat).await;
        let _ = Self::changed(&emitter).await;
        Ok(())
    }

    /// An Admin makes `who` an Admin (`admin` true) or a User. Only the
    /// first Admin can make another Admin a User (D62).
    async fn set_role(
        &self,
        who: String,
        admin: bool,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let chat = self.current().await?;
        let role = if admin { Role::Admin } else { Role::User };
        chat.set_role(&who, role).await.map_err(failed)?;
        let action = if admin {
            "gave the Admin role"
        } else {
            "made an Admin a User"
        };
        record(action, &who).await;
        self.refresh_org(&chat).await;
        let _ = Self::changed(&emitter).await;
        Ok(())
    }

    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Opens the remembered session and keeps fetching news.
pub async fn run(service: WorkChatService, connection: zbus::Connection) {
    if !purpose().is_organization() {
        return;
    }
    let _ = SHARED.set(service.clone());
    match WorkChat::restore(&dir()).await {
        Ok(Some(chat)) => {
            service.refresh_org(&chat).await;
            *service.chat.lock().await = Some(chat);
        }
        Ok(None) => {}
        Err(e) => warn!(%e, "work chat: couldn't open the saved session"),
    }
    let Ok(emitter) = SignalEmitter::new(&connection, PATH) else {
        return;
    };
    // The organization look last written into this person's settings.
    let mut applied: Option<Look> = None;
    // Before the first Admin has made the organization room, nothing tells
    // this computer it appeared: look again every 30 seconds.
    let mut org_checked = std::time::Instant::now();
    loop {
        if org_checked.elapsed() >= std::time::Duration::from_secs(30) {
            org_checked = std::time::Instant::now();
            let chat = service.chat.lock().await.clone();
            if let Some(c) = chat {
                if !service.org.lock().await.ready {
                    service.refresh_org(&c).await;
                    if service.org.lock().await.ready {
                        let _ = WorkChatService::changed(&emitter).await;
                    }
                }
            }
        }
        let look = service.org.lock().await.look.clone();
        if look.is_some() && look != applied {
            crate::user::apply_org_look(&connection, look.as_ref().unwrap_or(&Look::new())).await;
            applied = look;
        }
        let chat = service.chat.lock().await.clone();
        match chat {
            // Waits up to 10 seconds for news (the server answers at once
            // when there is some).
            Some(c) => match c.sync(10_000).await {
                Ok(false) => {}
                Ok(true) => {
                    // Roles or the look may have changed too.
                    let role_before = service.role().await;
                    let admins_before = service.org.lock().await.admins.clone();
                    service.refresh_org(&c).await;
                    let org_changed = role_before != service.role().await
                        || admins_before != service.org.lock().await.admins;
                    if org_changed {
                        let _ = WorkChatService::changed(&emitter).await;
                    }
                    // Only when something arrived does the book change.
                    let before = service.book.lock().await.clone();
                    if let Ok(after) = service.rebuild(&c).await {
                        if before.as_deref() != Some(after.as_str()) {
                            let _ = WorkChatService::changed(&emitter).await;
                        }
                    }
                }
                Err(e) => {
                    warn!(%e, "work chat: server not reachable now");
                    tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                }
            },
            None => tokio::time::sleep(std::time::Duration::from_secs(3)).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn audit_never_holds_message_text() {
        assert_eq!(
            audit_words("send", &v(&["direct", "@ben:x", "secret"])),
            None
        );
        assert_eq!(
            audit_words("answer", &v(&["@ada:x", "block"])),
            Some(("blocked a person", "@ada:x".into()))
        );
        assert_eq!(
            audit_words("pair", &v(&["@ada:x", "@ben:x"])),
            Some((
                "added two colleagues to each other's contacts",
                "@ada:x ↔ @ben:x".into()
            ))
        );
        assert_eq!(
            audit_words("create-room", &v(&["Planning", "@ben:x"])),
            Some(("created a room", "Planning".into()))
        );
    }
}
