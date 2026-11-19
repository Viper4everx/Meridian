//! `meridian-daemon user`: settings for the signed-in person.
//!
//! Runs as the person, on the session bus. Every change goes through
//! `meridian_config::settings`, which applies the IT locks, and is then
//! recorded in the audit log (on organization computers).

use std::path::PathBuf;

use meridian_audit::{AuditClient, Event};
use meridian_config::settings::{remove_user_value, save_user_value, Layers, SettingsDirs};
use meridian_config::{read_purpose, Purpose};
use tracing::{info, warn};
use zbus::object_server::SignalEmitter;

/// The D-Bus object.
#[derive(Debug, Clone)]
pub struct Settings {
    dirs: SettingsDirs,
    purpose_file: PathBuf,
}

fn failed(e: impl std::fmt::Display) -> zbus::fdo::Error {
    zbus::fdo::Error::Failed(e.to_string())
}

/// Reads a value written in TOML, like `true`, `5` or `"dark"`.
pub fn parse_value(text: &str) -> Result<toml::Value, String> {
    let table: toml::Table = format!("value = {text}")
        .parse()
        .map_err(|e: toml::de::Error| e.message().to_string())?;
    table
        .get("value")
        .cloned()
        .ok_or_else(|| "no value".to_string())
}

/// A value as TOML text, for sending over D-Bus and for the audit log.
pub fn value_text(value: &toml::Value) -> String {
    value.to_string()
}

impl Settings {
    pub fn installed() -> anyhow::Result<Self> {
        let dirs = SettingsDirs::installed(true);
        anyhow::ensure!(dirs.user.is_some(), "no home folder: HOME is not set");
        Ok(Self {
            dirs,
            purpose_file: PathBuf::from(meridian_config::PURPOSE_FILE),
        })
    }

    /// The files are small: read them fresh for every request, so changes
    /// IT makes to policy files are seen at once.
    fn layers(&self) -> (Layers, Purpose) {
        let (purpose, _) = read_purpose(&self.purpose_file);
        let layers = Layers::load(&self.dirs, purpose);
        for problem in &layers.problems {
            warn!(path = %problem.path.display(), "settings file: {}", problem.problem);
        }
        (layers, purpose)
    }

    async fn record(&self, purpose: Purpose, event: Event) {
        if !purpose.is_organization() {
            return;
        }
        let result = match AuditClient::connect().await {
            Ok(client) => client.record(&event).await,
            Err(err) => Err(err),
        };
        if let Err(err) = result {
            warn!("could not record the change: {err}");
        }
    }
}

#[derive(serde::Serialize)]
struct Entry {
    section: String,
    key: String,
    value: String,
    source: &'static str,
    locked: bool,
    limit: Option<i64>,
}

#[zbus::interface(name = "org.meridian.Settings1")]
impl Settings {
    /// (value as TOML text, "default"/"policy"/"user", locked, limit or -1)
    async fn get(
        &self,
        section: String,
        key: String,
    ) -> zbus::fdo::Result<(String, String, bool, i64)> {
        let (layers, _) = self.layers();
        let effective = layers.get(&section, &key).ok_or_else(|| {
            zbus::fdo::Error::InvalidArgs(format!("there is no setting \"{key}\" in \"{section}\""))
        })?;
        Ok((
            value_text(&effective.value),
            effective.source.as_str().to_string(),
            effective.locked,
            effective.limit.unwrap_or(-1),
        ))
    }

    /// Every setting, as JSON.
    async fn list(&self) -> zbus::fdo::Result<String> {
        let (layers, _) = self.layers();
        let entries: Vec<Entry> = layers
            .keys()
            .filter_map(|(section, key)| {
                let effective = layers.get(section, key)?;
                Some(Entry {
                    section: section.to_string(),
                    key: key.to_string(),
                    value: value_text(&effective.value),
                    source: effective.source.as_str(),
                    locked: effective.locked,
                    limit: effective.limit,
                })
            })
            .collect();
        serde_json::to_string(&entries).map_err(failed)
    }

    /// Saves the person's choice, or refuses with the reason.
    async fn set(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        section: String,
        key: String,
        value: String,
    ) -> zbus::fdo::Result<()> {
        let value = parse_value(&value).map_err(zbus::fdo::Error::InvalidArgs)?;
        let (layers, purpose) = self.layers();
        layers
            .check_change(&section, &key, &value)
            .map_err(|e| zbus::fdo::Error::AccessDenied(e.to_string()))?;
        let before = layers
            .get(&section, &key)
            .map(|e| value_text(&e.value))
            .unwrap_or_default();
        let dir = self
            .dirs
            .user
            .clone()
            .ok_or_else(|| failed("no settings folder"))?;
        save_user_value(&dir, &section, &key, value.clone()).map_err(failed)?;
        let after = value_text(&value);
        info!(%section, %key, "setting changed");
        if before != after {
            self.record(
                purpose,
                Event::SettingChanged {
                    section: section.clone(),
                    key: key.clone(),
                    from: before,
                    to: after,
                },
            )
            .await;
        }
        Self::changed(&emitter, &section, &key).await?;
        Ok(())
    }

    /// Forgets the person's choice, so the default (or IT's value) applies.
    async fn reset(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        section: String,
        key: String,
    ) -> zbus::fdo::Result<()> {
        let (layers, purpose) = self.layers();
        if meridian_config::settings::SYSTEM_ONLY_SECTIONS.contains(&section.as_str()) {
            return Err(zbus::fdo::Error::AccessDenied(format!(
                "\"{section}\" settings belong to the system and cannot be changed here"
            )));
        }
        let before = layers
            .get(&section, &key)
            .map(|e| value_text(&e.value))
            .unwrap_or_default();
        let dir = self
            .dirs
            .user
            .clone()
            .ok_or_else(|| failed("no settings folder"))?;
        remove_user_value(&dir, &section, &key).map_err(failed)?;
        let (layers, _) = self.layers();
        let after = layers
            .get(&section, &key)
            .map(|e| value_text(&e.value))
            .unwrap_or_default();
        if before != after {
            self.record(
                purpose,
                Event::SettingChanged {
                    section: section.clone(),
                    key: key.clone(),
                    from: before,
                    to: after,
                },
            )
            .await;
        }
        Self::changed(&emitter, &section, &key).await?;
        Ok(())
    }

    /// Sent after a setting changed, so open apps can update.
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>, section: &str, key: &str) -> zbus::Result<()>;
}

/// Runs the settings service until the session ends.
pub async fn run() -> anyhow::Result<()> {
    let settings = Settings::installed()?;
    let connection = zbus::connection::Builder::session()?
        .name(meridian_audit::client::SETTINGS_BUS_NAME)?
        .serve_at(meridian_audit::client::SETTINGS_PATH, settings)?
        .build()
        .await?;
    info!("settings service ready");
    // Notifications live in the same service (blueprint, meridian-daemon).
    crate::notify_bus::serve(&connection).await?;
    crate::wait_for_stop().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_as_toml() {
        assert_eq!(parse_value("true"), Ok(toml::Value::Boolean(true)));
        assert_eq!(parse_value("5"), Ok(toml::Value::Integer(5)));
        assert_eq!(
            parse_value("\"dark\""),
            Ok(toml::Value::String("dark".into()))
        );
        assert!(parse_value("dark").is_err());
        assert_eq!(value_text(&toml::Value::String("dark".into())), "\"dark\"");
    }
}
