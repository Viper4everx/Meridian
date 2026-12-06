//! Home-network chat (Milestone 17, decisions D57 and D58).
//!
//! This part holds **the rules**, with no networking: one person's
//! [`Book`] — their contacts, requests, blocks, rooms, invitations and
//! messages, and what still has to be delivered to whom. The network
//! (part 2) carries [`Event`]s between people's books.
//!
//! The rules, in plain words (your answers):
//! - You can only message people **in your contacts** (direct messages).
//! - Adding someone sends them a **request**; they choose **Add**,
//!   **Reject** or **Block**. Nobody becomes a contact without saying yes.
//! - You can **block** anyone; from then on nothing they send reaches you.
//! - Anyone can create a **room** and **invite** contacts; people only join
//!   when they **accept** the invitation.
//! - One **Everyone** room holds everybody on the home network.
//! - A message waits on the sender's computer until each recipient's
//!   computer has confirmed it.
//!
//! Rust concept: everything here is plain data plus functions that change
//! it, so it can be tested without any network or screen.

pub mod book;
pub mod discovery;
pub mod friend;
pub mod network;
pub mod node;
pub mod wire;

pub use book::{
    Answer, Book, Contact, ContactState, Conversation, Event, Invitation, Message, Outgoing,
    Problem, Room, EVERYONE,
};
