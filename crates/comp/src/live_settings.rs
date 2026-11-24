//! Settings the compositor follows while running (Milestone 14): read at
//! sign-in and again whenever Settings changes them, so there's no need to
//! sign in again.
//!
//! - `desktops.count` (1 to 9) and `desktops.snapping`;
//! - `security.lock_screen_timeout_minutes` (IT may cap it),
//!   `display.screen_off_minutes` and `power.sleep_minutes`;
//! - `display.scale`: 100, 125 or 150 percent.

use std::time::Duration;

use meridian_config::settings::{Layers, SettingsDirs};

/// What the compositor needs from the settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub desktops: u8,
    pub snapping: bool,
    pub lock_after: Option<Duration>,
    pub screen_off_after: Option<Duration>,
    pub sleep_after: Option<Duration>,
    /// 1.0, 1.25 or 1.5.
    pub scale: f64,
}

fn minutes(layers: &Layers, section: &str, key: &str) -> Option<Duration> {
    layers
        .get(section, key)
        .and_then(|e| e.value.as_integer())
        .and_then(|m| u64::try_from(m).ok())
        .filter(|m| *m > 0)
        .map(|m| Duration::from_secs(m * 60))
}

/// The settings from merged layers (defaults, IT policy, the person's).
pub fn from_layers(layers: &Layers) -> Live {
    let desktops = layers
        .get("desktops", "count")
        .and_then(|e| e.value.as_integer())
        .and_then(|n| u8::try_from(n).ok())
        .filter(|n| (1..=meridian_wm::layout::MAX_DESKTOPS).contains(n))
        .unwrap_or(meridian_wm::layout::DEFAULT_DESKTOPS);
    let snapping = layers
        .get("desktops", "snapping")
        .and_then(|e| e.value.as_bool())
        .unwrap_or(true);
    // Only the three sizes Settings offers; anything else is 100 %.
    let scale = match layers
        .get("display", "scale")
        .and_then(|e| e.value.as_integer())
    {
        Some(125) => 1.25,
        Some(150) => 1.5,
        _ => 1.0,
    };
    Live {
        desktops,
        snapping,
        lock_after: minutes(layers, "security", "lock_screen_timeout_minutes"),
        screen_off_after: minutes(layers, "display", "screen_off_minutes"),
        sleep_after: minutes(layers, "power", "sleep_minutes"),
        scale,
    }
}

/// The settings as they are now.
pub fn load() -> Live {
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    from_layers(&Layers::load(&SettingsDirs::installed(true), purpose))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Layers from "section: key = value" text, one table per section.
    fn layers(defaults: &str, user: &str) -> Layers {
        let split = |text: &str| -> Vec<(String, toml::Table)> {
            let all: toml::Table = text.parse().unwrap_or_default();
            all.into_iter()
                .filter_map(|(k, v)| match v {
                    toml::Value::Table(t) => Some((k, t)),
                    _ => None,
                })
                .collect()
        };
        let d = split(defaults);
        let u = split(user);
        let d: Vec<(&str, toml::Table)> = d.iter().map(|(k, t)| (k.as_str(), t.clone())).collect();
        let u: Vec<(&str, toml::Table)> = u.iter().map(|(k, t)| (k.as_str(), t.clone())).collect();
        Layers::from_tables(&d, None, &u)
    }

    #[test]
    fn values_and_limits() {
        let d = "[desktops]\ncount = 3\nsnapping = true\n[display]\nscale = 100\nscreen_off_minutes = 10\n[power]\nsleep_minutes = 30\n[security]\nlock_screen_timeout_minutes = 5\n";
        let live = from_layers(&layers(d, ""));
        assert_eq!(live.desktops, 3);
        assert!(live.snapping);
        assert_eq!(live.scale, 1.0);
        assert_eq!(live.screen_off_after, Some(Duration::from_secs(600)));
        let mine = from_layers(&layers(
            d,
            "[desktops]\ncount = 5\nsnapping = false\n[display]\nscale = 150\nscreen_off_minutes = 0\n",
        ));
        assert_eq!((mine.desktops, mine.snapping, mine.scale), (5, false, 1.5));
        assert_eq!(mine.screen_off_after, None, "0 means never");
        // Out of range values fall back.
        let odd = from_layers(&layers(
            d,
            "[desktops]\ncount = 40\n[display]\nscale = 175\n",
        ));
        assert_eq!((odd.desktops, odd.scale), (3, 1.0));
    }
}
