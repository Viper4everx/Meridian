//! Settings for apps (your answer after the third-party app tests): apps
//! ask the desktop whether it is light or dark and which accent colour it
//! uses. GTK 4, Qt 6 and Electron apps from Flathub read this, so they
//! follow Appearance Studio. Only these three values are shared, in the
//! standard `org.freedesktop.appearance` group:
//!
//! - `color-scheme`: 1 for dark, 2 for light (0 would mean "no preference");
//! - `accent-color`: red, green and blue from 0 to 1;
//! - `contrast`: 0, normal contrast.
//!
//! GTK apps also read their window buttons from here
//! (`org.gnome.desktop.wm.preferences`, `button-layout`): minimize,
//! maximize and close, like Meridian's own title bar.
//!
//! When the look changes (Appearance Studio, or Auto at 7:00 and 19:00),
//! the settings service says so and open apps are told at once.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use meridian_config::appearance::Appearance;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};

pub const NAMESPACE: &str = "org.freedesktop.appearance";
/// Where GTK reads which window buttons to draw.
pub const WM_NAMESPACE: &str = "org.gnome.desktop.wm.preferences";
/// The same buttons as Meridian's title bar.
pub const BUTTON_LAYOUT: &str = "appmenu:minimize,maximize,close";

fn button_layout() -> Option<OwnedValue> {
    OwnedValue::try_from(Value::from(BUTTON_LAYOUT)).ok()
}

/// The values apps are given.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub dark: bool,
    /// Red, green, blue from 0 to 1.
    pub accent: (f64, f64, f64),
}

impl Look {
    pub fn from_appearance(a: &Appearance) -> Self {
        let c = a.colors.accent;
        Self {
            dark: !a.light,
            accent: (
                f64::from(c.r) / 255.0,
                f64::from(c.g) / 255.0,
                f64::from(c.b) / 255.0,
            ),
        }
    }

    /// The look on this computer now.
    pub fn current() -> Self {
        Self::from_appearance(&Appearance::load(true))
    }

    /// Each key with its value.
    pub fn values(&self) -> Vec<(&'static str, OwnedValue)> {
        let scheme: u32 = if self.dark { 1 } else { 2 };
        let mut out = Vec::new();
        for (key, value) in [
            ("color-scheme", Value::from(scheme)),
            ("accent-color", Value::from(self.accent)),
            ("contrast", Value::from(0u32)),
        ] {
            if let Ok(v) = OwnedValue::try_from(value) {
                out.push((key, v));
            }
        }
        out
    }
}

/// Whether an app's request for `patterns` covers the group `namespace`.
/// Apps may ask for everything (an empty list or ""), a group by name, or
/// groups by a name ending in `*`.
pub fn wanted(patterns: &[String], namespace: &str) -> bool {
    patterns.is_empty()
        || patterns.iter().any(|p| {
            p.is_empty()
                || p == namespace
                || p.strip_suffix('*')
                    .is_some_and(|start| namespace.starts_with(start))
        })
}

pub struct Settings {
    pub look: Arc<Mutex<Look>>,
}

impl Settings {
    fn now(&self) -> Look {
        self.look
            .lock()
            .map(|l| *l)
            .unwrap_or_else(|_| Look::current())
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Settings")]
impl Settings {
    fn read_all(&self, namespaces: Vec<String>) -> HashMap<String, HashMap<String, OwnedValue>> {
        let mut out = HashMap::new();
        if wanted(&namespaces, WM_NAMESPACE) {
            if let Some(v) = button_layout() {
                out.insert(
                    WM_NAMESPACE.to_string(),
                    HashMap::from([("button-layout".to_string(), v)]),
                );
            }
        }
        if wanted(&namespaces, NAMESPACE) {
            let group = self
                .now()
                .values()
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect();
            out.insert(NAMESPACE.to_string(), group);
        }
        out
    }

    fn read(&self, namespace: String, key: String) -> zbus::fdo::Result<OwnedValue> {
        if namespace == WM_NAMESPACE && key == "button-layout" {
            if let Some(v) = button_layout() {
                return Ok(v);
            }
        }
        if namespace == NAMESPACE {
            if let Some((_, v)) = self.now().values().into_iter().find(|(k, _)| *k == key) {
                return Ok(v);
            }
        }
        // The standard answer for "not here".
        Err(zbus::fdo::Error::Failed(format!(
            "Requested setting {namespace}.{key} not found"
        )))
    }

    #[zbus(signal)]
    async fn setting_changed(
        emitter: &SignalEmitter<'_>,
        namespace: &str,
        key: &str,
        value: Value<'_>,
    ) -> zbus::Result<()>;

    #[zbus(property)]
    fn version(&self) -> u32 {
        1
    }
}

/// Listens for look changes from Meridian's settings service and tells
/// apps about the values that changed.
pub async fn watch(connection: zbus::Connection, path: &'static str, look: Arc<Mutex<Look>>) {
    let proxy = match zbus::Proxy::new(
        &connection,
        "org.meridian.Settings",
        "/org/meridian/Settings",
        "org.meridian.Settings1",
    )
    .await
    {
        Ok(p) => p,
        Err(err) => {
            tracing::warn!("cannot follow look changes: {err}");
            return;
        }
    };
    let Ok(mut changes) = proxy.receive_signal("Changed").await else {
        tracing::warn!("cannot follow look changes");
        return;
    };
    while let Some(message) = changes.next().await {
        let section: String = message
            .body()
            .deserialize::<(String, String)>()
            .map(|(s, _)| s)
            .unwrap_or_default();
        if section != "appearance" {
            continue;
        }
        let new = Look::current();
        let old = look
            .lock()
            .map(|mut l| std::mem::replace(&mut *l, new))
            .ok();
        let Some(old) = old else { continue };
        if old == new {
            continue;
        }
        let Ok(iface) = connection
            .object_server()
            .interface::<_, Settings>(path)
            .await
        else {
            continue;
        };
        let before: HashMap<_, _> = old.values().into_iter().collect();
        for (key, value) in new.values() {
            if before.get(key) != Some(&value) {
                let _ =
                    Settings::setting_changed(iface.signal_emitter(), NAMESPACE, key, value.into())
                        .await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_get_dark_or_light_and_the_accent() {
        let tokens = meridian_config::Tokens::built_in();
        let dark = meridian_config::appearance::resolve(&tokens, |k| {
            (k == "theme").then(|| "grid_matte".to_string())
        });
        let look = Look::from_appearance(&dark);
        assert!(look.dark);
        let values: HashMap<_, _> = look.values().into_iter().collect();
        assert_eq!(values["color-scheme"], OwnedValue::from(1u32));
        let light = meridian_config::appearance::resolve(&tokens, |k| {
            (k == "theme").then(|| "nordic_frost".to_string())
        });
        let look = Look::from_appearance(&light);
        assert!(!look.dark);
        let values: HashMap<_, _> = look.values().into_iter().collect();
        assert_eq!(values["color-scheme"], OwnedValue::from(2u32));
        let (r, g, b) = look.accent;
        assert!((0.0..=1.0).contains(&r) && (0.0..=1.0).contains(&g) && (0.0..=1.0).contains(&b));
    }

    #[test]
    fn apps_get_only_the_groups_they_ask_for() {
        assert!(wanted(&[], NAMESPACE));
        assert!(wanted(&["org.freedesktop.appearance".into()], NAMESPACE));
        assert!(wanted(&["org.freedesktop.*".into()], NAMESPACE));
        assert!(wanted(&["".into()], NAMESPACE));
        assert!(!wanted(&["org.gnome.desktop.interface".into()], NAMESPACE));
        assert!(!wanted(&["org.kde.*".into()], NAMESPACE));
        assert!(wanted(&["org.gnome.*".into()], WM_NAMESPACE));
        assert!(!wanted(&["org.freedesktop.*".into()], WM_NAMESPACE));
    }
}
