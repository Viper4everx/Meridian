//! One person's book: contacts, requests, blocks, rooms, invitations,
//! messages, and what still has to be delivered (see the crate's notes).

use serde::{Deserialize, Serialize};

use crate::friend::{FriendCode, Keys};

/// The id of the room everybody on the home network is in.
pub const EVERYONE: &str = "everyone";

/// The statuses a person can have (D77): Active, Away, Do not disturb.
pub const STATUSES: [&str; 3] = ["active", "away", "dnd"];

/// Where a contact stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContactState {
    /// I asked; waiting for their answer.
    Requested,
    /// They asked; waiting for my answer (Add / Reject / Block).
    Incoming,
    /// We are contacts: we can message each other.
    Accepted,
    /// I blocked them: nothing they send reaches me.
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contact {
    pub id: String,
    pub name: String,
    pub state: ContactState,
    /// What it was before a block, so Unblock can put it back.
    #[serde(default)]
    pub before_block: Option<ContactState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Room {
    pub id: String,
    pub name: String,
    /// Who created it.
    pub owner: String,
    pub members: Vec<String>,
    /// Invited, not answered yet.
    pub invited: Vec<String>,
}

/// An invitation to a room, waiting for my answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invitation {
    pub room: String,
    pub name: String,
    pub from: String,
    /// The room's members when the invitation was sent.
    pub members: Vec<String>,
}

/// A conversation, from my point of view.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Conversation {
    /// Direct messages with one person.
    Direct(String),
    /// A room (the Everyone room is [`EVERYONE`]).
    Room(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub conversation: Conversation,
    pub author: String,
    /// Milliseconds since 1970.
    pub sent: u64,
    pub text: String,
}

/// What travels between people's books.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    ContactRequest {
        name: String,
    },
    ContactAccepted {
        name: String,
    },
    RoomInvite {
        room: String,
        name: String,
        members: Vec<String>,
        /// The friend codes of the members the inviter knows (D75), so
        /// someone joining from anywhere can reach them all.
        #[serde(default)]
        codes: Vec<String>,
    },
    RoomJoined {
        room: String,
    },
    RoomDeclined {
        room: String,
    },
    RoomLeft {
        room: String,
    },
    /// My status changed (D77): "active", "away" or "dnd" (Do not
    /// disturb). Sent to my contacts only.
    Status {
        status: String,
    },
    /// `room` is None for a direct message.
    Text {
        id: String,
        room: Option<String>,
        sent: u64,
        text: String,
    },
}

/// Something waiting to be delivered to one person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outgoing {
    /// Numbered, so a delivery can be confirmed.
    pub seq: u64,
    pub to: String,
    pub event: Event,
}

/// The answer to a contact request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Add,
    Reject,
    Block,
}

/// Why something can't be done, in plain words.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    #[error("You can't add yourself.")]
    Yourself,
    #[error("Already in your contacts.")]
    AlreadyContact,
    #[error("Already asked; waiting for their answer.")]
    AlreadyAsked,
    #[error("This person is blocked. Unblock them first.")]
    Blocked,
    #[error("Not in your contacts.")]
    NotAContact,
    #[error("There is no request from this person.")]
    NoRequest,
    #[error("There is no such room.")]
    NoSuchRoom,
    #[error("You are not in this room.")]
    NotInRoom,
    #[error("Already in the room or invited.")]
    AlreadyInRoom,
    #[error("There is no such invitation.")]
    NoInvitation,
    #[error("Give the room a name.")]
    NoName,
    #[error("There is nothing to send.")]
    Empty,
    #[error("The Everyone room can't be left.")]
    EveryoneRoom,
    #[error("Incorrect friend code, try again")]
    BadCode,
    #[error("That code doesn't match the person you already know by it.")]
    CodeChanged,
    #[error("There is no such status.")]
    NoSuchStatus,
}

/// Someone reachable over Tor (D75): from their friend code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub id: String,
    pub onion: String,
    /// Their public key, as hex.
    pub key: String,
    /// The name they gave when they last called (may be empty).
    #[serde(default)]
    pub name: String,
}

/// One person's book.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    pub me: String,
    pub my_name: String,
    pub contacts: Vec<Contact>,
    pub rooms: Vec<Room>,
    pub invitations: Vec<Invitation>,
    pub messages: Vec<Message>,
    pub outbox: Vec<Outgoing>,
    /// Everybody on the home network: (id, name). Kept up to date by the
    /// network part; the Everyone room and "add a contact" use it.
    pub network: Vec<(String, String)>,
    /// Friend codes of the people on the home network: (id, code). Kept up
    /// to date by the network part; rooms pass them on (D75).
    #[serde(default)]
    pub network_codes: Vec<(String, String)>,
    /// My key pair (D75); made by the service.
    #[serde(default)]
    pub keys: Option<Keys>,
    /// My Tor address, once Tor has made it (without ".onion").
    #[serde(default)]
    pub onion: Option<String>,
    /// People I can reach over Tor.
    #[serde(default)]
    pub links: Vec<Link>,
    /// My status (D77): "active", "away" or "dnd". Empty means active.
    #[serde(default)]
    pub my_status: String,
    /// My contacts' statuses, as they last told: (id, status).
    #[serde(default)]
    pub statuses: Vec<(String, String)>,
    next_seq: u64,
}

impl Book {
    pub fn new(me: &str, my_name: &str) -> Self {
        Self {
            me: me.to_string(),
            my_name: my_name.to_string(),
            ..Self::default()
        }
    }

    // ------------------------------------------------------------ helpers

    fn post(&mut self, to: &str, event: Event) {
        self.next_seq += 1;
        self.outbox.push(Outgoing {
            seq: self.next_seq,
            to: to.to_string(),
            event,
        });
    }

    pub fn contact(&self, id: &str) -> Option<&Contact> {
        self.contacts.iter().find(|c| c.id == id)
    }

    fn contact_mut(&mut self, id: &str) -> Option<&mut Contact> {
        self.contacts.iter_mut().find(|c| c.id == id)
    }

    pub fn state(&self, id: &str) -> Option<ContactState> {
        self.contact(id).map(|c| c.state)
    }

    fn is_blocked(&self, id: &str) -> bool {
        self.state(id) == Some(ContactState::Blocked)
    }

    fn is_contact(&self, id: &str) -> bool {
        self.state(id) == Some(ContactState::Accepted)
    }

    pub fn room(&self, id: &str) -> Option<&Room> {
        self.rooms.iter().find(|r| r.id == id)
    }

    fn room_mut(&mut self, id: &str) -> Option<&mut Room> {
        self.rooms.iter_mut().find(|r| r.id == id)
    }

    /// A name for someone on the network (or in my contacts).
    pub fn name_of(&self, id: &str) -> String {
        if id == self.me {
            return self.my_name.clone();
        }
        self.network
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, n)| n.clone())
            .or_else(|| self.contact(id).map(|c| c.name.clone()))
            .or_else(|| {
                self.link(id)
                    .map(|l| l.name.clone())
                    .filter(|n| !n.is_empty())
            })
            .unwrap_or_else(|| "Someone".into())
    }

    /// Whoever else is on the network (for the Everyone room).
    fn everyone_else(&self) -> Vec<String> {
        self.network
            .iter()
            .map(|(id, _)| id.clone())
            .filter(|id| *id != self.me)
            .collect()
    }

    // ------------------------------------------------------------ friend codes

    /// My friend code, once Tor has given me an address.
    pub fn my_code(&self) -> Option<String> {
        FriendCode {
            onion: self.onion.clone()?,
            key: self.keys.as_ref()?.public.clone(),
            id: self.me.clone(),
        }
        .encode()
    }

    pub fn link(&self, id: &str) -> Option<&Link> {
        self.links.iter().find(|l| l.id == id)
    }

    /// Someone's friend code, if I know it.
    pub fn code_of(&self, id: &str) -> Option<String> {
        if id == self.me {
            return self.my_code();
        }
        if let Some(l) = self.link(id) {
            return FriendCode {
                onion: l.onion.clone(),
                key: l.key.clone(),
                id: l.id.clone(),
            }
            .encode();
        }
        self.network_codes
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, c)| c.clone())
    }

    /// Where to reach someone over Tor, if I know.
    pub fn reach(&self, id: &str) -> Option<FriendCode> {
        if id == self.me {
            return None;
        }
        FriendCode::parse(&self.code_of(id)?)
    }

    /// Remembers how to reach someone. The first key known for a person
    /// wins: a different one is refused.
    pub fn learn(&mut self, code: &FriendCode, name: &str) -> Result<(), Problem> {
        if code.id == self.me {
            return Err(Problem::Yourself);
        }
        let known = self
            .reach(&code.id)
            .map(|c| c.key)
            .or_else(|| self.link(&code.id).map(|l| l.key.clone()));
        if known.is_some_and(|k| k != code.key) {
            return Err(Problem::CodeChanged);
        }
        let name = name.trim();
        match self.links.iter_mut().find(|l| l.id == code.id) {
            Some(l) => {
                l.onion = code.onion.clone();
                if !name.is_empty() {
                    l.name = name.to_string();
                }
            }
            None => self.links.push(Link {
                id: code.id.clone(),
                onion: code.onion.clone(),
                key: code.key.clone(),
                name: name.to_string(),
            }),
        }
        // Their name, until they say otherwise (D75: a person added by
        // code shows as "Someone" until their computer answers).
        if !name.is_empty() {
            if let Some(c) = self.contact_mut(&code.id) {
                if c.state != ContactState::Blocked {
                    c.name = name.to_string();
                }
            }
        }
        Ok(())
    }

    /// Adds someone by their friend code (Contacts, D75): a contact
    /// request, as for anyone. Returns their id.
    pub fn add_friend(&mut self, code: &str) -> Result<String, Problem> {
        let code = FriendCode::parse(code).ok_or(Problem::BadCode)?;
        self.learn(&code, "")?;
        let name = self.name_of(&code.id);
        self.request_contact(&code.id, &name)?;
        Ok(code.id)
    }

    // ------------------------------------------------------------ status

    /// Someone's status (D77): "active", "away" or "dnd". Unknown people,
    /// and people who never said, are "active".
    pub fn status_of(&self, id: &str) -> &str {
        if id == self.me {
            return if self.my_status.is_empty() {
                "active"
            } else {
                &self.my_status
            };
        }
        self.statuses
            .iter()
            .find(|(i, _)| i == id)
            .map_or("active", |(_, s)| s.as_str())
    }

    /// Changes my status and tells my contacts. Only the newest change
    /// waits for each of them.
    pub fn set_status(&mut self, status: &str) -> Result<(), Problem> {
        if !STATUSES.contains(&status) {
            return Err(Problem::NoSuchStatus);
        }
        self.my_status = status.to_string();
        let contacts: Vec<String> = self
            .contacts
            .iter()
            .filter(|c| c.state == ContactState::Accepted)
            .map(|c| c.id.clone())
            .collect();
        for id in contacts {
            self.share_status(&id);
        }
        Ok(())
    }

    /// A new contact: tells them my status, unless it is the usual Active.
    fn new_contact_status(&mut self, id: &str) {
        if self.status_of(&self.me.clone()) != "active" {
            self.share_status(id);
        }
    }

    /// Tells one contact my status (replacing an older one still waiting).
    fn share_status(&mut self, id: &str) {
        self.outbox
            .retain(|o| !(o.to == id && matches!(o.event, Event::Status { .. })));
        let status = self.status_of(&self.me.clone()).to_string();
        self.post(id, Event::Status { status });
    }

    // ------------------------------------------------------------ contacts

    /// Adds someone: sends them a request (or, if they already asked me,
    /// accepts theirs).
    pub fn request_contact(&mut self, id: &str, name: &str) -> Result<(), Problem> {
        if id == self.me {
            return Err(Problem::Yourself);
        }
        match self.state(id) {
            Some(ContactState::Accepted) => return Err(Problem::AlreadyContact),
            Some(ContactState::Requested) => return Err(Problem::AlreadyAsked),
            Some(ContactState::Blocked) => return Err(Problem::Blocked),
            Some(ContactState::Incoming) => return self.answer(id, Answer::Add),
            None => {}
        }
        self.contacts.push(Contact {
            id: id.to_string(),
            name: name.to_string(),
            state: ContactState::Requested,
            before_block: None,
        });
        let me = self.my_name.clone();
        self.post(id, Event::ContactRequest { name: me });
        Ok(())
    }

    /// Answers someone's request: Add, Reject (they are not told), or Block.
    pub fn answer(&mut self, id: &str, answer: Answer) -> Result<(), Problem> {
        if self.state(id) != Some(ContactState::Incoming) {
            return Err(Problem::NoRequest);
        }
        match answer {
            Answer::Add => {
                if let Some(c) = self.contact_mut(id) {
                    c.state = ContactState::Accepted;
                }
                let me = self.my_name.clone();
                self.post(id, Event::ContactAccepted { name: me });
                self.new_contact_status(id);
            }
            Answer::Reject => self.contacts.retain(|c| c.id != id),
            Answer::Block => {
                if let Some(c) = self.contact_mut(id) {
                    c.before_block = None;
                    c.state = ContactState::Blocked;
                }
            }
        }
        Ok(())
    }

    /// Blocks anyone (a contact or not): nothing they send reaches me.
    pub fn block(&mut self, id: &str, name: &str) -> Result<(), Problem> {
        if id == self.me {
            return Err(Problem::Yourself);
        }
        match self.contact_mut(id) {
            Some(c) if c.state == ContactState::Blocked => {}
            Some(c) => {
                c.before_block =
                    (c.state == ContactState::Accepted).then_some(ContactState::Accepted);
                c.state = ContactState::Blocked;
            }
            None => self.contacts.push(Contact {
                id: id.to_string(),
                name: name.to_string(),
                state: ContactState::Blocked,
                before_block: None,
            }),
        }
        // Their invitations go too.
        self.invitations.retain(|i| i.from != id);
        Ok(())
    }

    /// Unblocks: a former contact is a contact again; anyone else is
    /// simply forgotten.
    pub fn unblock(&mut self, id: &str) -> Result<(), Problem> {
        let Some(c) = self.contact_mut(id) else {
            return Err(Problem::NotAContact);
        };
        if c.state != ContactState::Blocked {
            return Ok(());
        }
        match c.before_block.take() {
            Some(state) => c.state = state,
            None => self.contacts.retain(|c| c.id != id),
        }
        Ok(())
    }

    /// Removes a contact (or a request I sent).
    pub fn remove_contact(&mut self, id: &str) -> Result<(), Problem> {
        match self.state(id) {
            None => Err(Problem::NotAContact),
            Some(ContactState::Blocked) => Err(Problem::Blocked),
            Some(_) => {
                self.contacts.retain(|c| c.id != id);
                Ok(())
            }
        }
    }

    // ------------------------------------------------------------ rooms

    /// Creates a room and invites contacts to it.
    pub fn create_room(
        &mut self,
        room: &str,
        name: &str,
        invite: &[String],
    ) -> Result<(), Problem> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Problem::NoName);
        }
        if invite.iter().any(|id| !self.is_contact(id)) {
            return Err(Problem::NotAContact);
        }
        self.rooms.push(Room {
            id: room.to_string(),
            name: name.to_string(),
            owner: self.me.clone(),
            members: vec![self.me.clone()],
            invited: Vec::new(),
        });
        for id in invite {
            self.invite(room, id)?;
        }
        Ok(())
    }

    /// Invites a contact to a room I am in.
    pub fn invite(&mut self, room: &str, id: &str) -> Result<(), Problem> {
        if !self.is_contact(id) {
            return Err(Problem::NotAContact);
        }
        let me = self.me.clone();
        let Some(r) = self.room_mut(room) else {
            return Err(Problem::NoSuchRoom);
        };
        if !r.members.contains(&me) {
            return Err(Problem::NotInRoom);
        }
        if r.members.iter().any(|m| m == id) || r.invited.iter().any(|m| m == id) {
            return Err(Problem::AlreadyInRoom);
        }
        r.invited.push(id.to_string());
        let (room_id, room_name, members) = (r.id.clone(), r.name.clone(), r.members.clone());
        let codes = members.iter().filter_map(|m| self.code_of(m)).collect();
        let event = Event::RoomInvite {
            room: room_id,
            name: room_name,
            members,
            codes,
        };
        self.post(id, event);
        Ok(())
    }

    /// Joins a room I was invited to; its members are told.
    pub fn accept_invitation(&mut self, room: &str) -> Result<(), Problem> {
        let Some(pos) = self.invitations.iter().position(|i| i.room == room) else {
            return Err(Problem::NoInvitation);
        };
        let inv = self.invitations.remove(pos);
        let mut members = inv.members.clone();
        if !members.contains(&self.me) {
            members.push(self.me.clone());
        }
        self.rooms.retain(|r| r.id != room);
        self.rooms.push(Room {
            id: inv.room.clone(),
            name: inv.name.clone(),
            owner: inv.from.clone(),
            members: members.clone(),
            invited: Vec::new(),
        });
        let me = self.me.clone();
        for m in members.iter().filter(|m| **m != me) {
            self.post(
                m,
                Event::RoomJoined {
                    room: inv.room.clone(),
                },
            );
        }
        Ok(())
    }

    /// Says no to an invitation; the person who invited me is told.
    pub fn decline_invitation(&mut self, room: &str) -> Result<(), Problem> {
        let Some(pos) = self.invitations.iter().position(|i| i.room == room) else {
            return Err(Problem::NoInvitation);
        };
        let inv = self.invitations.remove(pos);
        self.post(&inv.from, Event::RoomDeclined { room: inv.room });
        Ok(())
    }

    /// Leaves a room; its members are told.
    pub fn leave_room(&mut self, room: &str) -> Result<(), Problem> {
        if room == EVERYONE {
            return Err(Problem::EveryoneRoom);
        }
        let Some(r) = self.room(room).cloned() else {
            return Err(Problem::NoSuchRoom);
        };
        self.rooms.retain(|x| x.id != room);
        let me = self.me.clone();
        for m in r.members.iter().filter(|m| **m != me) {
            self.post(
                m,
                Event::RoomLeft {
                    room: room.to_string(),
                },
            );
        }
        Ok(())
    }

    // ------------------------------------------------------------ messages

    /// Whether I may write in a conversation (and why not).
    pub fn can_send(&self, to: &Conversation) -> Result<(), Problem> {
        match to {
            Conversation::Direct(id) if self.is_blocked(id) => Err(Problem::Blocked),
            Conversation::Direct(id) if !self.is_contact(id) => Err(Problem::NotAContact),
            Conversation::Direct(_) => Ok(()),
            Conversation::Room(r) if r == EVERYONE => Ok(()),
            Conversation::Room(r) => match self.room(r) {
                None => Err(Problem::NoSuchRoom),
                Some(room) if !room.members.contains(&self.me) => Err(Problem::NotInRoom),
                Some(_) => Ok(()),
            },
        }
    }

    /// Sends text; it waits in the outbox for each recipient.
    pub fn send(
        &mut self,
        to: &Conversation,
        id: &str,
        sent: u64,
        text: &str,
    ) -> Result<Message, Problem> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Problem::Empty);
        }
        self.can_send(to)?;
        let (room, recipients) = match to {
            Conversation::Direct(p) => (None, vec![p.clone()]),
            Conversation::Room(r) if r == EVERYONE => (Some(r.clone()), self.everyone_else()),
            Conversation::Room(r) => {
                let members = self.room(r).map(|x| x.members.clone()).unwrap_or_default();
                (
                    Some(r.clone()),
                    members.into_iter().filter(|m| *m != self.me).collect(),
                )
            }
        };
        let message = Message {
            id: id.to_string(),
            conversation: to.clone(),
            author: self.me.clone(),
            sent,
            text: text.to_string(),
        };
        self.messages.push(message.clone());
        for r in recipients {
            self.post(
                &r,
                Event::Text {
                    id: id.to_string(),
                    room: room.clone(),
                    sent,
                    text: text.to_string(),
                },
            );
        }
        Ok(message)
    }

    /// Who hasn't received this conversation's messages yet, `grace_ms`
    /// after they were sent (D96): their computer is off or asleep. Each
    /// person once, in the order they were first waited for.
    pub fn not_delivered(&self, to: &Conversation, now_ms: u64, grace_ms: u64) -> Vec<String> {
        let mut who: Vec<String> = Vec::new();
        for o in &self.outbox {
            let Event::Text { room, sent, .. } = &o.event else {
                continue;
            };
            let here = match (to, room) {
                (Conversation::Direct(person), None) => *person == o.to,
                (Conversation::Room(r), Some(x)) => r == x,
                _ => false,
            };
            if here && now_ms.saturating_sub(*sent) >= grace_ms && !who.contains(&o.to) {
                who.push(o.to.clone());
            }
        }
        who
    }

    /// The recipient's computer confirmed it: no longer waiting.
    pub fn delivered(&mut self, seq: u64) {
        self.outbox.retain(|o| o.seq != seq);
    }

    /// What waits for one person (oldest first).
    pub fn waiting_for(&self, id: &str) -> Vec<&Outgoing> {
        self.outbox.iter().filter(|o| o.to == id).collect()
    }

    /// A conversation's messages, oldest first.
    pub fn conversation(&self, c: &Conversation) -> Vec<&Message> {
        let mut out: Vec<&Message> = self
            .messages
            .iter()
            .filter(|m| m.conversation == *c)
            .collect();
        out.sort_by_key(|m| m.sent);
        out
    }

    // ------------------------------------------------------------ receiving

    /// Something arrived from `from`. Returns whether it was taken in
    /// (nothing from blocked people is).
    pub fn receive(&mut self, from: &str, event: Event) -> bool {
        if from == self.me || self.is_blocked(from) {
            return false;
        }
        match event {
            Event::ContactRequest { name } => match self.state(from) {
                // We both asked: contacts.
                Some(ContactState::Requested) => {
                    if let Some(c) = self.contact_mut(from) {
                        c.state = ContactState::Accepted;
                        c.name = name;
                    }
                    let me = self.my_name.clone();
                    self.post(from, Event::ContactAccepted { name: me });
                    self.new_contact_status(from);
                    true
                }
                // Asked again (they lost it): say yes again.
                Some(ContactState::Accepted) => {
                    let me = self.my_name.clone();
                    self.post(from, Event::ContactAccepted { name: me });
                    true
                }
                Some(ContactState::Incoming) => false,
                Some(ContactState::Blocked) => false,
                None => {
                    self.contacts.push(Contact {
                        id: from.to_string(),
                        name,
                        state: ContactState::Incoming,
                        before_block: None,
                    });
                    true
                }
            },
            Event::ContactAccepted { name } => {
                if self.state(from) == Some(ContactState::Requested) {
                    if let Some(c) = self.contact_mut(from) {
                        c.state = ContactState::Accepted;
                        c.name = name;
                    }
                    self.new_contact_status(from);
                    true
                } else {
                    false
                }
            }
            Event::RoomInvite {
                room,
                name,
                members,
                codes,
            } => {
                // Only from contacts, and not for a room I'm already in.
                if !self.is_contact(from)
                    || self.room(&room).is_some()
                    || self.invitations.iter().any(|i| i.room == room)
                {
                    return false;
                }
                // How to reach the other members (first key wins).
                for code in codes.iter().filter_map(|c| FriendCode::parse(c)) {
                    if members.contains(&code.id) {
                        let _ = self.learn(&code, "");
                    }
                }
                self.invitations.push(Invitation {
                    room,
                    name,
                    from: from.to_string(),
                    members,
                });
                true
            }
            Event::RoomJoined { room } => {
                let me = self.me.clone();
                match self.room_mut(&room) {
                    Some(r) if r.members.contains(&me) => {
                        r.invited.retain(|m| m != from);
                        if !r.members.iter().any(|m| m == from) {
                            r.members.push(from.to_string());
                        }
                        true
                    }
                    _ => false,
                }
            }
            Event::RoomDeclined { room } => match self.room_mut(&room) {
                Some(r) => {
                    r.invited.retain(|m| m != from);
                    true
                }
                None => false,
            },
            Event::RoomLeft { room } => match self.room_mut(&room) {
                Some(r) => {
                    r.members.retain(|m| m != from);
                    true
                }
                None => false,
            },
            Event::Status { status } => {
                if !self.is_contact(from) || !STATUSES.contains(&status.as_str()) {
                    return false;
                }
                self.statuses.retain(|(i, _)| i != from);
                self.statuses.push((from.to_string(), status));
                true
            }
            Event::Text {
                id,
                room,
                sent,
                text,
            } => {
                let conversation = match room {
                    None if self.is_contact(from) => Conversation::Direct(from.to_string()),
                    None => return false,
                    Some(r) if r == EVERYONE => Conversation::Room(r),
                    Some(r) => match self.room(&r) {
                        Some(x)
                            if x.members.contains(&self.me)
                                && x.members.iter().any(|m| m == from) =>
                        {
                            Conversation::Room(r)
                        }
                        _ => return false,
                    },
                };
                // Delivered twice (a lost confirmation): kept once.
                if self.messages.iter().any(|m| m.id == id && m.author == from) {
                    return true;
                }
                self.messages.push(Message {
                    id,
                    conversation,
                    author: from.to_string(),
                    sent,
                    text,
                });
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Delivers everything waiting in `from`'s outbox to `to`.
    fn deliver(from: &mut Book, to: &mut Book) {
        let waiting: Vec<Outgoing> = from
            .outbox
            .iter()
            .filter(|o| o.to == to.me)
            .cloned()
            .collect();
        for o in waiting {
            to.receive(&from.me, o.event);
            from.delivered(o.seq);
        }
    }

    fn pair() -> (Book, Book) {
        let mut a = Book::new("ada", "Ada");
        let mut b = Book::new("ben", "Ben");
        let net = vec![
            ("ada".to_string(), "Ada".to_string()),
            ("ben".to_string(), "Ben".to_string()),
        ];
        a.network = net.clone();
        b.network = net;
        (a, b)
    }

    fn contacts() -> (Book, Book) {
        let (mut a, mut b) = pair();
        a.request_contact("ben", "Ben").ok();
        deliver(&mut a, &mut b);
        b.answer("ada", Answer::Add).ok();
        deliver(&mut b, &mut a);
        (a, b)
    }

    #[test]
    fn a_request_needs_a_yes() {
        let (mut a, mut b) = pair();
        assert_eq!(a.request_contact("ben", "Ben"), Ok(()));
        assert_eq!(a.state("ben"), Some(ContactState::Requested));
        deliver(&mut a, &mut b);
        assert_eq!(b.state("ada"), Some(ContactState::Incoming));
        // Not contacts yet: no direct messages either way.
        assert_eq!(
            a.can_send(&Conversation::Direct("ben".into())),
            Err(Problem::NotAContact)
        );
        assert_eq!(b.answer("ada", Answer::Add), Ok(()));
        deliver(&mut b, &mut a);
        assert_eq!(a.state("ben"), Some(ContactState::Accepted));
        assert_eq!(b.state("ada"), Some(ContactState::Accepted));
        assert!(a.outbox.is_empty() && b.outbox.is_empty());
    }

    #[test]
    fn reject_is_silent_and_block_stops_everything() {
        let (mut a, mut b) = pair();
        a.request_contact("ben", "Ben").ok();
        deliver(&mut a, &mut b);
        b.answer("ada", Answer::Reject).ok();
        assert_eq!(b.state("ada"), None);
        deliver(&mut b, &mut a);
        // Ada is not told; her request just waits.
        assert_eq!(a.state("ben"), Some(ContactState::Requested));

        let (mut a, mut b) = pair();
        a.request_contact("ben", "Ben").ok();
        deliver(&mut a, &mut b);
        b.answer("ada", Answer::Block).ok();
        assert_eq!(b.state("ada"), Some(ContactState::Blocked));
        // Nothing from Ada reaches Ben any more.
        assert!(!b.receive("ada", Event::ContactRequest { name: "Ada".into() }));
        assert!(!b.receive(
            "ada",
            Event::Text {
                id: "1".into(),
                room: Some(EVERYONE.into()),
                sent: 1,
                text: "hi".into()
            }
        ));
        assert!(b.messages.is_empty());
    }

    #[test]
    fn both_asking_makes_contacts() {
        let (mut a, mut b) = pair();
        a.request_contact("ben", "Ben").ok();
        b.request_contact("ada", "Ada").ok();
        deliver(&mut a, &mut b);
        deliver(&mut b, &mut a);
        deliver(&mut a, &mut b);
        assert_eq!(a.state("ben"), Some(ContactState::Accepted));
        assert_eq!(b.state("ada"), Some(ContactState::Accepted));
    }

    #[test]
    fn direct_messages_between_contacts_only() {
        let (mut a, mut b) = contacts();
        let to_ben = Conversation::Direct("ben".into());
        assert!(a.send(&to_ben, "m1", 10, "Hello Ben").is_ok());
        // Waits until delivered.
        assert_eq!(a.waiting_for("ben").len(), 1);
        // Said to be waiting only after the grace time (D96).
        assert!(a.not_delivered(&to_ben, 20, 30).is_empty());
        assert_eq!(a.not_delivered(&to_ben, 40, 30), vec!["ben".to_string()]);
        assert!(a
            .not_delivered(&Conversation::Direct("cy".into()), 40, 30)
            .is_empty());
        deliver(&mut a, &mut b);
        assert!(a.waiting_for("ben").is_empty());
        assert!(a.not_delivered(&to_ben, 40, 30).is_empty());
        let got = b.conversation(&Conversation::Direct("ada".into()));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].text, "Hello Ben");
        // Delivered twice: kept once.
        b.receive(
            "ada",
            Event::Text {
                id: "m1".into(),
                room: None,
                sent: 10,
                text: "Hello Ben".into(),
            },
        );
        assert_eq!(b.messages.len(), 1);
        // Someone who isn't a contact can't message Ben directly.
        assert!(!b.receive(
            "cat",
            Event::Text {
                id: "x".into(),
                room: None,
                sent: 1,
                text: "hi".into()
            }
        ));
        assert_eq!(a.send(&to_ben, "m2", 11, "   "), Err(Problem::Empty));
    }

    #[test]
    fn status_reaches_contacts_only() {
        let (mut ada, mut ben) = contacts();
        assert_eq!(ben.status_of(&ada.me), "active");
        assert_eq!(ada.set_status("nonsense"), Err(Problem::NoSuchStatus));
        assert!(ada.set_status("away").is_ok());
        assert!(ada.set_status("dnd").is_ok());
        // Only the newest change waits.
        assert_eq!(ada.waiting_for(&ben.me).len(), 1);
        deliver(&mut ada, &mut ben);
        assert_eq!(ben.status_of(&ada.me), "dnd");
        assert_eq!(ada.status_of(&ada.me.clone()), "dnd");
        // Someone who is not a contact is not believed.
        let mut stranger = Book::new("cleo", "Cleo");
        stranger.post(
            &ben.me.clone(),
            Event::Status {
                status: "away".into(),
            },
        );
        deliver(&mut stranger, &mut ben);
        assert_eq!(ben.status_of("cleo"), "active");
        // A new contact hears it when they become contacts.
        let (mut ada2, mut ben2) = pair();
        assert!(ada2.set_status("dnd").is_ok());
        assert!(ada2.request_contact(&ben2.me.clone(), "Ben").is_ok());
        deliver(&mut ada2, &mut ben2);
        assert!(ben2.answer(&ada2.me.clone(), Answer::Add).is_ok());
        deliver(&mut ben2, &mut ada2);
        deliver(&mut ada2, &mut ben2);
        assert_eq!(ben2.status_of(&ada2.me), "dnd");
    }

    #[test]
    fn blocking_a_contact_and_unblocking() {
        let (mut a, mut b) = contacts();
        b.block("ada", "Ada").ok();
        a.send(&Conversation::Direct("ben".into()), "m1", 1, "Hi")
            .ok();
        deliver(&mut a, &mut b);
        assert!(b.messages.is_empty());
        assert_eq!(
            b.can_send(&Conversation::Direct("ada".into())),
            Err(Problem::Blocked)
        );
        assert_eq!(b.remove_contact("ada"), Err(Problem::Blocked));
        // Unblocking a former contact makes them a contact again.
        b.unblock("ada").ok();
        assert_eq!(b.state("ada"), Some(ContactState::Accepted));
        // Unblocking someone who never was a contact forgets them.
        b.block("cat", "Cat").ok();
        b.unblock("cat").ok();
        assert_eq!(b.state("cat"), None);
    }

    #[test]
    fn rooms_need_an_accepted_invitation() {
        let (mut a, mut b) = contacts();
        assert_eq!(
            a.create_room("r1", "Holiday", &["cat".into()]),
            Err(Problem::NotAContact)
        );
        assert_eq!(a.create_room("r1", "  ", &[]), Err(Problem::NoName));
        assert_eq!(a.create_room("r1", "Holiday", &["ben".into()]), Ok(()));
        assert_eq!(
            a.room("r1").map(|r| r.invited.clone()),
            Some(vec!["ben".to_string()])
        );
        deliver(&mut a, &mut b);
        // Ben is invited, not a member.
        assert!(b.room("r1").is_none());
        assert_eq!(b.invitations.len(), 1);
        // Messages to the room don't reach Ben before he accepts.
        a.send(&Conversation::Room("r1".into()), "m1", 1, "Plans?")
            .ok();
        assert!(a.waiting_for("ben").is_empty());
        assert_eq!(b.accept_invitation("r1"), Ok(()));
        deliver(&mut b, &mut a);
        assert_eq!(a.room("r1").map(|r| r.members.len()), Some(2));
        a.send(&Conversation::Room("r1".into()), "m2", 2, "Welcome")
            .ok();
        deliver(&mut a, &mut b);
        assert_eq!(b.conversation(&Conversation::Room("r1".into())).len(), 1);
        // Leaving tells the others.
        b.leave_room("r1").ok();
        deliver(&mut b, &mut a);
        assert_eq!(a.room("r1").map(|r| r.members.len()), Some(1));
    }

    #[test]
    fn declining_an_invitation() {
        let (mut a, mut b) = contacts();
        a.create_room("r1", "Holiday", &["ben".into()]).ok();
        deliver(&mut a, &mut b);
        assert_eq!(b.decline_invitation("r1"), Ok(()));
        deliver(&mut b, &mut a);
        assert!(b.room("r1").is_none());
        assert_eq!(a.room("r1").map(|r| r.invited.len()), Some(0));
        // Invitations only come from contacts.
        assert!(!b.receive(
            "cat",
            Event::RoomInvite {
                room: "r9".into(),
                name: "x".into(),
                members: vec!["cat".into()],
                codes: vec![]
            }
        ));
    }

    #[test]
    fn everyone_room_reaches_the_whole_network() {
        let (mut a, mut b) = pair();
        // Not contacts, but both on the network.
        let all = Conversation::Room(EVERYONE.into());
        assert!(a.send(&all, "m1", 1, "Dinner at 7").is_ok());
        deliver(&mut a, &mut b);
        assert_eq!(b.conversation(&all).len(), 1);
        assert_eq!(a.leave_room(EVERYONE), Err(Problem::EveryoneRoom));
    }

    #[test]
    fn the_book_is_saved_and_read_back() {
        let (a, _) = contacts();
        let text = serde_json::to_string(&a).unwrap_or_default();
        let back: Book = serde_json::from_str(&text).unwrap_or_default();
        assert_eq!(back, a);
    }
}
