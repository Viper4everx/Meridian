//! `meridian-config`: reads the project's two foundation files.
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

mod branding;
mod color;
mod error;
mod tokens;

pub use branding::Branding;
pub use color::Color;
pub use error::ConfigError;
pub use tokens::{
    FileIcon, FolderIcon, MenuStyle, Palette, Tokens, TopBar, Wallpaper, WindowStyle,
};
