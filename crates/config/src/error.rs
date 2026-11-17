//! The one error type for this crate.
//!
//! Rust concept: functions that can fail return `Result<T, E>`: either
//! `Ok(value)` or `Err(error)`. Here `E` is always [`ConfigError`]. The
//! `thiserror` crate writes the boring parts for us: each `#[error("...")]`
//! line is the message a person sees.

use std::path::PathBuf;

/// Everything that can go wrong while reading a configuration file.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The file could not be opened or read.
    #[error("could not read {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },

    /// The file is not valid TOML, or a field is missing or has the wrong type.
    #[error("{path} is not valid: {source}")]
    Parse {
        path: PathBuf,
        source: Box<toml::de::Error>,
    },

    /// A color was not written as `#RRGGBB`.
    #[error("\"{0}\" is not a color; write it like #8F86FF")]
    BadColor(String),

    /// The distro name is empty or has characters that would break a boot menu.
    #[error("the distro name \"{0}\" is not usable: {1}")]
    BadName(String, &'static str),

    /// The slug has characters that are not safe in file names.
    #[error(
        "the slug \"{0}\" is not usable: use lowercase letters, digits and hyphens only, \
         starting with a letter, at most 32 characters"
    )]
    BadSlug(String),

    /// The name is reserved for the desktop environment.
    #[error("\"Meridian\" is the desktop's name and must not be used as the distro name")]
    NameIsDesktopName,

    /// Two app tiles have the same color.
    #[error("app tiles \"{0}\" and \"{1}\" share the color {2}; every tile must be unique")]
    DuplicateTileColor(String, String, Color),

    /// A text color is too faint against a background.
    #[error("{text} on {background} has contrast {ratio:.2}:1, below the required 4.5:1")]
    LowContrast {
        text: &'static str,
        background: &'static str,
        ratio: f64,
    },

    /// An opacity is outside 0.0 to 1.0.
    #[error("{0} must be between 0.0 and 1.0")]
    BadOpacity(&'static str),
}

use crate::Color;
