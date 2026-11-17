//! `image/image.toml`: live-image settings that are not branding.

use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageSettings {
    pub debian_release: String,
    pub live: LiveSettings,
    pub boot: BootSettings,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiveSettings {
    pub user: String,
    pub full_name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootSettings {
    pub timeout_seconds: u32,
}

impl ImageSettings {
    pub fn load(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let settings: Self =
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        let simple = |text: &str| {
            !text.is_empty()
                && text
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        };
        if !simple(&settings.live.user) || !simple(&settings.debian_release) {
            bail!("live.user and debian_release must be lowercase letters and digits only");
        }
        if settings
            .live
            .full_name
            .chars()
            .any(|c| !c.is_alphanumeric())
        {
            bail!("live.full_name must be a single word of letters (it goes on the boot line)");
        }
        Ok(settings)
    }
}
