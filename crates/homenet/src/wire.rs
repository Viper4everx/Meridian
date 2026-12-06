//! Encrypted connections between computers (Milestone 17, part 2).
//!
//! Every connection uses the Noise protocol (`snow`) with a shared secret
//! ("pre-shared key"): the home network's key for normal traffic, or the
//! key agreed from the 6-digit code while joining. A computer without the
//! key can't connect, read or change anything.
//!
//! On the wire, each Noise message is sent with its length first (2 bytes).
//! Inside are [`Frame`]s as JSON.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::book::Event;

/// Noise pattern: no long-term keys, everything protected by the shared key.
const PATTERN: &str = "Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s";
/// The largest Noise message.
const MAX: usize = 65535;
/// How long to wait for the other computer before giving up.
pub const TIMEOUT: Duration = Duration::from_secs(10);

/// What computers say to each other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Frame {
    /// Who I am and who uses Messages on me: (person id, name).
    Hello {
        computer: String,
        name: String,
        people: Vec<(String, String)>,
        /// Its people's friend codes (D75).
        #[serde(default)]
        codes: Vec<(String, String)>,
    },
    /// Something from one person to another.
    Deliver {
        from: String,
        to: String,
        seq: u64,
        event: Event,
    },
    /// "Got it": `seq` from `from` can leave their outbox.
    Ack {
        from: String,
        seq: u64,
    },
    /// Over Tor (D75): who I am, and my friend code (checked against the
    /// key the connection really used).
    Friend {
        id: String,
        name: String,
        code: String,
    },
    /// While joining: the network's name and key.
    Network {
        name: String,
        key: String,
    },
    Bye,
}

#[derive(Debug, thiserror::Error)]
pub enum WireError {
    #[error("connection: {0}")]
    Io(#[from] std::io::Error),
    #[error("encryption: {0}")]
    Noise(#[from] snow::Error),
    #[error("message: {0}")]
    Json(#[from] serde_json::Error),
    #[error("message too long")]
    TooLong,
}

/// An open, encrypted connection.
pub struct Session {
    stream: TcpStream,
    noise: snow::TransportState,
}

fn builder(psk: &[u8; 32]) -> Result<snow::Builder<'_>, WireError> {
    let params: snow::params::NoiseParams = PATTERN.parse()?;
    Ok(snow::Builder::new(params).psk(0, psk))
}

fn write_raw(stream: &mut TcpStream, data: &[u8]) -> Result<(), WireError> {
    let len = u16::try_from(data.len()).map_err(|_| WireError::TooLong)?;
    stream.write_all(&len.to_be_bytes())?;
    stream.write_all(data)?;
    Ok(())
}

fn read_raw(stream: &mut TcpStream) -> Result<Vec<u8>, WireError> {
    let mut len = [0u8; 2];
    stream.read_exact(&mut len)?;
    let mut data = vec![0u8; usize::from(u16::from_be_bytes(len))];
    stream.read_exact(&mut data)?;
    Ok(data)
}

impl Session {
    /// Opens a connection (the computer that calls).
    pub fn connect(mut stream: TcpStream, psk: &[u8; 32]) -> Result<Self, WireError> {
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let mut hs = builder(psk)?.build_initiator()?;
        let mut buf = vec![0u8; MAX];
        let n = hs.write_message(&[], &mut buf)?;
        write_raw(&mut stream, &buf[..n])?;
        let reply = read_raw(&mut stream)?;
        hs.read_message(&reply, &mut buf)?;
        Ok(Self {
            stream,
            noise: hs.into_transport_mode()?,
        })
    }

    /// Accepts a connection (the computer that was called).
    pub fn accept(mut stream: TcpStream, psk: &[u8; 32]) -> Result<Self, WireError> {
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let mut hs = builder(psk)?.build_responder()?;
        let mut buf = vec![0u8; MAX];
        let first = read_raw(&mut stream)?;
        hs.read_message(&first, &mut buf)?;
        let n = hs.write_message(&[], &mut buf)?;
        write_raw(&mut stream, &buf[..n])?;
        Ok(Self {
            stream,
            noise: hs.into_transport_mode()?,
        })
    }

    pub fn send(&mut self, frame: &Frame) -> Result<(), WireError> {
        let plain = serde_json::to_vec(frame)?;
        // Room for the encryption's 16-byte tag.
        if plain.len() + 16 > MAX {
            return Err(WireError::TooLong);
        }
        let mut buf = vec![0u8; plain.len() + 16];
        let n = self.noise.write_message(&plain, &mut buf)?;
        write_raw(&mut self.stream, &buf[..n])
    }

    pub fn recv(&mut self) -> Result<Frame, WireError> {
        let data = read_raw(&mut self.stream)?;
        let mut buf = vec![0u8; data.len()];
        let n = self.noise.read_message(&data, &mut buf)?;
        Ok(serde_json::from_slice(&buf[..n])?)
    }

    /// The other computer's address.
    pub fn peer(&self) -> Option<std::net::SocketAddr> {
        self.stream.peer_addr().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn talks_with_the_same_key_only() -> Result<(), WireError> {
        let key = [7u8; 32];
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let server = std::thread::spawn(move || -> Result<Frame, WireError> {
            let (stream, _) = listener.accept()?;
            let mut s = Session::accept(stream, &key)?;
            let got = s.recv()?;
            s.send(&Frame::Ack {
                from: "ada".into(),
                seq: 1,
            })?;
            Ok(got)
        });
        let mut c = Session::connect(TcpStream::connect(addr)?, &key)?;
        let hello = Frame::Hello {
            computer: "pc1".into(),
            name: "Kitchen".into(),
            people: vec![],
            codes: vec![],
        };
        c.send(&hello)?;
        assert_eq!(
            c.recv()?,
            Frame::Ack {
                from: "ada".into(),
                seq: 1
            }
        );
        assert_eq!(server.join().map_err(|_| WireError::TooLong)??, hello);

        // A computer with another key can't even connect.
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().map_err(WireError::Io)?;
            Session::accept(stream, &[1u8; 32]).map(|_| ())
        });
        let wrong = Session::connect(TcpStream::connect(addr)?, &[2u8; 32]);
        assert!(wrong.is_err() || server.join().map_or(true, |r| r.is_err()));
        Ok(())
    }
}
