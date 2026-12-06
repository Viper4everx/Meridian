//! Audit records as standard syslog messages (D72, your answer: Syslog over
//! TLS), so any organization's log system can receive them.
//!
//! - Each record is one **RFC 5424** message: facility "log audit" (13),
//!   severity "informational" (6), app name `meridian`, message ID
//!   `audit`, the record's number as the process field, and the record's
//!   own JSON line (with its hash chain) as the message text.
//! - On the wire (**RFC 5425**, syslog over TLS) each message is preceded
//!   by its length in bytes and a space ("octet counting").

/// `<PRI>`: facility 13 (log audit) × 8 + severity 6 (informational).
const PRI: u8 = 13 * 8 + 6;
/// The longest message accepted when reading (RFC 5425 asks for at least
/// 2048 bytes; records are much smaller than this).
pub const MAX_MESSAGE: usize = 256 * 1024;

/// One record as an RFC 5424 message.
pub fn message(record: &crate::Record, hostname: &str) -> String {
    let host = clean(hostname, 255);
    format!(
        "<{PRI}>1 {} {host} meridian {} audit - {}",
        record.time,
        record.seq,
        record.to_line()
    )
}

/// A header field: printable ASCII without spaces, "-" when empty.
fn clean(text: &str, max: usize) -> String {
    let t: String = text
        .chars()
        .filter(|c| c.is_ascii_graphic())
        .take(max)
        .collect();
    if t.is_empty() {
        "-".into()
    } else {
        t
    }
}

/// A message framed for sending: "LENGTH MESSAGE".
pub fn frame(message: &str) -> String {
    format!("{} {message}", message.len())
}

/// The record's JSON line inside a message (after the seven header
/// fields; Meridian's messages have no structured data, "-").
pub fn record_line(message: &str) -> Option<&str> {
    let mut rest = message;
    for _ in 0..6 {
        let (_, after) = rest.split_once(' ')?;
        rest = after;
    }
    // The seventh field: structured data ("-" for Meridian).
    rest.strip_prefix("- ")
}

/// Takes bytes as they arrive and gives back whole messages.
#[derive(Debug, Default)]
pub struct Deframer {
    buffer: Vec<u8>,
}

/// The sender broke the framing (the connection should be closed).
#[derive(Debug, PartialEq, Eq)]
pub struct BadFrame;

impl Deframer {
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<String>, BadFrame> {
        self.buffer.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            let Some(space) = self.buffer.iter().position(|b| *b == b' ') else {
                if self.buffer.len() > 10 {
                    return Err(BadFrame); // No length could be this long.
                }
                return Ok(out);
            };
            let length: usize = std::str::from_utf8(&self.buffer[..space])
                .ok()
                .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|s| s.parse().ok())
                .ok_or(BadFrame)?;
            if length == 0 || length > MAX_MESSAGE {
                return Err(BadFrame);
            }
            let end = space + 1 + length;
            if self.buffer.len() < end {
                return Ok(out);
            }
            let text =
                String::from_utf8(self.buffer[space + 1..end].to_vec()).map_err(|_| BadFrame)?;
            out.push(text);
            self.buffer.drain(..end);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, Record, GENESIS};

    fn record() -> Record {
        Record::new(
            7,
            "2026-12-06T10:00:00Z".into(),
            "amina".into(),
            1000,
            "meridian-comp".into(),
            Event::LogViewed,
            GENESIS.into(),
        )
    }

    #[test]
    fn a_record_is_a_standard_message() {
        let r = record();
        let m = message(&r, "office pc 1");
        assert!(m.starts_with("<110>1 2026-12-06T10:00:00Z officepc1 meridian 7 audit - {"));
        assert_eq!(record_line(&m), Some(r.to_line().as_str()));
        assert_eq!(message(&r, ""), m.replace("officepc1", "-"));
    }

    #[test]
    fn frames_are_read_back_in_pieces() {
        let a = frame("hello");
        let b = frame("wörld two");
        let wire = format!("{a}{b}");
        let mut d = Deframer::default();
        let (first, second) = wire.as_bytes().split_at(4);
        assert_eq!(d.push(first), Ok(vec![]));
        assert_eq!(d.push(second), Ok(vec!["hello".into(), "wörld two".into()]));
        assert_eq!(Deframer::default().push(b"x5 hello"), Err(BadFrame));
        assert_eq!(Deframer::default().push(b"99999999999 "), Err(BadFrame));
        assert_eq!(Deframer::default().push(b"0 "), Err(BadFrame));
    }
}
