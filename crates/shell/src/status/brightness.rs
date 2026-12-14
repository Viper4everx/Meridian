//! Screen brightness (D102, your answer): the status panel's sun slider.
//!
//! Laptop screens can be dimmed through `/sys/class/backlight`; most
//! desktop monitors can't, and then there is no slider. The level is read
//! from the files there and changed through logind (systemd's sign-in
//! service), which lets the person at the computer change it without the
//! administrator password.

use std::path::Path;

/// Where screens that can be dimmed are listed.
const BACKLIGHT: &str = "/sys/class/backlight";

/// A screen that can be dimmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backlight {
    /// Its name in /sys/class/backlight ("intel_backlight").
    pub name: String,
    pub level: u32,
    pub max: u32,
}

impl Backlight {
    /// The level as 0.0 to 1.0.
    pub fn fraction(&self) -> f32 {
        if self.max == 0 {
            0.0
        } else {
            self.level as f32 / self.max as f32
        }
    }
}

/// The screen to dim, if any. When there are several, the laptop's own
/// panel driver ("firmware", then "platform") wins over a raw one.
pub fn find() -> Option<Backlight> {
    find_in(Path::new(BACKLIGHT))
}

fn find_in(dir: &Path) -> Option<Backlight> {
    let mut found: Vec<(u8, Backlight)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let read = |f: &str| std::fs::read_to_string(path.join(f)).ok();
            let number = |f: &str| read(f)?.trim().parse::<u32>().ok();
            let max = number("max_brightness").filter(|m| *m > 0)?;
            let level = number("brightness")?;
            let rank = match read("type").as_deref().map(str::trim) {
                Some("firmware") => 0,
                Some("platform") => 1,
                _ => 2,
            };
            Some((
                rank,
                Backlight {
                    name: e.file_name().to_string_lossy().into_owned(),
                    level,
                    max,
                },
            ))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.name.cmp(&b.1.name)));
    found.into_iter().next().map(|(_, b)| b)
}

/// The level for `fraction` (0.0 to 1.0). Never fully dark: at least 5%,
/// so the screen can't be turned black by accident.
pub fn level_for(b: &Backlight, fraction: f32) -> u32 {
    let lowest = (b.max as f32 * 0.05).ceil();
    ((b.max as f32 * fraction.clamp(0.0, 1.0)).round()).max(lowest) as u32
}

/// Sets the screen to `level` through logind.
pub async fn set(name: String, level: u32) -> Result<(), String> {
    let conn = zbus::Connection::system()
        .await
        .map_err(|e| e.to_string())?;
    conn.call_method(
        Some("org.freedesktop.login1"),
        "/org/freedesktop/login1/session/auto",
        Some("org.freedesktop.login1.Session"),
        "SetBrightness",
        &("backlight", name.as_str(), level),
    )
    .await
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// For tests: a made-up backlight folder.
#[cfg(test)]
fn fake(dir: &Path, name: &str, kind: &str, level: u32, max: u32) -> std::path::PathBuf {
    let d = dir.join(name);
    let _ = std::fs::create_dir_all(&d);
    let _ = std::fs::write(d.join("type"), format!("{kind}\n"));
    let _ = std::fs::write(d.join("brightness"), format!("{level}\n"));
    let _ = std::fs::write(d.join("max_brightness"), format!("{max}\n"));
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_laptop_panel_wins_and_none_without_one() {
        let dir = std::env::temp_dir().join(format!("meridian-bl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        assert_eq!(find_in(&dir), None);
        fake(&dir, "acpi_video0", "firmware", 5, 10);
        fake(&dir, "intel_backlight", "raw", 400, 1000);
        let b = find_in(&dir);
        assert_eq!(b.as_ref().map(|b| b.name.as_str()), Some("acpi_video0"));
        assert_eq!(b.map(|b| b.fraction()), Some(0.5));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn never_fully_dark() {
        let b = Backlight {
            name: "x".into(),
            level: 0,
            max: 1000,
        };
        assert_eq!(level_for(&b, 0.0), 50);
        assert_eq!(level_for(&b, 0.8), 800);
        assert_eq!(level_for(&b, 2.0), 1000);
    }
}
