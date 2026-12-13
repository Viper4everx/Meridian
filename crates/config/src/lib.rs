//! `meridian-config`: reads the project's foundation files: branding, design
//! tokens, the computer's purpose ([`Purpose`]) and settings ([`settings`]).
//!
//! * [`Branding`] comes from `image/branding.toml`, the single place where the
//!   operating system's name is set.
//! * [`Tokens`] comes from `theme/tokens.toml`, the single place where colors
//!   and sizes are set.
//!
//! Rust concept: this file is the crate's "root". Each `mod` line below pulls
//! in another file from this folder, and each `pub use` re-exports a type so
//! other crates can write `meridian_config::Color` instead of the longer
//! `meridian_config::color::Color`.

pub mod fingerprint;
pub mod appearance;
pub mod clock;
mod branding;
mod color;
pub mod device_rules;
pub mod drives;
mod error;
pub mod login_wallpaper;
pub mod organization;
pub mod protected;
mod purpose;
pub mod settings;
pub mod shortcut_settings;
pub mod words;
mod tokens;

pub use branding::Branding;
pub use color::Color;
pub use error::ConfigError;
pub use purpose::{
    purpose_file_text, read_purpose, write_purpose, BadPurpose, Purpose, PurposeNote, PURPOSE_FILE,
};
pub use tokens::{
    FileIcon, FolderIcon, MenuStyle, Palette, ThemeStyle, Tokens, TopBar, Wallpaper, WindowStyle,
};
