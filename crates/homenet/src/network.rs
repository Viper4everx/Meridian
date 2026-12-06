//! The home network itself (Milestone 17, part 2): its name and key,
//! joining with a 6-digit code, and computers finding each other.
//!
//! - **Creating:** the first computer makes a random 32-byte key.
//! - **Joining (D57):** a member shows a 6-digit code and listens on the
//!   pairing port for a few minutes. The new computer types the code. Both
//!   run SPAKE2 (a "password-authenticated key exchange") with the code:
//!   they end up with the same strong key only if they used the same code,
//!   and someone listening learns nothing they could use to guess it. Over
//!   a connection protected by that key, the member sends the network's
//!   name and key.
//! - **Finding each other:** each computer announces itself on the local
//!   network (mDNS, `_amana-chat._tcp`) with the network's short id, so
//!   computers of different home networks don't mix.

use std::net::{TcpListener, TcpStream};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use spake2::{Ed25519Group, Identity, Password, Spake2};

use crate::wire::{Frame, Session, WireError};

/// The port computers talk on.
pub const CHAT_PORT: u16 = 47200;
/// The port a member listens on while showing a code.
pub const PAIRING_PORT: u16 = 47201;
/// How long a code works, in seconds.
pub const CODE_SECONDS: u64 = 300;
/// The mDNS service name.
pub const SERVICE: &str = "_amana-chat._tcp.local.";

/// What a computer knows about its home network (kept on disk).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkInfo {
    pub name: String,
    /// The network key, as hex.
    pub key: String,
    /// This computer's id on the network (random).
    pub computer: String,
}

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("{0}")]
    Wire(#[from] WireError),
    #[error("connection: {0}")]
    Io(#[from] std::io::Error),
    #[error("That code didn't work. Check it and try again.")]
    WrongCode,
    #[error("Couldn't make a random key.")]
    Random,
    #[error("The network's details were damaged.")]
    Damaged,
}

pub fn random_bytes<const N: usize>() -> Result<[u8; N], NetError> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|_| NetError::Random)?;
    Ok(b)
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

/// A random id (for computers, people, rooms and messages).
pub fn random_id() -> Result<String, NetError> {
    Ok(to_hex(&random_bytes::<16>()?))
}

impl NetworkInfo {
    /// A new network, created on this computer.
    pub fn create(name: &str) -> Result<Self, NetError> {
        Ok(Self {
            name: name.trim().to_string(),
            key: to_hex(&random_bytes::<32>()?),
            computer: random_id()?,
        })
    }

    pub fn key_bytes(&self) -> Result<[u8; 32], NetError> {
        from_hex(&self.key).ok_or(NetError::Damaged)
    }

    /// A short public id for the network: the start of a hash of the key
    /// (it gives the key away no more than a fingerprint does).
    pub fn short_id(&self) -> String {
        let digest = Sha256::digest(format!("amana-home-network:{}", self.key).as_bytes());
        to_hex(&digest[..6])
    }
}

/// A 6-digit code (shown with a space in the middle: "482 913").
pub fn new_code() -> Result<String, NetError> {
    let b = random_bytes::<4>()?;
    let n = u32::from_le_bytes(b) % 1_000_000;
    Ok(format!("{n:06}"))
}

/// Digits only, so "482 913" and "482913" are the same code.
pub fn clean_code(code: &str) -> String {
    code.chars().filter(char::is_ascii_digit).collect()
}

/// The strong key both sides get from the code (SPAKE2). Returns the key
/// after exchanging one message over `stream`.
fn agree(stream: &mut TcpStream, code: &str, member: bool) -> Result<[u8; 32], NetError> {
    use std::io::{Read, Write};
    let password = Password::new(clean_code(code).as_bytes());
    let (a, b) = (
        Identity::new(b"amana-joiner"),
        Identity::new(b"amana-member"),
    );
    let (state, outbound) = if member {
        Spake2::<Ed25519Group>::start_b(&password, &a, &b)
    } else {
        Spake2::<Ed25519Group>::start_a(&password, &a, &b)
    };
    stream.write_all(&outbound)?;
    let mut inbound = vec![0u8; outbound.len()];
    stream.read_exact(&mut inbound)?;
    let key = state.finish(&inbound).map_err(|_| NetError::WrongCode)?;
    let mut out = [0u8; 32];
    out.copy_from_slice(&Sha256::digest(&key));
    Ok(out)
}

/// A member gives the network to one computer that knows `code`. Waits for
/// one attempt on `listener`.
pub fn give(listener: &TcpListener, code: &str, info: &NetworkInfo) -> Result<(), NetError> {
    let (mut stream, _) = listener.accept()?;
    stream.set_read_timeout(Some(crate::wire::TIMEOUT))?;
    let key = agree(&mut stream, code, true)?;
    // A wrong code gives a different key: the encrypted connection fails.
    let mut s = Session::accept(stream, &key).map_err(|_| NetError::WrongCode)?;
    s.send(&Frame::Network {
        name: info.name.clone(),
        key: info.key.clone(),
    })?;
    Ok(())
}

/// A new computer joins with `code`, from the member at `stream`.
pub fn join(mut stream: TcpStream, code: &str) -> Result<NetworkInfo, NetError> {
    stream.set_read_timeout(Some(crate::wire::TIMEOUT))?;
    let key = agree(&mut stream, code, false)?;
    let mut s = Session::connect(stream, &key).map_err(|_| NetError::WrongCode)?;
    match s.recv().map_err(|_| NetError::WrongCode)? {
        Frame::Network { name, key } => {
            from_hex::<32>(&key).ok_or(NetError::Damaged)?;
            Ok(NetworkInfo {
                name,
                key,
                computer: random_id()?,
            })
        }
        _ => Err(NetError::Damaged),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_keys() -> Result<(), NetError> {
        let code = new_code()?;
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
        assert_eq!(clean_code("482 913"), "482913");
        let net = NetworkInfo::create(" Smith Home ")?;
        assert_eq!(net.name, "Smith Home");
        assert_eq!(net.key_bytes()?.len(), 32);
        assert_eq!(net.short_id().len(), 12);
        assert_eq!(from_hex::<2>("0aff"), Some([10, 255]));
        assert_eq!(from_hex::<2>("0afg"), None);
        Ok(())
    }

    #[test]
    fn joining_with_the_right_code() -> Result<(), NetError> {
        let net = NetworkInfo::create("Smith Home")?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let shared = net.clone();
        let member = std::thread::spawn(move || give(&listener, "482913", &shared));
        let joined = join(TcpStream::connect(addr)?, "482 913")?;
        assert!(member.join().map_err(|_| NetError::Damaged)?.is_ok());
        assert_eq!(joined.name, "Smith Home");
        assert_eq!(joined.key, net.key);
        assert_ne!(joined.computer, net.computer);
        Ok(())
    }

    #[test]
    fn a_wrong_code_gets_nothing() -> Result<(), NetError> {
        let net = NetworkInfo::create("Smith Home")?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let member = std::thread::spawn(move || give(&listener, "482913", &net));
        let joined = join(TcpStream::connect(addr)?, "111111");
        assert!(joined.is_err());
        assert!(member.join().map_err(|_| NetError::Damaged)?.is_err());
        Ok(())
    }
}
