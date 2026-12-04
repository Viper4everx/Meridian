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
        admin_chooses_look(&section, &key, purpose).await?;
        appearance_allowed(&section, &key, purpose).await?;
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
            self.record(purpose, change_event(&section, &key, before, after))
                .await;
        }
        Self::changed(&emitter, &section, &key).await?;
        if purpose.is_organization() && is_appearance_setting(&section, &key) {
            // An Admin's look is the organization's look (Milestone 19).
            let (layers, _) = self.layers();
            tokio::spawn(crate::workchat::publish_look(shareable_look(&layers)));
        }
        if section == "appearance" {
            if key == "wallpaper" {
                tokio::spawn(publish_login_wallpaper());
            } else {
                tokio::spawn(publish_login_colors());
            }
        }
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
        admin_chooses_look(&section, &key, purpose).await?;
        appearance_allowed(&section, &key, purpose).await?;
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
            self.record(purpose, change_event(&section, &key, before, after))
                .await;
        }
        Self::changed(&emitter, &section, &key).await?;
        if purpose.is_organization() && is_appearance_setting(&section, &key) {
            // An Admin's look is the organization's look (Milestone 19).
            let (layers, _) = self.layers();
            tokio::spawn(crate::workchat::publish_look(shareable_look(&layers)));
        }
        if section == "appearance" {
            if key == "wallpaper" {
                tokio::spawn(publish_login_wallpaper());
            } else {
                tokio::spawn(publish_login_colors());
            }
        }
        Ok(())
    }

    /// Sent after a setting changed, so open apps can update.
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>, section: &str, key: &str) -> zbus::Result<()>;
}

/// Runs the settings service until the session ends.
pub async fn run() -> anyhow::Result<()> {
    let settings = Settings::installed()?;
    // Work chat (Milestone 18): organization computers only.
    let workchat = crate::workchat::WorkChatService::default();
    let connection = zbus::connection::Builder::session()?
        .name(meridian_audit::client::SETTINGS_BUS_NAME)?
        .serve_at(meridian_audit::client::SETTINGS_PATH, settings)?
        .serve_at(crate::workchat::PATH, workchat.clone())?
        .build()
        .await?;
    info!("settings service ready");
    // The sign-in and lock screens show this person's wallpaper.
    tokio::spawn(publish_login_wallpaper());
    tokio::spawn(publish_login_colors());
    // Storage devices plugged in and removed (organization computers).
    tokio::spawn(crate::storage_watch::watch());
    tokio::spawn(crate::workchat::run(workchat, connection.clone()));
    // App Center's quiet update notice (Milestone 15).
    tokio::spawn(crate::app_updates::watch(connection.clone()));
    // Security updates that need a restart: ask, never restart (Milestone 16).
    tokio::spawn(crate::restart_notice::watch(connection.clone()));
    // Encrypted disk without the start-up PIN yet: one reminder (Milestone 16).
    tokio::spawn(crate::pin_notice::watch(connection.clone()));
    // Light/Dark/Auto: Auto changes the look at 7:00 and 19:00.
    tokio::spawn(auto_theme(connection.clone()));
    // Notifications live in the same service (blueprint, meridian-daemon).
    crate::notify_bus::serve(&connection).await?;
    crate::wait_for_stop().await
}

/// With Auto on, tells every program to redraw when day turns to night or
/// back (they read the theme again, which follows the clock).
async fn auto_theme(connection: zbus::Connection) {
    use meridian_config::appearance::{is_daytime, local_minutes};
    let mut was_day = is_daytime(local_minutes());
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        let day = is_daytime(local_minutes());
        if day == was_day {
            continue;
        }
        was_day = day;
        let dirs = SettingsDirs::installed(true);
        let (purpose, _) = read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
        let auto = Layers::load(&dirs, purpose)
            .get("appearance", "mode")
            .is_some_and(|e| e.value.as_str() == Some("auto"));
        if !auto {
            continue;
        }
        info!(day, "auto theme: the look changes");
        let emitter = match SignalEmitter::new(&connection, meridian_audit::client::SETTINGS_PATH) {
            Ok(e) => e,
            Err(e) => {
                warn!("auto theme: {e}");
                continue;
            }
        };
        if let Err(e) = Settings::changed(&emitter, "appearance", "mode").await {
            warn!("auto theme: {e}");
        }
        tokio::spawn(publish_login_colors());
    }
}

/// Sends this person's wallpaper choice to the system service, for the
/// sign-in and lock screens. A picture of their own is scaled to at most
/// 3840×2160 and sent as a JPEG (the system service cannot read home
/// folders). Problems are only logged: the screens then show the grey.
pub async fn publish_login_wallpaper() {
    use meridian_config::appearance::{Appearance, Wallpaper};
    let wallpaper = Appearance::load(true).wallpaper;
    let (choice, picture) = match &wallpaper {
        Wallpaper::Own(path) => {
            let path = path.clone();
            let jpeg = tokio::task::spawn_blocking(move || own_picture_jpeg(&path))
                .await
                .ok()
                .flatten();
            match jpeg {
                Some(bytes) => ("own".to_string(), bytes),
                None => {
                    warn!("own wallpaper could not be read; the sign-in screen shows the default");
                    (
                        meridian_config::appearance::DEFAULT_WALLPAPER.to_string(),
                        Vec::new(),
                    )
                }
            }
        }
        other => (other.setting(), Vec::new()),
    };
    let result = async {
        let conn = zbus::Connection::system().await?;
        conn.call_method(
            Some(meridian_audit::client::BUS_NAME),
            meridian_audit::client::AUDIT_PATH,
            Some(meridian_audit::client::AUDIT_INTERFACE),
            "SetLoginWallpaper",
            &(choice.as_str(), picture),
        )
        .await
    }
    .await;
    if let Err(err) = result {
        warn!("sign-in screen wallpaper not updated: {err}");
    }
}

/// Sends this person's theme colours to the system service, so the
/// sign-in, lock and password screens follow their theme. Problems are only
/// logged: the screens then use the default theme.
pub async fn publish_login_colors() {
    use meridian_config::login_wallpaper::LoginColors;
    let look = meridian_config::appearance::Appearance::load(true);
    let line = LoginColors::from_look(&look.colors).to_line();
    let result = async {
        let conn = zbus::Connection::system().await?;
        conn.call_method(
            Some(meridian_audit::client::BUS_NAME),
            meridian_audit::client::AUDIT_PATH,
            Some(meridian_audit::client::AUDIT_INTERFACE),
            "SetLoginColors",
            &(line.as_str(),),
        )
        .await
    }
    .await;
    if let Err(err) = result {
        warn!("sign-in screen colours not updated: {err}");
    }
}

/// A person's own picture, scaled to fit 3840×2160 (never enlarged), as JPEG.
fn own_picture_jpeg(path: &std::path::Path) -> Option<Vec<u8>> {
    use meridian_config::login_wallpaper::{MAX_PICTURE, MAX_SIDE};
    let (w, h) = image::image_dimensions(path).ok()?;
    if w == 0 || h == 0 || w > 16_384 || h > 16_384 {
        return None;
    }
    let mut picture = image::open(path).ok()?;
    if w > MAX_SIDE || h > MAX_SIDE * 9 / 16 {
        picture = picture.resize(
            MAX_SIDE,
            MAX_SIDE * 9 / 16,
            image::imageops::FilterType::Triangle,
        );
    }
    let rgb = picture.to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88)
        .encode(
            &rgb,
            rgb.width(),
            rgb.height(),
            image::ExtendedColorType::Rgb8,
        )
        .ok()?;
    (out.len() <= MAX_PICTURE).then_some(out)
}

/// The audit event for a change: appearance changes are "Changed the
/// appearance" (blueprint 7.2), everything else a setting change.
pub fn change_event(section: &str, key: &str, from: String, to: String) -> Event {
    if section == "appearance" {
        Event::AppearanceChanged {
            what: key.replace('_', " "),
            from,
            to,
        }
    } else {
        Event::SettingChanged {
            section: section.to_string(),
            key: key.to_string(),
            from,
            to,
        }
    }
}

/// When IT protects Appearance Studio (organization computers), the look
/// may only change while an administrator has unlocked it; when IT hides
/// it, not at all. The system service knows (it asked for the password).
/// Settings that belong to Appearance Studio: the `appearance` section, and
/// the window switcher's colours (moved there in Milestone 14, D42).
pub fn is_appearance_setting(section: &str, key: &str) -> bool {
    section == "appearance"
        || (section == "switcher" && matches!(key, "button_color" | "border_and_icon_color"))
}

/// In an organization only an Admin changes the look (Milestone 19, D60).
/// Before work chat is signed in, or before the organization room exists,
/// the role isn't known and IT's lock (below) decides alone.
async fn admin_chooses_look(section: &str, key: &str, purpose: Purpose) -> zbus::fdo::Result<()> {
    if !is_appearance_setting(section, key) || !purpose.is_organization() {
        return Ok(());
    }
    if crate::workchat::my_role().await == Some(meridian_workchat::Role::User) {
        return Err(zbus::fdo::Error::AccessDenied(
            "Your organization's admin chooses the look.".into(),
        ));
    }
    Ok(())
}

/// A wallpaper every organization computer has: Amana's own (by name) or
/// a picture in the system's folders. The Admin's own photo is only on
/// their computer, so it isn't shared.
fn shareable_wallpaper(value: &toml::Value) -> bool {
    value
        .as_str()
        .is_some_and(|v| !v.starts_with('/') || v.starts_with("/usr/share/"))
}

/// The look this computer's person chose (their own values for Appearance
/// Studio's settings), to share as the organization's look.
pub fn shareable_look(layers: &Layers) -> crate::workchat::Look {
    let mut look = crate::workchat::Look::new();
    for (section, key) in layers.keys() {
        if !is_appearance_setting(section, key) {
            continue;
        }
        let Some(e) = layers.get(section, key) else { continue };
        if e.source != meridian_config::settings::Source::User {
            continue;
        }
        if (section, key) == ("appearance", "wallpaper") && !shareable_wallpaper(&e.value) {
            continue;
        }
        look.insert(
            format!("{section}.{key}"),
            serde_json::Value::String(value_text(&e.value)),
        );
    }
    look
}

/// What applying the organization's look changes on this computer:
/// (section, key, the value to keep, or None to go back to the default).
/// IT's locked settings are left alone (policy wins), and so is a
/// wallpaper when the look has none to share.
pub fn org_look_changes(
    layers: &Layers,
    look: &crate::workchat::Look,
) -> Vec<(String, String, Option<toml::Value>)> {
    let mut out = Vec::new();
    for (section, key) in layers.keys() {
        if !is_appearance_setting(section, key) {
            continue;
        }
        let Some(e) = layers.get(section, key) else { continue };
        let name = format!("{section}.{key}");
        let wanted = look
            .get(&name)
            .and_then(|v| v.as_str())
            .and_then(|t| parse_value(t).ok());
        match wanted {
            Some(v) => {
                let mine = e.source == meridian_config::settings::Source::User;
                if (mine && e.value == v) || layers.check_change(section, key, &v).is_err() {
                    continue;
                }
                out.push((section.to_string(), key.to_string(), Some(v)));
            }
            None => {
                if name == "appearance.wallpaper" {
                    continue;
                }
                if e.source == meridian_config::settings::Source::User {
                    out.push((section.to_string(), key.to_string(), None));
                }
            }
        }
    }
    out
}

/// Writes the organization's look into this person's settings and tells
/// open programs to redraw.
pub async fn apply_org_look(connection: &zbus::Connection, look: &crate::workchat::Look) {
    let dirs = SettingsDirs::installed(true);
    let (purpose, _) = read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    if !purpose.is_organization() {
        return;
    }
    let Some(dir) = dirs.user.clone() else { return };
    let layers = Layers::load(&dirs, purpose);
    let changes = org_look_changes(&layers, look);
    if changes.is_empty() {
        return;
    }
    for (section, key, value) in &changes {
        let result = match value {
            Some(v) => save_user_value(&dir, section, key, v.clone()),
            None => remove_user_value(&dir, section, key),
        };
        if let Err(e) = result {
            warn!(%section, %key, "could not apply the organization's look: {e}");
            continue;
        }
        if let Ok(emitter) =
            SignalEmitter::new(connection, meridian_audit::client::SETTINGS_PATH)
        {
            let _ = Settings::changed(&emitter, section, key).await;
        }
    }
    info!(count = changes.len(), "applied the organization's look");
    tokio::spawn(publish_login_wallpaper());
    tokio::spawn(publish_login_colors());
}

async fn appearance_allowed(section: &str, key: &str, purpose: Purpose) -> zbus::fdo::Result<()> {
    if !is_appearance_setting(section, key) || !purpose.is_organization() {
        return Ok(());
    }
    let answer: zbus::Result<String> = async {
        let conn = zbus::Connection::system().await?;
        let reply = conn
            .call_method(
                Some(meridian_audit::client::BUS_NAME),
                meridian_audit::client::AUDIT_PATH,
                Some(meridian_audit::client::AUDIT_INTERFACE),
                "AppearanceAccess",
                &(),
            )
            .await?;
        reply.body().deserialize()
    }
    .await;
    match answer.as_deref() {
        Ok("open" | "unlocked") => Ok(()),
        Ok("hidden") => Err(zbus::fdo::Error::AccessDenied(
            "your organization has turned appearance changes off".into(),
        )),
        Ok(_) => Err(zbus::fdo::Error::AccessDenied(
            "Appearance Studio is locked: unlock it with the administrator password".into(),
        )),
        Err(err) => Err(zbus::fdo::Error::AccessDenied(format!(
            "the security service did not answer ({err})"
        ))),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod look_tests {
    use super::*;

    fn layers_with(user: &str, policy: &str) -> Layers {
        let table = |t: &str| -> toml::Table { t.parse().unwrap() };
        let defaults = table("theme = \"navy\"\naccent = \"auto\"\nwallpaper = \"tide\"\n");
        Layers::from_tables(
            &[("appearance", defaults)],
            Some(&table(policy)),
            &[("appearance", table(user))],
        )
    }

    #[test]
    fn an_admins_own_photo_is_not_shared() {
        let layers = layers_with(
            "theme = \"daylight\"\nwallpaper = \"/home/it/me.png\"\n",
            "",
        );
        let look = shareable_look(&layers);
        assert_eq!(look.get("appearance.theme"), Some(&serde_json::json!("\"daylight\"")));
        assert!(!look.contains_key("appearance.wallpaper"));
    }

    #[test]
    fn the_organization_look_is_applied_but_policy_wins() {
        // The person had their own accent; the Admins chose a theme;
        // IT locked the wallpaper.
        let layers = layers_with(
            "accent = \"red\"\n",
            "[appearance]\nwallpaper = \"grey\"\n",
        );
        let mut look = crate::workchat::Look::new();
        look.insert("appearance.theme".into(), serde_json::json!("\"daylight\""));
        look.insert("appearance.wallpaper".into(), serde_json::json!("\"bloom\""));
        let changes = org_look_changes(&layers, &look);
        assert!(changes.contains(&(
            "appearance".into(),
            "theme".into(),
            Some(toml::Value::String("daylight".into()))
        )));
        // Not in the Admins' look: back to the default.
        assert!(changes.contains(&("appearance".into(), "accent".into(), None)));
        // Locked by IT: left alone.
        assert!(!changes.iter().any(|(_, k, _)| k == "wallpaper"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switcher_colours_belong_to_appearance_studio() {
        assert!(is_appearance_setting("appearance", "theme"));
        assert!(is_appearance_setting("switcher", "button_color"));
        assert!(is_appearance_setting("switcher", "border_and_icon_color"));
        assert!(!is_appearance_setting("switcher", "style"));
        assert!(!is_appearance_setting("desktops", "count"));
    }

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

    #[test]
    fn appearance_changes_are_recorded_as_such() {
        assert_eq!(
            super::change_event("appearance", "title_bar", "auto".into(), "#FFFFFF".into()),
            Event::AppearanceChanged {
                what: "title bar".into(),
                from: "auto".into(),
                to: "#FFFFFF".into()
            }
        );
        assert!(matches!(
            super::change_event("desktops", "count", "3".into(), "4".into()),
            Event::SettingChanged { .. }
        ));
    }
}
