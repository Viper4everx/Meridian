//! Remembering where the button was left, and reading the switcher's
//! settings.

use super::*;

pub(super) fn spot_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(base.join("meridian/switcher.toml"))
}

/// The remembered place, or the default (middle of the right edge).
pub(super) fn load_spot() -> Spot {
    let Some(text) = spot_file().and_then(|p| std::fs::read_to_string(p).ok()) else {
        return Spot::default();
    };
    let value = |key: &str| {
        text.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == key).then(|| v.trim().parse::<f32>().ok())?
        })
    };
    match (value("x"), value("y")) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Spot {
            x: x.clamp(0.0, 1.0),
            y: y.clamp(0.0, 1.0),
        },
        _ => Spot::default(),
    }
}

pub(super) fn save_spot(spot: Spot) {
    let Some(path) = spot_file() else { return };
    let text = format!(
        "# Where the window switcher's button is (fractions of the free space).\nx = {:.4}\ny = {:.4}\n",
        spot.x, spot.y
    );
    let result = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, text));
    if let Err(err) = result {
        tracing::warn!("could not remember the switcher's place: {err}");
    }
}

/// Style and colours from the settings (defaults, IT policy, the person's).
/// The list or icons style, and the button's face, symbol and ring
/// colours: the person's choice in Settings, or else the theme's own
/// (D95, from your theme pictures), or else the accent.
pub(super) fn read_settings(accent: Rgb, look: &Look) -> (Style, Rgb, Rgb, Rgb) {
    use meridian_config::settings::{Layers, SettingsDirs};
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    let layers = Layers::load(&SettingsDirs::installed(true), purpose);
    let text = |key: &str, default: &str| {
        layers
            .get("switcher", key)
            .and_then(|e| e.value.as_str().map(str::to_string))
            .unwrap_or_else(|| default.to_string())
    };
    let style = if text("style", "list").eq_ignore_ascii_case("icons") {
        Style::Icons
    } else {
        Style::List
    };
    // "accent" and "auto" (the defaults) mean: the theme's own colours.
    let chosen = !text("button_color", "accent").eq_ignore_ascii_case("accent")
        || !text("border_and_icon_color", "auto").eq_ignore_ascii_case("auto");
    if let (Some((face, ring, icon)), false) = (look.orb_colors, chosen) {
        return (style, rgb_of(face), rgb_of(icon), rgb_of(ring));
    }
    let (button, icon) = logic::resolve_colors(
        &text("button_color", "accent"),
        &text("border_and_icon_color", "auto"),
        accent,
    );
    (style, button, icon, icon)
}
