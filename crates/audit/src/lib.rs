//! `meridian-audit`: the rules of the audit log.
//!
//! * [`Event`]: the fixed list of things that can be recorded. Each kind only
//!   has room for what may be recorded: never message text, clipboard
//!   contents or passwords.
//! * [`Record`]: one recorded event, chained to the one before by a hash.
//! * [`verify`]: checking the chain.
//! * [`Store`]: the log files on disk.
//! * [`client`]: how other programs send events.
//!
//! Only organization computers record anything (decision D15). See
//! `docs/architecture/milestone-3.md` for the full design.

pub mod client;
mod event;
mod record;
pub mod store;
pub mod syslog;
pub mod table;
pub mod time;
pub mod verify;

pub use client::{AuditClient, ClientError};
pub use event::{Category, Event, EventError, WindowMove, HIDDEN, MAX_FIELD_CHARS};
pub use record::{Record, GENESIS};
pub use store::{Sender, Store, StoreError, AUDIT_DIR};
pub use verify::{check_next, ChainHead, Integrity, Problem};
