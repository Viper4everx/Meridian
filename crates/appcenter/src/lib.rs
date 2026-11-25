//! App Center's catalogue (Milestone 15, decision D46): Flathub apps only.
//!
//! - [`catalogue`]: Flathub's public website API (popular, trending, new,
//!   categories, search, one app's details and sizes).
//! - [`text`]: Flathub's descriptions (a little HTML) as plain paragraphs.
//! - [`permissions`]: what an app can reach, in plain words.
//! - [`flatpak`]: what is installed and what has updates, from the
//!   `flatpak` program's lists; and the app ID check every install uses.

pub mod catalogue;
pub mod flatpak;
pub mod permissions;
pub mod text;

/// The one app source App Center uses.
pub const REMOTE: &str = "flathub";
