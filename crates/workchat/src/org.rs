//! Roles in an organization (Milestone 19, D60): Admin and User.
//!
//! Everything is kept in one **organization room** on the organization's
//! own chat server, found by the name `#amana-organization:<server>`.
//! Nobody chats in it. It holds:
//! - the roles, as Matrix permission levels (the server enforces them):
//!   - 100: the first Admin, named in IT's policy (`first_admin`);
//!   - 50: every other Admin;
//!   - 0: Users.
//! - the organization's look, in an `org.amana.look` entry.
//!
//! Why the first Admin is higher (your answer): Matrix never lets someone
//! lower a person whose level is the same as their own. So any Admin can
//! make a User an Admin, and anyone can go back to User themselves, but
//! only the first Admin can make another Admin a User. The first Admin
//! always stays Admin, so there is always one.
//!
//! Contacts: only an Admin adds them. The Admin makes a private two-person
//! chat for two colleagues (its name starts with [`PAIR_MARK`]), and leaves
//! it as soon as one of them is in. Each colleague's computer joins such an
//! invitation by itself, but only when an Admin sent it.

use std::collections::BTreeMap;

use matrix_sdk::ruma::api::client::room::create_room;
use matrix_sdk::ruma::api::client::state::{get_state_event_for_key, send_state_event};
use matrix_sdk::ruma::events::room::encryption::RoomEncryptionEventContent;
use matrix_sdk::ruma::events::{InitialStateEvent, StateEventType};
use matrix_sdk::ruma::serde::Raw;
use matrix_sdk::ruma::{OwnedRoomId, OwnedUserId, RoomAliasId, UserId};
use matrix_sdk::{Room, RoomMemberships, RoomState};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::client::{WorkChat, WorkError};

/// The organization room's local name (before `:server`).
pub const ORG_ALIAS: &str = "amana-organization";
/// The entry in the organization room that holds the look.
pub const LOOK_EVENT: &str = "org.amana.look";
/// How a contact chat made by an Admin is named: `PAIR_MARK @a @b`.
pub const PAIR_MARK: &str = "Amana contacts:";

/// The first Admin's level.
const FIRST: i64 = 100;
/// Every other Admin's level.
const ADMIN: i64 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Admin,
    User,
}

/// Whether the server answered "there is nothing there".
fn not_found(e: &matrix_sdk::HttpError) -> bool {
    e.as_client_api_error()
        .is_some_and(|x| x.status_code.as_u16() == 404)
}

/// Whether the server answered "you are not allowed".
fn forbidden(e: &matrix_sdk::HttpError) -> bool {
    e.as_client_api_error()
        .is_some_and(|x| x.status_code.as_u16() == 403)
}

/// The two colleagues of a contact chat an Admin made, from its name.
pub(crate) fn pair_from_name(name: &str) -> Option<(String, String)> {
    let rest = name.strip_prefix(PAIR_MARK)?;
    let mut parts = rest.split_whitespace();
    let a = parts.next()?;
    let b = parts.next()?;
    if parts.next().is_some() || UserId::parse(a).is_err() || UserId::parse(b).is_err() {
        return None;
    }
    Some((a.to_string(), b.to_string()))
}

/// The other person in a contact chat an Admin made, if `me` is one of
/// the two.
pub(crate) fn pair_other(room: &Room, me: &str) -> Option<String> {
    let (a, b) = pair_from_name(&room.name()?)?;
    if a == me {
        Some(b)
    } else if b == me {
        Some(a)
    } else {
        None
    }
}

/// Changes one person's level in a power-levels entry; level 0 removes
/// them from the list (0 is everyone's starting level).
fn with_level(mut levels: Value, who: &str, level: i64) -> Value {
    if !levels.get("users").is_some_and(Value::is_object) {
        levels["users"] = json!({});
    }
    if let Some(users) = levels["users"].as_object_mut() {
        if level == 0 {
            users.remove(who);
        } else {
            users.insert(who.to_string(), json!(level));
        }
    }
    levels
}

/// Everyone's level from a power-levels entry.
fn levels_of(levels: &Value) -> BTreeMap<String, i64> {
    levels
        .get("users")
        .and_then(Value::as_object)
        .map(|users| {
            users
                .iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_i64()?)))
                .collect()
        })
        .unwrap_or_default()
}

/// Who outranks everyone because they made the room (Matrix room version
/// 12 and later), from the room's first entry. Older versions list the
/// maker's level like everyone else's, so this is empty for them.
fn makers(create: &Value) -> Vec<String> {
    let content = &create["content"];
    let version = content["room_version"].as_str().unwrap_or("1");
    let old = (1..=11).any(|v| v.to_string() == version);
    if old {
        return Vec::new();
    }
    let mut out: Vec<String> = create["sender"].as_str().map(str::to_string).into_iter().collect();
    if let Some(more) = content["additional_creators"].as_array() {
        out.extend(more.iter().filter_map(|v| v.as_str().map(str::to_string)));
    }
    out
}

/// What an Admin may do when changing `who`'s role, checked before asking
/// the server (which checks it again). `None` means allowed.
fn role_change_refused(
    my_level: i64,
    me: &str,
    who: &str,
    their_level: i64,
    admin: bool,
) -> Option<&'static str> {
    if admin {
        if my_level < ADMIN {
            return Some("Only an Admin can change roles.");
        }
        return None;
    }
    if their_level >= FIRST {
        return Some("The first Admin always stays Admin, so there is always one.");
    }
    if who == me {
        return None;
    }
    if my_level < ADMIN {
        return Some("Only an Admin can change roles.");
    }
    if their_level >= ADMIN && my_level < FIRST {
        return Some("Only the first Admin can make another Admin a User.");
    }
    None
}

impl WorkChat {
    fn server_name(&self) -> String {
        self.me().split_once(':').map(|(_, s)| s.to_string()).unwrap_or_default()
    }

    /// The organization room, if it has been made.
    pub async fn org_room(&self) -> Result<Option<OwnedRoomId>, WorkError> {
        let alias = format!("#{ORG_ALIAS}:{}", self.server_name());
        let alias = RoomAliasId::parse(&alias)
            .map_err(|_| WorkError::Rule("That is not a work account."))?;
        match self.client.resolve_room_alias(&alias).await {
            Ok(found) => Ok(Some(found.room_id)),
            Err(e) if not_found(&e) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Joins the organization room, and makes it if this account is the
    /// first Admin IT named and nobody has made it yet. `false`: there is
    /// no organization room yet, so nobody is an Admin.
    pub async fn ensure_org(&self, first_admin: &str) -> Result<bool, WorkError> {
        if let Some(id) = self.org_room().await? {
            let joined = self
                .client
                .get_room(&id)
                .is_some_and(|r| r.state() == RoomState::Joined);
            if !joined {
                self.client.join_room_by_id(&id).await?;
            }
            return Ok(true);
        }
        if first_admin.is_empty() || first_admin != self.me() {
            return Ok(false);
        }
        // Only Admins change anything in it; everyone can join and read.
        // No "users" list: the server gives the maker the highest level
        // (in Matrix room version 12 the maker outranks everyone and must
        // not be listed; in older versions the maker is listed at 100).
        let levels = json!({
            "users_default": 0,
            "events_default": ADMIN,
            "state_default": ADMIN,
            "invite": ADMIN,
            "kick": FIRST,
            "ban": FIRST,
            "redact": FIRST,
            "events": {
                "m.room.power_levels": ADMIN,
                "m.room.join_rules": FIRST,
                "m.room.history_visibility": FIRST,
                "m.room.canonical_alias": FIRST,
                "m.room.encryption": FIRST,
                "m.room.tombstone": FIRST,
                "m.room.server_acl": FIRST,
                "m.room.name": FIRST,
                LOOK_EVENT: ADMIN,
            },
        });
        let mut request = create_room::v3::Request::new();
        request.name = Some("Amana organization".into());
        request.room_alias_name = Some(ORG_ALIAS.into());
        request.preset = Some(create_room::v3::RoomPreset::PublicChat);
        request.power_level_content_override = Some(Raw::from_json(
            serde_json::value::to_raw_value(&levels).map_err(|e| WorkError::Saving(e.to_string()))?,
        ));
        self.client.create_room(request).await?;
        Ok(true)
    }

    /// One entry of the organization room, read from the server (not from
    /// this computer's copy, which can be behind).
    async fn org_state(&self, kind: &str) -> Result<Option<Value>, WorkError> {
        self.org_state_as(kind, false).await
    }

    /// The same; `whole` also gives who wrote it (`sender`), with the
    /// entry under `content`.
    async fn org_state_as(&self, kind: &str, whole: bool) -> Result<Option<Value>, WorkError> {
        let Some(room) = self.org_room().await? else {
            return Ok(None);
        };
        let mut request =
            get_state_event_for_key::v3::Request::new(room, StateEventType::from(kind), String::new());
        if whole {
            request.format = get_state_event_for_key::v3::StateEventFormat::Event;
        }
        match self.client.send(request).await {
            Ok(found) => Ok(serde_json::from_str(found.event_or_content.get()).ok()),
            Err(e) if not_found(&e) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Writes one entry of the organization room. A User is refused by the
    /// server.
    async fn set_org_state(
        &self,
        kind: &str,
        content: &Value,
        refused: &'static str,
    ) -> Result<(), WorkError> {
        let room = self
            .org_room()
            .await?
            .ok_or(WorkError::Rule("Your organization has no Admin yet. Ask IT."))?;
        let body = Raw::from_json(
            serde_json::value::to_raw_value(content).map_err(|e| WorkError::Saving(e.to_string()))?,
        );
        let request =
            send_state_event::v3::Request::new_raw(room, StateEventType::from(kind), String::new(), body);
        match self.client.send(request).await {
            Ok(_) => Ok(()),
            Err(e) if forbidden(&e) => Err(WorkError::Rule(refused)),
            Err(e) => Err(e.into()),
        }
    }

    /// Everyone's level on the server.
    async fn levels(&self) -> Result<BTreeMap<String, i64>, WorkError> {
        let mut levels = self
            .org_state("m.room.power_levels")
            .await?
            .map(|v| levels_of(&v))
            .unwrap_or_default();
        if let Some(create) = self.org_state_as("m.room.create", true).await? {
            for who in makers(&create) {
                levels.insert(who, FIRST);
            }
        }
        Ok(levels)
    }

    /// The Admins: (account, whether it is the first Admin).
    pub async fn admins(&self) -> Result<BTreeMap<String, bool>, WorkError> {
        Ok(self
            .levels()
            .await?
            .into_iter()
            .filter(|(_, l)| *l >= ADMIN)
            .map(|(who, l)| (who, l >= FIRST))
            .collect())
    }

    pub async fn role_of(&self, who: &str) -> Result<Role, WorkError> {
        let level = self.levels().await?.get(who).copied().unwrap_or(0);
        Ok(if level >= ADMIN { Role::Admin } else { Role::User })
    }

    /// Makes `who` an Admin or a User.
    pub async fn set_role(&self, who: &str, role: Role) -> Result<(), WorkError> {
        UserId::parse(who).map_err(|_| WorkError::Rule("That is not a work account."))?;
        let current = self
            .org_state("m.room.power_levels")
            .await?
            .ok_or(WorkError::Rule("Your organization has no Admin yet. Ask IT."))?;
        let levels = self.levels().await?;
        let me = self.me();
        let mine = levels.get(&me).copied().unwrap_or(0);
        let theirs = levels.get(who).copied().unwrap_or(0);
        let admin = role == Role::Admin;
        if let Some(why) = role_change_refused(mine, &me, who, theirs, admin) {
            return Err(WorkError::Rule(why));
        }
        let wanted = if admin { theirs.max(ADMIN) } else { 0 };
        if wanted == theirs {
            return Ok(());
        }
        self.set_org_state(
            "m.room.power_levels",
            &with_level(current, who, wanted),
            "Only an Admin can change roles.",
        )
        .await
    }

    /// The organization's look, as the Admins chose it (setting name →
    /// value), if they have chosen one.
    pub async fn org_look(&self) -> Result<Option<BTreeMap<String, Value>>, WorkError> {
        Ok(self
            .org_state(LOOK_EVENT)
            .await?
            .and_then(|v| serde_json::from_value(v.get("values")?.clone()).ok()))
    }

    /// Saves the organization's look; only an Admin may.
    pub async fn set_org_look(&self, values: &BTreeMap<String, Value>) -> Result<(), WorkError> {
        self.set_org_state(
            LOOK_EVENT,
            &json!({ "values": values }),
            "Your organization's admin chooses the look.",
        )
        .await
    }

    /// An Admin puts `a` and `b` in each other's contacts. Either may be
    /// the Admin themselves.
    pub async fn pair(&self, a: &str, b: &str) -> Result<(), WorkError> {
        let me = self.me();
        let ua = UserId::parse(a).map_err(|_| WorkError::Rule("That is not a work account."))?;
        let ub = UserId::parse(b).map_err(|_| WorkError::Rule("That is not a work account."))?;
        if ua == ub {
            return Err(WorkError::Rule("Choose two different people."));
        }
        if self.role_of(&me).await? != Role::Admin {
            return Err(WorkError::Rule("In your organization, an Admin adds contacts."));
        }
        if a == me || b == me {
            let other = if a == me { b } else { a };
            if self.direct_with(other).await.is_some() {
                return Err(WorkError::Rule("Already in your contacts, or already asked."));
            }
        }
        let invite: Vec<OwnedUserId> = [ua.clone(), ub.clone()]
            .into_iter()
            .filter(|u| u.as_str() != me)
            .collect();
        // Both colleagues get full say over their own chat. The maker isn't
        // listed (see `ensure_org`); they leave anyway.
        let mut users = serde_json::Map::new();
        for u in [a, b].into_iter().filter(|u| *u != me) {
            users.insert(u.to_string(), json!(100));
        }
        let levels = json!({ "users": users });
        let encryption = InitialStateEvent::with_empty_state_key(
            RoomEncryptionEventContent::with_recommended_defaults(),
        )
        .to_raw_any();
        let mut request = create_room::v3::Request::new();
        request.name = Some(format!("{PAIR_MARK} {a} {b}"));
        request.invite = invite;
        request.is_direct = true;
        request.preset = Some(create_room::v3::RoomPreset::PrivateChat);
        request.initial_state = vec![encryption];
        request.power_level_content_override = Some(Raw::from_json(
            serde_json::value::to_raw_value(&levels).map_err(|e| WorkError::Saving(e.to_string()))?,
        ));
        let room = self.client.create_room(request).await?;
        if a == me || b == me {
            let other = if a == me { ub } else { ua };
            self.client
                .account()
                .mark_as_dm(room.room_id(), &[other])
                .await?;
        }
        Ok(())
    }

    /// Housekeeping after a sync:
    /// - joins contact chats an Admin made for this person, and turns down
    ///   ones that pretend to be from an Admin;
    /// - an Admin leaves the contact chats they made for two colleagues
    ///   once one of them is in.
    pub async fn tidy(&self) -> Result<(), WorkError> {
        let me = self.me();
        let mut admins: Option<BTreeMap<String, bool>> = None;
        for room in self.client.rooms() {
            let Some(name) = room.name() else { continue };
            let Some((a, b)) = pair_from_name(&name) else {
                continue;
            };
            match room.state() {
                RoomState::Invited if a == me || b == me => {
                    let Ok(inv) = room.invite_details().await else {
                        continue;
                    };
                    if admins.is_none() {
                        admins = Some(self.admins().await?);
                    }
                    let from_admin = admins
                        .as_ref()
                        .is_some_and(|ad| ad.contains_key(inv.inviter_id.as_str()));
                    if !from_admin {
                        room.leave().await?;
                        continue;
                    }
                    let other = if a == me { &b } else { &a };
                    room.join().await?;
                    if let Ok(other) = UserId::parse(other.as_str()) {
                        self.client
                            .account()
                            .mark_as_dm(room.room_id(), &[other])
                            .await?;
                    }
                }
                RoomState::Joined if a != me && b != me => {
                    let joined = room.members(RoomMemberships::JOIN).await.unwrap_or_default();
                    if joined
                        .iter()
                        .any(|m| m.user_id().as_str() == a || m.user_id().as_str() == b)
                    {
                        room.leave().await?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_chat_names_are_read_back() {
        let name = format!("{PAIR_MARK} @ada:example.org @ben:example.org");
        assert_eq!(
            pair_from_name(&name),
            Some(("@ada:example.org".into(), "@ben:example.org".into()))
        );
        assert_eq!(pair_from_name("Lunch"), None);
        assert_eq!(pair_from_name(&format!("{PAIR_MARK} @ada:example.org")), None);
        assert_eq!(pair_from_name(&format!("{PAIR_MARK} ada ben")), None);
    }

    #[test]
    fn levels_change_and_read_back() {
        let start = json!({ "users": { "@it:x": 100 }, "users_default": 0 });
        let up = with_level(start, "@ada:x", ADMIN);
        assert_eq!(levels_of(&up).get("@ada:x"), Some(&ADMIN));
        let down = with_level(up, "@ada:x", 0);
        assert_eq!(levels_of(&down).get("@ada:x"), None);
        assert_eq!(levels_of(&down).get("@it:x"), Some(&FIRST));
        // Other settings in the entry are kept.
        assert_eq!(down["users_default"], json!(0));
    }

    #[test]
    fn room_makers_outrank_everyone_from_version_12() {
        let v12 = json!({ "sender": "@it:x", "content": { "room_version": "12" } });
        assert_eq!(makers(&v12), ["@it:x"]);
        let v11 = json!({ "sender": "@it:x", "content": { "room_version": "11" } });
        assert!(makers(&v11).is_empty());
    }

    #[test]
    fn who_may_change_roles() {
        let refused = |mine, me, who, theirs, admin| role_change_refused(mine, me, who, theirs, admin);
        // A User can't make anyone Admin.
        assert!(refused(0, "@u:x", "@v:x", 0, true).is_some());
        // Any Admin can make a User an Admin.
        assert!(refused(ADMIN, "@a:x", "@u:x", 0, true).is_none());
        // An Admin can't make another Admin a User...
        assert!(refused(ADMIN, "@a:x", "@b:x", ADMIN, false).is_some());
        // ...but the first Admin can.
        assert!(refused(FIRST, "@it:x", "@b:x", ADMIN, false).is_none());
        // Anyone can go back to User themselves...
        assert!(refused(ADMIN, "@a:x", "@a:x", ADMIN, false).is_none());
        // ...except the first Admin, so there is always one.
        assert!(refused(FIRST, "@it:x", "@it:x", FIRST, false).is_some());
        // A User can't make anyone a User.
        assert!(refused(0, "@u:x", "@a:x", ADMIN, false).is_some());
    }
}
