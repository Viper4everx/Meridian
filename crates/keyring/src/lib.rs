//! Meridian's password keyring (D72, your answer: Meridian's own, in Rust).
//!
//! Apps keep logins in a "keyring", a locked safe reached through the
//! standard Secret Service interface. Meridian uses **oo7**, a keyring
//! written in Rust (no GNOME parts):
//!
//! - `oo7-daemon`: the keyring, started for each person's session; files in
//!   `~/.local/share/keyrings/v1/`, encrypted with the person's password.
//! - `pam_oo7.so`: the sign-in module. At sign-in it hands the password to
//!   the keyring, so it unlocks by itself; when the password is changed, the
//!   keyring's password follows.
//!
//! - `meridian-keyring-prompter` (this package): the password window
//!   service, for when the keyring is locked and an app needs it (see
//!   [`exchange`] and the program's own notes).
//!
//! This package also pins oo7's versions.

pub mod exchange;
