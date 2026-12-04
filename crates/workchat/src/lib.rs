//! Work chat (Milestone 18, decision D58): Messages and Contacts on
//! organization computers, through the organization's own Matrix server.
//!
//! The rules are the same as home chat (D57), mapped onto Matrix
//! (docs/architecture/milestone-18.md):
//! - a contact request is an invitation to a private two-person chat;
//!   Add joins it, Reject leaves it, Block also puts the person on
//!   Matrix's "ignore" list (nothing from them arrives);
//! - rooms are invite-only: nobody is in one until they accept;
//! - everything is end-to-end encrypted (the server can't read it);
//! - the server keeps messages while a computer is off.
//!
//! To the screens, work chat looks exactly like home chat: a
//! [`meridian_homenet::Book`] (contacts, rooms, invitations, messages), so
//! Messages and Contacts work the same for both.

pub mod client;
pub mod org;

pub use client::{KeyBackup, WorkChat, WorkError};
pub use org::Role;
