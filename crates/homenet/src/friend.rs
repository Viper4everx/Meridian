//! Chatting with people anywhere over Tor (D75, your answers): peer to
//! peer, no servers, no accounts.
//!
//! - **Friend code:** each person has one. It holds their Tor address (an
//!   "onion address": where their computer can be reached, without telling
//!   anyone where it is), their public key, and their id. It's shared any
//!   way people like and typed in Contacts.
//! - **Keys:** each person has a key pair ([`Keys`]); the private half
//!   never leaves the service. Connections use the Noise protocol, pattern
//!   XK: the caller must already know the other person's public key (from
//!   the code), and the caller's key is sent inside the encryption. So
//!   each side knows for sure who is on the other end, and nobody else
//!   can read or change anything.
//! - **The first key wins:** once a person's key is known, a different key
//!   for the same id is refused (someone pretending to be them).
//!
//! Rust concept: the connection functions are `async` and work on any
//! stream (`S`), so tests use a plain local connection and the service
//! uses a Tor connection, with the same code.

use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::network::{from_hex, to_hex, NetError};
use crate::node::Node;
use crate::wire::{Frame, WireError};

/// The port people's Tor addresses answer on.
pub const FRIEND_PORT: u16 = 47210;
/// Tor is slower than the home network: wait longer.
pub const TIMEOUT: Duration = Duration::from_secs(60);
const PATTERN: &str = "Noise_XK_25519_ChaChaPoly_BLAKE2s";
const MAX: usize = 65535;

/// A person's key pair, as hex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys {
    pub private: String,
    pub public: String,
}

impl Keys {
    pub fn generate() -> Result<Self, NetError> {
        let params: snow::params::NoiseParams = PATTERN.parse().map_err(|_| NetError::Random)?;
        let pair = snow::Builder::new(params)
            .generate_keypair()
            .map_err(|_| NetError::Random)?;
        Ok(Self {
            private: to_hex(&pair.private),
            public: to_hex(&pair.public),
        })
    }
}

/// What a friend code holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendCode {
    /// The Tor address, without ".onion" (56 letters and digits).
    pub onion: String,
    /// The public key, as hex.
    pub key: String,
    /// The person's id (32 hex digits).
    pub id: String,
}

const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// Base32 (the letters Tor addresses use).
fn b32_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for &b in bytes {
        buf = (buf << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(ALPHABET[((buf >> bits) & 31) as usize]));
        }
    }
    if bits > 0 {
        out.push(char::from(ALPHABET[((buf << (5 - bits)) & 31) as usize]));
    }
    out
}

fn b32_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for c in text.bytes() {
        let v = ALPHABET.iter().position(|&a| a == c)?;
        buf = (buf << 5) | u32::try_from(v).ok()?;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
        buf &= 0xff;
    }
    Some(out)
}

/// The Tor address's 35 bytes (key, checksum, version).
const ONION_BYTES: usize = 35;
const BYTES: usize = ONION_BYTES + 32 + 16 + 2;

fn check(bytes: &[u8]) -> [u8; 2] {
    let d = Sha256::digest([b"amana-friend-code:".as_slice(), bytes].concat());
    [d[0], d[1]]
}

impl FriendCode {
    /// The code as text: 136 letters and digits.
    pub fn encode(&self) -> Option<String> {
        let onion = b32_decode(&self.onion)?;
        if onion.len() != ONION_BYTES {
            return None;
        }
        let mut bytes = onion;
        bytes.extend(from_hex::<32>(&self.key)?);
        bytes.extend(from_hex::<16>(&self.id)?);
        let c = check(&bytes);
        bytes.extend(c);
        Some(b32_encode(&bytes))
    }

    /// Reads a code someone typed or pasted (spaces, dashes and capitals
    /// don't matter). `None` if it isn't a whole, correct code.
    pub fn parse(text: &str) -> Option<Self> {
        let clean: String = text
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let bytes = b32_decode(&clean)?;
        if bytes.len() != BYTES {
            return None;
        }
        let (body, sum) = bytes.split_at(BYTES - 2);
        if check(body) != [sum[0], sum[1]] {
            return None;
        }
        let onion = b32_encode(&body[..ONION_BYTES]);
        Some(Self {
            onion,
            key: to_hex(&body[ONION_BYTES..ONION_BYTES + 32]),
            id: to_hex(&body[ONION_BYTES + 32..]),
        })
    }
}

/// A code in groups of four, easier to read aloud or compare.
pub fn pretty(code: &str) -> String {
    code.as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------- the wire

/// An open, encrypted connection with one person.
pub struct Secure<S> {
    stream: S,
    noise: snow::TransportState,
}

async fn write_raw<S: AsyncWrite + Unpin>(stream: &mut S, data: &[u8]) -> Result<(), WireError> {
    let len = u16::try_from(data.len()).map_err(|_| WireError::TooLong)?;
    stream.write_all(&len.to_be_bytes()).await?;
    stream.write_all(data).await?;
    stream.flush().await?;
    Ok(())
}

async fn read_raw<S: AsyncRead + Unpin>(stream: &mut S) -> Result<Vec<u8>, WireError> {
    let read = async {
        let mut len = [0u8; 2];
        stream.read_exact(&mut len).await?;
        let mut data = vec![0u8; usize::from(u16::from_be_bytes(len))];
        stream.read_exact(&mut data).await?;
        Ok::<_, std::io::Error>(data)
    };
    tokio::time::timeout(TIMEOUT, read)
        .await
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))?
        .map_err(WireError::Io)
}

fn key32(hex: &str) -> Result<[u8; 32], WireError> {
    from_hex::<32>(hex).ok_or(WireError::TooLong)
}

impl<S: AsyncRead + AsyncWrite + Unpin> Secure<S> {
    /// Calls `theirs` (their public key, from their code).
    pub async fn connect(mut stream: S, mine: &Keys, theirs: &[u8; 32]) -> Result<Self, WireError> {
        let private = key32(&mine.private)?;
        let params: snow::params::NoiseParams = PATTERN.parse()?;
        let mut hs = snow::Builder::new(params)
            .local_private_key(&private)
            .remote_public_key(theirs)
            .build_initiator()?;
        let mut buf = vec![0u8; MAX];
        let n = hs.write_message(&[], &mut buf)?;
        write_raw(&mut stream, &buf[..n]).await?;
        let reply = read_raw(&mut stream).await?;
        hs.read_message(&reply, &mut buf)?;
        let n = hs.write_message(&[], &mut buf)?;
        write_raw(&mut stream, &buf[..n]).await?;
        Ok(Self {
            stream,
            noise: hs.into_transport_mode()?,
        })
    }

    /// Answers a call; also returns the caller's public key.
    pub async fn accept(mut stream: S, mine: &Keys) -> Result<(Self, [u8; 32]), WireError> {
        let private = key32(&mine.private)?;
        let params: snow::params::NoiseParams = PATTERN.parse()?;
        let mut hs = snow::Builder::new(params)
            .local_private_key(&private)
            .build_responder()?;
        let mut buf = vec![0u8; MAX];
        let first = read_raw(&mut stream).await?;
        hs.read_message(&first, &mut buf)?;
        let n = hs.write_message(&[], &mut buf)?;
        write_raw(&mut stream, &buf[..n]).await?;
        let third = read_raw(&mut stream).await?;
        hs.read_message(&third, &mut buf)?;
        let mut caller = [0u8; 32];
        let remote = hs.get_remote_static().ok_or(WireError::TooLong)?;
        if remote.len() != 32 {
            return Err(WireError::TooLong);
        }
        caller.copy_from_slice(remote);
        Ok((
            Self {
                stream,
                noise: hs.into_transport_mode()?,
            },
            caller,
        ))
    }

    pub async fn send(&mut self, frame: &Frame) -> Result<(), WireError> {
        let plain = serde_json::to_vec(frame)?;
        if plain.len() + 16 > MAX {
            return Err(WireError::TooLong);
        }
        let mut buf = vec![0u8; plain.len() + 16];
        let n = self.noise.write_message(&plain, &mut buf)?;
        write_raw(&mut self.stream, &buf[..n]).await
    }

    pub async fn recv(&mut self) -> Result<Frame, WireError> {
        let data = read_raw(&mut self.stream).await?;
        let mut buf = vec![0u8; data.len()];
        let n = self.noise.read_message(&data, &mut buf)?;
        Ok(serde_json::from_slice(&buf[..n])?)
    }
}

// ---------------------------------------------------------------- exchanges

fn lock(node: &Mutex<Node>) -> Result<std::sync::MutexGuard<'_, Node>, NetError> {
    node.lock().map_err(|_| NetError::Damaged)
}

/// Person `uid` on this computer calls `to` (their code) over `stream`:
/// both say who they are, then everything waiting for `to` is delivered
/// and confirmed. Returns whether anything changed here.
pub async fn call<S: AsyncRead + AsyncWrite + Unpin>(
    node: &Mutex<Node>,
    uid: u32,
    to: &FriendCode,
    stream: S,
) -> Result<bool, NetError> {
    let (keys, hello) = lock(node)?.friend_hello(uid).ok_or(NetError::Damaged)?;
    let theirs = from_hex::<32>(&to.key).ok_or(NetError::Damaged)?;
    let mut s = Secure::connect(stream, &keys, &theirs).await?;
    s.send(&hello).await?;
    let reply = s.recv().await?;
    let id = lock(node)?.friend_met(uid, &reply, &theirs)?;
    if id != to.id {
        return Err(NetError::Damaged);
    }
    let waiting = lock(node)?.friend_waiting(uid, &id);
    let changed = !waiting.is_empty();
    for frame in waiting {
        s.send(&frame).await?;
        let answer = s.recv().await?;
        lock(node)?.friend_take(uid, &id, answer);
    }
    s.send(&Frame::Bye).await?;
    let _ = lock(node)?.save();
    Ok(changed)
}

/// Person `uid`'s Tor address was called: the same, the other way round.
pub async fn answer<S: AsyncRead + AsyncWrite + Unpin>(
    node: &Mutex<Node>,
    uid: u32,
    stream: S,
) -> Result<bool, NetError> {
    let (keys, hello) = lock(node)?.friend_hello(uid).ok_or(NetError::Damaged)?;
    let (mut s, caller) = Secure::accept(stream, &keys).await?;
    let theirs = s.recv().await?;
    let id = lock(node)?.friend_met(uid, &theirs, &caller)?;
    s.send(&hello).await?;
    let mut changed = false;
    loop {
        match s.recv().await? {
            Frame::Bye => break,
            frame => {
                let reply = lock(node)?.friend_take(uid, &id, frame);
                if let Some(r) = reply {
                    s.send(&r).await?;
                }
                changed = true;
            }
        }
    }
    let _ = lock(node)?.save();
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn sample(id: &str) -> FriendCode {
        // A real-looking Tor address: 35 bytes in base32.
        let onion = b32_encode(&[7u8; ONION_BYTES]);
        FriendCode {
            onion,
            key: to_hex(&[9u8; 32]),
            id: id.to_string(),
        }
    }

    #[test]
    fn base32_round_trip() {
        for len in 0..40 {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let text = b32_encode(&bytes);
            let back = b32_decode(&text).unwrap_or_default();
            assert_eq!(&back[..bytes.len()], bytes.as_slice());
        }
        assert_eq!(b32_encode(b"hi"), "nbuq");
    }

    #[test]
    fn codes_survive_typing() {
        let c = sample("00112233445566778899aabbccddeeff");
        let text = c.encode().unwrap_or_default();
        assert_eq!(text.len(), 136);
        assert_eq!(FriendCode::parse(&text), Some(c.clone()));
        // Spaces, groups and capitals are fine.
        assert_eq!(FriendCode::parse(&pretty(&text).to_uppercase()), Some(c));
        // A typo is caught.
        let mut typo = text.clone().into_bytes();
        typo[20] = if typo[20] == b'a' { b'b' } else { b'a' };
        assert_eq!(FriendCode::parse(&String::from_utf8_lossy(&typo)), None);
        assert_eq!(FriendCode::parse(&text[..100]), None);
        assert_eq!(FriendCode::parse("hello"), None);
    }

    #[tokio::test]
    async fn only_the_right_key_gets_through() -> Result<(), WireError> {
        let (ada, ben) = (
            Keys::generate().map_err(|_| WireError::TooLong)?,
            Keys::generate().map_err(|_| WireError::TooLong)?,
        );
        let ben_pub = key32(&ben.public)?;
        let (a, b) = tokio::io::duplex(4096);
        let ben2 = ben.clone();
        let server = tokio::spawn(async move {
            let (mut s, caller) = Secure::accept(b, &ben2).await?;
            let f = s.recv().await?;
            Ok::<_, WireError>((caller, f))
        });
        let mut c = Secure::connect(a, &ada, &ben_pub).await?;
        c.send(&Frame::Bye).await?;
        let (caller, f) = server.await.map_err(|_| WireError::TooLong)??;
        assert_eq!(to_hex(&caller), ada.public);
        assert_eq!(f, Frame::Bye);

        // Calling with the wrong key for Ben fails.
        let other = Keys::generate().map_err(|_| WireError::TooLong)?;
        let (a, b) = tokio::io::duplex(4096);
        let server = tokio::spawn(async move { Secure::accept(b, &ben).await.map(|_| ()) });
        let wrong = Secure::connect(a, &ada, &key32(&other.public)?).await;
        let served = server.await.map_err(|_| WireError::TooLong)?;
        assert!(wrong.is_err() || served.is_err());
        Ok(())
    }

    // ---------------------------------------------------------- whole chats

    use crate::book::{Answer, ContactState, Conversation};
    use std::path::PathBuf;

    fn computer(name: &str, who: &str, onion_byte: u8) -> Result<(Mutex<Node>, String), NetError> {
        let dir: PathBuf =
            std::env::temp_dir().join(format!("friend-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut n = Node::load(&dir, name);
        n.person(1000, who)?;
        n.set_onion(1000, &b32_encode(&[onion_byte; ONION_BYTES]));
        let code = n
            .books
            .get(&1000)
            .and_then(|b| b.my_code())
            .ok_or(NetError::Damaged)?;
        Ok((Mutex::new(n), code))
    }

    /// `from` calls `to` over a local pipe (standing in for Tor).
    async fn talk(from: &Mutex<Node>, to: &Mutex<Node>) -> Result<(), NetError> {
        let calls = lock(from)?.friends_to_call();
        for (uid, code) in calls {
            let mine = lock(to)?.books.get(&1000).map(|b| b.me.clone());
            if mine.as_deref() != Some(code.id.as_str()) {
                continue;
            }
            let (a, b) = tokio::io::duplex(1 << 16);
            let (called, answered) = tokio::join!(call(from, uid, &code, a), answer(to, 1000, b));
            called?;
            answered?;
        }
        Ok(())
    }

    fn book<T>(
        n: &Mutex<Node>,
        f: impl FnOnce(&mut crate::book::Book) -> T,
    ) -> Result<T, NetError> {
        let mut g = lock(n)?;
        let b = g.books.get_mut(&1000).ok_or(NetError::Damaged)?;
        Ok(f(b))
    }

    #[tokio::test]
    async fn friends_anywhere_add_each_other_and_chat() -> Result<(), NetError> {
        let (a, ada_code) = computer("ada", "Ada", 1)?;
        let (b, ben_code) = computer("ben", "Ben", 2)?;
        let (c, cat_code) = computer("cat", "Cat", 3)?;
        let ada = FriendCode::parse(&ada_code).ok_or(NetError::Damaged)?.id;
        let ben = FriendCode::parse(&ben_code).ok_or(NetError::Damaged)?.id;
        let cat = FriendCode::parse(&cat_code).ok_or(NetError::Damaged)?.id;

        // Ada types Ben's code: a request, shown as "Someone" until Ben's
        // computer answers with his name.
        assert_eq!(
            book(&a, |x| x.add_friend(&pretty(&ben_code)))?,
            Ok(ben.clone())
        );
        assert_eq!(book(&a, |x| x.name_of(&ben))?, "Someone");
        assert_eq!(
            book(&a, |x| x.add_friend("not a code"))?,
            Err(crate::book::Problem::BadCode)
        );
        talk(&a, &b).await?;
        assert_eq!(book(&a, |x| x.name_of(&ben))?, "Ben");
        assert_eq!(book(&b, |x| x.state(&ada))?, Some(ContactState::Incoming));
        // Ben says yes; his computer learned how to reach Ada from her call.
        book(&b, |x| x.answer(&ada, Answer::Add))?.ok();
        talk(&b, &a).await?;
        assert_eq!(book(&a, |x| x.state(&ben))?, Some(ContactState::Accepted));
        book(&a, |x| {
            x.send(&Conversation::Direct(ben.clone()), "m1", 1, "Hi Ben 👋")
                .map(|_| ())
        })?
        .ok();
        talk(&a, &b).await?;
        let got = book(&b, |x| {
            x.conversation(&Conversation::Direct(ada.clone())).len()
        })?;
        assert_eq!(got, 1);
        assert!(book(&a, |x| x.outbox.is_empty())?);

        // Cat is Ada's friend, not Ben's. Ada's room brings them together.
        book(&c, |x| x.add_friend(&ada_code))?.ok();
        talk(&c, &a).await?;
        book(&a, |x| x.answer(&cat, Answer::Add))?.ok();
        talk(&a, &c).await?;
        book(&a, |x| {
            x.create_room("r1", "Trip", std::slice::from_ref(&ben))
        })?
        .ok();
        talk(&a, &b).await?;
        book(&b, |x| x.accept_invitation("r1"))?.ok();
        talk(&b, &a).await?;
        book(&a, |x| x.invite("r1", &cat))?.ok();
        talk(&a, &c).await?;
        // The invitation told Cat how to reach Ben.
        assert!(book(&c, |x| x.reach(&ben).is_some())?);
        book(&c, |x| x.accept_invitation("r1"))?.ok();
        talk(&c, &a).await?;
        talk(&c, &b).await?;
        assert_eq!(
            book(&b, |x| x.room("r1").map(|r| r.members.len()))?,
            Some(3)
        );
        book(&c, |x| {
            x.send(&Conversation::Room("r1".into()), "m2", 2, "Count me in")
                .map(|_| ())
        })?
        .ok();
        talk(&c, &a).await?;
        talk(&c, &b).await?;
        let room = Conversation::Room("r1".into());
        assert_eq!(book(&b, |x| x.conversation(&room).len())?, 1);
        assert_eq!(book(&a, |x| x.conversation(&room).len())?, 1);
        // Ben can answer Cat too: he learned her address from her call.
        book(&b, |x| x.send(&room, "m3", 3, "Great").map(|_| ()))?.ok();
        talk(&b, &c).await?;
        assert_eq!(book(&c, |x| x.conversation(&room).len())?, 2);
        Ok(())
    }

    #[tokio::test]
    async fn nobody_can_pretend_to_be_someone_else() -> Result<(), NetError> {
        let (a, _) = computer("ada2", "Ada", 4)?;
        let (b, ben_code) = computer("ben2", "Ben", 5)?;
        book(&a, |x| x.add_friend(&ben_code))?.ok();
        talk(&a, &b).await?;
        // Mallory makes a code with Ben's id but her own key.
        let (m, _) = computer("mal", "Mallory", 6)?;
        let ben = FriendCode::parse(&ben_code).ok_or(NetError::Damaged)?;
        let keys = Keys::generate()?;
        let fake = FriendCode {
            key: keys.public.clone(),
            ..ben.clone()
        };
        let fake_code = fake.encode().ok_or(NetError::Damaged)?;
        assert_eq!(
            book(&a, |x| x.add_friend(&fake_code))?,
            Err(crate::book::Problem::CodeChanged)
        );
        // Calling Ada claiming to be Ben, with Mallory's own key: refused.
        {
            let mut g = lock(&m)?;
            let mb = g.books.get_mut(&1000).ok_or(NetError::Damaged)?;
            mb.me = ben.id.clone();
            mb.keys = Some(keys);
        }
        let ada_code = book(&a, |x| x.my_code())?.ok_or(NetError::Damaged)?;
        let ada = FriendCode::parse(&ada_code).ok_or(NetError::Damaged)?;
        let (x, y) = tokio::io::duplex(1 << 16);
        let (called, answered) = tokio::join!(call(&m, 1000, &ada, x), answer(&a, 1000, y));
        assert!(called.is_err() || answered.is_err());
        assert!(answered.is_err());
        Ok(())
    }
}
