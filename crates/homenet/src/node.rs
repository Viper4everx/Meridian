//! One computer on the home network (Milestone 17, part 2): its people's
//! books, the other computers it knows, and the exchanges with them.
//!
//! - Each **person** (account) on this computer has a [`Book`], saved in
//!   `people/UID.json`, readable only by the service.
//! - Each **other computer** is a [`Peer`] (its people and its address),
//!   learned from its announcements and its "hello".
//! - An **exchange** (this computer calls another): hello both ways, then
//!   everything waiting for that computer's people, each confirmed.
//! - **Serving** (another computer calls): the same, the other way round.
//!
//! The lock on the node is held only while deciding, never while waiting
//! for the network.

use std::collections::BTreeMap;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::book::Book;
use crate::friend::{FriendCode, Keys};
use crate::network::{random_id, NetError, NetworkInfo, CHAT_PORT};
use crate::wire::{Frame, Session};

/// Another computer on the network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub computer: String,
    pub name: String,
    pub people: Vec<(String, String)>,
    #[serde(default)]
    pub addr: Option<SocketAddr>,
    /// Its people's friend codes: (id, code) (D75).
    #[serde(default)]
    pub codes: Vec<(String, String)>,
}

#[derive(Debug, Default)]
pub struct Node {
    dir: PathBuf,
    pub computer_name: String,
    pub network: Option<NetworkInfo>,
    /// Each person on this computer, by user id.
    pub books: BTreeMap<u32, Book>,
    /// Other computers, by computer id.
    pub peers: BTreeMap<String, Peer>,
}

fn read_json<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Writes a file only the service can read (mode 0600), atomically.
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
    f.sync_all()?;
    std::fs::rename(tmp, path)
}

impl Node {
    /// Reads everything kept in `dir`.
    pub fn load(dir: &Path, computer_name: &str) -> Self {
        let mut node = Self {
            dir: dir.to_path_buf(),
            computer_name: computer_name.to_string(),
            network: read_json(&dir.join("network.json")),
            peers: read_json(&dir.join("peers.json")).unwrap_or_default(),
            books: BTreeMap::new(),
        };
        if let Ok(entries) = std::fs::read_dir(dir.join("people")) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if let Some(uid) = name
                    .strip_suffix(".json")
                    .and_then(|u| u.parse::<u32>().ok())
                {
                    if let Some(book) = read_json(&e.path()) {
                        node.books.insert(uid, book);
                    }
                }
            }
        }
        node.refresh_lists();
        node
    }

    pub fn save(&self) -> std::io::Result<()> {
        match &self.network {
            Some(n) => write_private(
                &self.dir.join("network.json"),
                &serde_json::to_string_pretty(n)?,
            )?,
            None => {
                let _ = std::fs::remove_file(self.dir.join("network.json"));
            }
        }
        write_private(
            &self.dir.join("peers.json"),
            &serde_json::to_string_pretty(&self.peers)?,
        )?;
        for (uid, book) in &self.books {
            write_private(
                &self.dir.join("people").join(format!("{uid}.json")),
                &serde_json::to_string(book)?,
            )?;
        }
        Ok(())
    }

    /// The person's book, made the first time they use Messages.
    pub fn person(&mut self, uid: u32, name: &str) -> Result<&mut Book, NetError> {
        if let std::collections::btree_map::Entry::Vacant(e) = self.books.entry(uid) {
            e.insert(Book::new(&random_id()?, name));
            self.refresh_lists();
        }
        let book = self.books.get_mut(&uid).ok_or(NetError::Damaged)?;
        // Their name may have changed in Settings.
        if book.my_name != name && !name.is_empty() {
            book.my_name = name.to_string();
        }
        // Their key pair for chatting over Tor (D75).
        if book.keys.is_none() {
            book.keys = Some(Keys::generate()?);
        }
        Ok(book)
    }

    /// People on this computer: (id, name).
    pub fn local_people(&self) -> Vec<(String, String)> {
        self.books
            .values()
            .map(|b| (b.me.clone(), b.my_name.clone()))
            .collect()
    }

    /// Everybody on the network, this computer's people first.
    pub fn all_people(&self) -> Vec<(String, String)> {
        let mut all = self.local_people();
        for p in self.peers.values() {
            for person in &p.people {
                if !all.iter().any(|(id, _)| *id == person.0) {
                    all.push(person.clone());
                }
            }
        }
        all
    }

    /// Friend codes of everybody on the network: (id, code).
    pub fn all_codes(&self) -> Vec<(String, String)> {
        let mut all: Vec<(String, String)> = self
            .books
            .values()
            .filter_map(|b| Some((b.me.clone(), b.my_code()?)))
            .collect();
        for p in self.peers.values() {
            for c in &p.codes {
                if !all.iter().any(|(id, _)| *id == c.0) {
                    all.push(c.clone());
                }
            }
        }
        all
    }

    /// Gives every book the current list of people on the network.
    pub fn refresh_lists(&mut self) {
        let all = self.all_people();
        let codes = if self.network.is_some() {
            self.all_codes()
        } else {
            Vec::new()
        };
        for b in self.books.values_mut() {
            b.network = all.clone();
            b.network_codes = codes.clone();
        }
    }

    fn hello(&self) -> Option<Frame> {
        let net = self.network.as_ref()?;
        Some(Frame::Hello {
            computer: net.computer.clone(),
            name: self.computer_name.clone(),
            people: self.local_people(),
            codes: self
                .books
                .values()
                .filter_map(|b| Some((b.me.clone(), b.my_code()?)))
                .collect(),
        })
    }

    /// Learns about another computer from its hello.
    fn met(&mut self, frame: &Frame, addr: Option<SocketAddr>) {
        if let Frame::Hello {
            computer,
            name,
            people,
            codes,
        } = frame
        {
            let mine = self.network.as_ref().map(|n| n.computer.clone());
            if mine.as_deref() == Some(computer.as_str()) {
                return;
            }
            let entry = self.peers.entry(computer.clone()).or_insert_with(|| Peer {
                computer: computer.clone(),
                name: name.clone(),
                people: Vec::new(),
                addr: None,
                codes: Vec::new(),
            });
            entry.name = name.clone();
            entry.people = people.clone();
            entry.codes = codes.clone();
            if let Some(a) = addr {
                entry.addr = Some(SocketAddr::new(a.ip(), CHAT_PORT));
            }
            self.refresh_lists();
        }
    }

    /// Records where a computer was seen (from its announcement).
    pub fn seen(&mut self, computer: &str, addr: SocketAddr) {
        if let Some(p) = self.peers.get_mut(computer) {
            p.addr = Some(addr);
        } else {
            self.peers.insert(
                computer.to_string(),
                Peer {
                    computer: computer.to_string(),
                    name: String::new(),
                    people: Vec::new(),
                    addr: Some(addr),
                    codes: Vec::new(),
                },
            );
        }
    }

    /// Everything waiting for the people on `computer`.
    fn waiting_for(&self, computer: &str) -> Vec<Frame> {
        let Some(peer) = self.peers.get(computer) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for book in self.books.values() {
            for o in &book.outbox {
                if peer.people.iter().any(|(id, _)| *id == o.to) {
                    out.push(Frame::Deliver {
                        from: book.me.clone(),
                        to: o.to.clone(),
                        seq: o.seq,
                        event: o.event.clone(),
                    });
                }
            }
        }
        out
    }

    /// Takes in one frame from another computer; returns the reply, if any.
    fn take(&mut self, frame: Frame) -> Option<Frame> {
        match frame {
            Frame::Deliver {
                from,
                to,
                seq,
                event,
            } => {
                let book = self.books.values_mut().find(|b| b.me == to)?;
                book.receive(&from, event);
                // Confirmed even if the rules refused it (blocked, not a
                // contact): it reached the right computer.
                Some(Frame::Ack { from, seq })
            }
            Frame::Ack { from, seq } => {
                if let Some(book) = self.books.values_mut().find(|b| b.me == from) {
                    book.delivered(seq);
                }
                None
            }
            _ => None,
        }
    }

    // ------------------------------------------------------------ over Tor (D75)

    /// Person `uid`'s Tor address (once Tor has made it).
    pub fn set_onion(&mut self, uid: u32, onion: &str) {
        let changed = self
            .books
            .get_mut(&uid)
            .is_some_and(|b| b.onion.as_deref() != Some(onion));
        if changed {
            if let Some(b) = self.books.get_mut(&uid) {
                b.onion = Some(onion.to_string());
            }
            self.refresh_lists();
            let _ = self.save();
        }
    }

    /// What person `uid` says first on a call: their keys and hello.
    pub fn friend_hello(&self, uid: u32) -> Option<(Keys, Frame)> {
        let b = self.books.get(&uid)?;
        Some((
            b.keys.clone()?,
            Frame::Friend {
                id: b.me.clone(),
                name: b.my_name.clone(),
                code: b.my_code()?,
            },
        ))
    }

    /// The other person's hello, checked against the key their connection
    /// really used. Returns their id.
    pub fn friend_met(
        &mut self,
        uid: u32,
        frame: &Frame,
        key: &[u8; 32],
    ) -> Result<String, NetError> {
        let Frame::Friend { id, name, code } = frame else {
            return Err(NetError::Damaged);
        };
        let code = FriendCode::parse(code).ok_or(NetError::Damaged)?;
        if code.id != *id || code.key != crate::network::to_hex(key) {
            return Err(NetError::Damaged);
        }
        let book = self.books.get_mut(&uid).ok_or(NetError::Damaged)?;
        book.learn(&code, name).map_err(|_| NetError::Damaged)?;
        Ok(code.id)
    }

    /// Everything person `uid` has waiting for `to`.
    pub fn friend_waiting(&self, uid: u32, to: &str) -> Vec<Frame> {
        let Some(b) = self.books.get(&uid) else {
            return Vec::new();
        };
        b.waiting_for(to)
            .into_iter()
            .map(|o| Frame::Deliver {
                from: b.me.clone(),
                to: o.to.clone(),
                seq: o.seq,
                event: o.event.clone(),
            })
            .collect()
    }

    /// Takes in one frame from `from` (whose key was checked) for person
    /// `uid`; returns the reply, if any. Nobody can speak for someone else.
    pub fn friend_take(&mut self, uid: u32, from: &str, frame: Frame) -> Option<Frame> {
        let book = self.books.get_mut(&uid)?;
        match frame {
            Frame::Deliver {
                from: f,
                to,
                seq,
                event,
            } if f == from && to == book.me => {
                book.receive(from, event);
                Some(Frame::Ack { from: f, seq })
            }
            Frame::Ack { from: f, seq } if f == book.me => {
                // Only confirms what was waiting for that person.
                if book.outbox.iter().any(|o| o.seq == seq && o.to == from) {
                    book.delivered(seq);
                }
                None
            }
            _ => None,
        }
    }

    /// Who to call over Tor: (person here, the other person's code), for
    /// everything waiting that the home network can't carry right now.
    pub fn friends_to_call(&self) -> Vec<(u32, FriendCode)> {
        let at_home = |id: &str| {
            self.peers
                .values()
                .any(|p| p.addr.is_some() && p.people.iter().any(|(i, _)| i == id))
        };
        let mut out: Vec<(u32, FriendCode)> = Vec::new();
        for (uid, b) in &self.books {
            if b.onion.is_none() {
                continue;
            }
            for o in &b.outbox {
                if (self.network.is_some() && at_home(&o.to))
                    || out.iter().any(|(u, c)| u == uid && c.id == o.to)
                {
                    continue;
                }
                if let Some(code) = b.reach(&o.to) {
                    out.push((*uid, code));
                }
            }
        }
        out
    }

    /// Whether anything waits for people we don't have an address for.
    pub fn computers_to_call(&self) -> Vec<(String, SocketAddr)> {
        self.peers
            .values()
            .filter_map(|p| p.addr.map(|a| (p.computer.clone(), a)))
            .collect()
    }
}

/// Calls another computer: hello both ways, then delivers what waits for
/// its people. Returns whether anything changed here.
pub fn exchange(node: &Mutex<Node>, addr: SocketAddr) -> Result<bool, NetError> {
    let (key, hello) = {
        let n = node.lock().map_err(|_| NetError::Damaged)?;
        let Some(net) = n.network.as_ref() else {
            return Ok(false);
        };
        (net.key_bytes()?, n.hello())
    };
    let Some(hello) = hello else { return Ok(false) };
    let stream = TcpStream::connect_timeout(&addr, crate::wire::TIMEOUT)?;
    let mut s = Session::connect(stream, &key)?;
    s.send(&hello)?;
    let theirs = s.recv()?;
    let computer = match &theirs {
        Frame::Hello { computer, .. } => computer.clone(),
        _ => return Err(NetError::Damaged),
    };
    let waiting = {
        let mut n = node.lock().map_err(|_| NetError::Damaged)?;
        n.met(&theirs, Some(addr));
        n.waiting_for(&computer)
    };
    let mut changed = false;
    for frame in waiting {
        s.send(&frame)?;
        let reply = s.recv()?;
        let mut n = node.lock().map_err(|_| NetError::Damaged)?;
        n.take(reply);
        changed = true;
    }
    s.send(&Frame::Bye)?;
    if changed {
        if let Ok(n) = node.lock() {
            let _ = n.save();
        }
    }
    Ok(true)
}

/// Serves a computer that called this one.
pub fn serve(node: &Mutex<Node>, stream: TcpStream) -> Result<bool, NetError> {
    let addr = stream.peer_addr().ok();
    let key = {
        let n = node.lock().map_err(|_| NetError::Damaged)?;
        let Some(net) = n.network.as_ref() else {
            return Ok(false);
        };
        net.key_bytes()?
    };
    let mut s = Session::accept(stream, &key)?;
    let theirs = s.recv()?;
    let mine = {
        let mut n = node.lock().map_err(|_| NetError::Damaged)?;
        n.met(&theirs, addr);
        n.hello()
    };
    if let Some(h) = mine {
        s.send(&h)?;
    }
    let mut changed = false;
    loop {
        match s.recv()? {
            Frame::Bye => break,
            frame => {
                let reply = {
                    let mut n = node.lock().map_err(|_| NetError::Damaged)?;
                    n.take(frame)
                };
                if let Some(r) = reply {
                    s.send(&r)?;
                }
                changed = true;
            }
        }
    }
    if let Ok(n) = node.lock() {
        let _ = n.save();
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::{Answer, ContactState, Conversation};
    use std::net::TcpListener;

    fn dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("homenet-{name}-{}", std::process::id()))
    }

    fn temp(name: &str) -> PathBuf {
        let d = dir(name);
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// Two computers on one network, each with one person.
    fn two() -> Result<(Mutex<Node>, Mutex<Node>, String, String), NetError> {
        let net = NetworkInfo::create("Smith Home")?;
        let mut a = Node::load(&temp("a"), "Kitchen");
        a.network = Some(net.clone());
        let ada = a.person(1000, "Ada")?.me.clone();
        let mut b = Node::load(&temp("b"), "Laptop");
        b.network = Some(NetworkInfo {
            computer: random_id()?,
            ..net
        });
        let ben = b.person(1000, "Ben")?.me.clone();
        Ok((Mutex::new(a), Mutex::new(b), ada, ben))
    }

    /// `from` calls `to` once (a real encrypted connection on this computer).
    fn call(from: &Mutex<Node>, to: &'static Mutex<Node>) -> Result<(), NetError> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let server = std::thread::spawn(move || -> Result<bool, NetError> {
            let (stream, _) = listener.accept()?;
            serve(to, stream)
        });
        exchange(from, addr)?;
        server.join().map_err(|_| NetError::Damaged)??;
        Ok(())
    }

    #[test]
    fn two_computers_become_contacts_and_talk() -> Result<(), NetError> {
        let (a, b, ada, ben) = two()?;
        let a: &'static Mutex<Node> = Box::leak(Box::new(a));
        let b: &'static Mutex<Node> = Box::leak(Box::new(b));
        // They meet: each learns the other's people.
        call(a, b)?;
        call(b, a)?;
        assert!(a
            .lock()
            .map_err(|_| NetError::Damaged)?
            .all_people()
            .iter()
            .any(|(id, _)| *id == ben));
        // Ada adds Ben; Ben adds her back.
        a.lock()
            .map_err(|_| NetError::Damaged)?
            .person(1000, "Ada")?
            .request_contact(&ben, "Ben")
            .ok();
        call(a, b)?;
        b.lock()
            .map_err(|_| NetError::Damaged)?
            .person(1000, "Ben")?
            .answer(&ada, Answer::Add)
            .ok();
        call(b, a)?;
        let state = a
            .lock()
            .map_err(|_| NetError::Damaged)?
            .person(1000, "Ada")?
            .state(&ben);
        assert_eq!(state, Some(ContactState::Accepted));
        // A message, delivered and confirmed.
        a.lock()
            .map_err(|_| NetError::Damaged)?
            .person(1000, "Ada")?
            .send(
                &Conversation::Direct(ben.clone()),
                "m1",
                5,
                "Dinner's ready",
            )
            .ok();
        call(a, b)?;
        let got = b
            .lock()
            .map_err(|_| NetError::Damaged)?
            .person(1000, "Ben")?
            .conversation(&Conversation::Direct(ada.clone()))
            .len();
        assert_eq!(got, 1);
        assert!(a
            .lock()
            .map_err(|_| NetError::Damaged)?
            .person(1000, "Ada")?
            .outbox
            .is_empty());
        // Saved and read back.
        let back = Node::load(&dir("b"), "Laptop");
        assert_eq!(back.books.len(), 1);
        Ok(())
    }
}
