//! Saving a setting, and running a helper program.

use super::*;
use meridian_config::words::{t};

impl App {
    pub(super) fn reload_layers(&mut self) {
        let (purpose, _) =
            meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
        self.purpose = purpose;
        self.layers = Layers::load(&SettingsDirs::installed(true), purpose);
        self.speed = self.number("touchpad", "pointer_speed") as f32;
    }

    pub(super) fn organization(&self) -> bool {
        self.purpose.is_organization()
    }

    pub(super) fn value(&self, section: &str, key: &str) -> Option<toml::Value> {
        self.layers.get(section, key).map(|e| e.value)
    }

    pub(super) fn flag(&self, section: &str, key: &str) -> bool {
        self.value(section, key)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    pub(super) fn number(&self, section: &str, key: &str) -> i64 {
        self.value(section, key)
            .and_then(|v| v.as_integer())
            .unwrap_or(0)
    }

    pub(super) fn text(&self, section: &str, key: &str) -> String {
        match self.value(section, key) {
            Some(toml::Value::String(s)) => s,
            Some(other) => other.to_string(),
            None => String::new(),
        }
    }

    /// IT fixed this setting: shown as "Managed" (organization computers
    /// only; personal computers never lock anything).
    pub(super) fn managed(&self, section: &str, key: &str) -> bool {
        self.organization() && self.layers.get(section, key).is_some_and(|e| e.locked)
    }

    /// IT's maximum for this setting, if any.
    pub(super) fn limit(&self, section: &str, key: &str) -> Option<i64> {
        if !self.organization() {
            return None;
        }
        self.layers.get(section, key).and_then(|e| e.limit)
    }
}

pub(super) fn save(section: &'static str, key: &'static str, toml: String) -> Task<Message> {
    Task::perform(
        async move {
            call(
                false,
                (SETTINGS_NAME, SETTINGS_PATH, SETTINGS_IFACE),
                t("Set"),
                (section, key, toml.as_str()),
            )
            .await
            .map(|_| ())
        },
        Message::Saved,
    )
}

pub(super) fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace(['\\', '"'], ""))
}

pub(super) fn spawn(program: &str, args: &[&str]) {
    if let Err(e) = std::process::Command::new(program).args(args).spawn() {
        tracing::warn!("{program}: {e}");
    }
}

/// Runs a command, then reloads the page.
pub(super) fn command(program: &'static str, args: Vec<String>, good: &'static str) -> Task<Message> {
    Task::perform(
        async move {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            settings_sys::run(program, &args).await.map(|_| ())
        },
        move |r| Message::Done(r, good),
    )
}
