//! `meridian-shell open app|file|web TARGET`: what a custom or IT shortcut
//! opens (Milestone 8). Started by the compositor; asks the compositor to
//! start the right program. Only these three kinds exist, so a shortcut can
//! never run a command (blueprint 7.1).

use meridian_wm::{shortcuts::valid_target, Opens};

use crate::apps;
use meridian_config::words::{t, tf};

/// The program and arguments to start, or why not.
pub fn argv_for(kind: Opens, target: &str, catalogue: &[apps::App]) -> Result<Vec<String>, String> {
    let target = valid_target(kind, target).map_err(|e| e.to_string())?;
    match kind {
        Opens::App => catalogue
            .iter()
            .find(|a| a.id == target)
            .map(|a| a.exec.clone())
            .filter(|exec| !exec.is_empty())
            .ok_or_else(|| tf("no app {target} is installed", &[("target", &target)])),
        // The file's usual app (from its type), as chosen on this computer.
        Opens::File => Ok(vec!["xdg-open".into(), target]),
        // Web pages open in Waterfox, Meridian's browser.
        Opens::Web => {
            let browser = catalogue
                .iter()
                .find(|a| a.name == "Waterfox")
                .ok_or(t("Waterfox is not installed"))?;
            let mut argv = browser.exec.clone();
            argv.push(target);
            Ok(argv)
        }
    }
}

pub fn run(kind: &str, target: &str) -> anyhow::Result<()> {
    let kind = Opens::parse(kind).ok_or_else(|| anyhow::anyhow!("unknown kind {kind}"))?;
    let argv = argv_for(kind, target, &apps::load()).map_err(|e| anyhow::anyhow!(e))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(crate::desktops::launch(argv, 0));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, exec: &[&str]) -> apps::App {
        apps::App {
            id: id.into(),
            name: name.into(),
            aliases: Vec::new(),
            category: apps::Category::System,
            tile: apps::Tile {
                symbol: meridian_icons::AppSymbol::Fallback,
                rgb: (1, 2, 3),
                dark_symbol: false,
            },
            tile_key: String::new(),
            exec: exec.iter().map(|s| (*s).to_string()).collect(),
            own_icon: None,
        }
    }

    #[test]
    fn shortcuts_open_apps_files_and_pages_only() {
        let catalogue = vec![
            app(
                "vlc.desktop",
                "VLC",
                &["env", "QT_QPA_PLATFORMTHEME=qt5ct", "vlc"],
            ),
            app(
                "net.waterfox.waterfox.desktop",
                "Waterfox",
                &["flatpak", "run", "net.waterfox.waterfox"],
            ),
        ];
        assert_eq!(
            argv_for(Opens::App, "vlc.desktop", &catalogue),
            Ok(vec![
                "env".into(),
                "QT_QPA_PLATFORMTHEME=qt5ct".into(),
                "vlc".into()
            ])
        );
        assert!(argv_for(Opens::App, "missing.desktop", &catalogue).is_err());
        assert_eq!(
            argv_for(Opens::Web, "example.org", &catalogue),
            Ok(vec![
                "flatpak".into(),
                "run".into(),
                "net.waterfox.waterfox".into(),
                "https://example.org".into()
            ])
        );
        assert_eq!(
            argv_for(Opens::File, "/home/amina/Documents/a b.pdf", &catalogue),
            Ok(vec![
                "xdg-open".into(),
                "/home/amina/Documents/a b.pdf".into()
            ])
        );
        // Nothing that could be a command gets through.
        assert!(argv_for(Opens::Web, "javascript:alert(1)", &catalogue).is_err());
        assert!(argv_for(Opens::File, "-x", &catalogue).is_err());
        assert!(argv_for(Opens::App, "/bin/sh", &catalogue).is_err());
    }
}
