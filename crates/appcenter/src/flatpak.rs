//! What the `flatpak` program says is installed and has updates, and the
//! check every app ID passes before anything is installed or removed.

use std::process::Command;

/// One installed app (for the whole computer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub app_id: String,
    pub name: String,
    pub version: String,
    /// As flatpak prints it ("5.1 MB").
    pub size: String,
}

/// A Flathub app ID: reverse domain name ("org.gnome.Calculator"), at
/// least three parts of letters, digits, "_" or "-", none starting with a
/// digit or "-", at most 255 characters. Anything else is refused, so
/// nothing but an app ID ever reaches the flatpak command line.
pub fn is_app_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split('.').collect();
    id.len() <= 255
        && parts.len() >= 3
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                && !p.starts_with(|c: char| c.is_ascii_digit() || c == '-')
        })
}

/// `flatpak list --app --system --columns=application,name,version,size`.
pub fn parse_installed(text: &str) -> Vec<Installed> {
    let mut apps: Vec<Installed> = text
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let app_id = f.next()?.trim().to_string();
            if !is_app_id(&app_id) {
                return None;
            }
            Some(Installed {
                name: f.next().unwrap_or_default().trim().to_string(),
                version: f.next().unwrap_or_default().trim().to_string(),
                size: f.next().unwrap_or_default().trim().to_string(),
                app_id,
            })
        })
        .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// `flatpak remote-ls --updates --app --system --columns=application`:
/// the app IDs with an update waiting.
pub fn parse_updates(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| is_app_id(l))
        .map(str::to_string)
        .collect()
}

fn run(args: &[&str]) -> Option<String> {
    let out = Command::new("flatpak").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The apps installed on this computer (empty if flatpak can't be asked).
pub fn installed() -> Vec<Installed> {
    run(&[
        "list",
        "--app",
        "--system",
        "--columns=application,name,version,size",
    ])
    .map(|t| parse_installed(&t))
    .unwrap_or_default()
}

/// The installed apps with an update waiting (asks Flathub).
pub fn updates() -> Vec<String> {
    run(&[
        "remote-ls",
        "--updates",
        "--app",
        "--system",
        "--columns=application",
    ])
    .map(|t| parse_updates(&t))
    .unwrap_or_default()
}

/// Opens an installed app.
pub fn open(app_id: &str) -> std::io::Result<()> {
    if !is_app_id(app_id) {
        return Err(std::io::Error::other("not an app ID"));
    }
    Command::new("flatpak")
        .args(["run", app_id])
        .spawn()
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_ids() {
        assert!(is_app_id("org.gnome.Calculator"));
        assert!(is_app_id("org.mozilla.firefox"));
        assert!(is_app_id("io.github.mike632t.x11-calc"));
        assert!(!is_app_id("firefox"));
        assert!(!is_app_id("org.gnome"));
        assert!(!is_app_id("org..Calculator"));
        assert!(!is_app_id("org.gnome.Calc; rm -rf /"));
        assert!(!is_app_id("--system.org.x"));
        assert!(!is_app_id("org.2gnome.Calc"));
    }

    #[test]
    fn installed_list() {
        let text = "org.mozilla.firefox\tFirefox\t140.0\t250.1 MB\norg.gnome.Calculator\tCalculator\t51.1\t5.1 MB\nApplication ID\tName\n";
        let apps = parse_installed(text);
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].name, "Calculator");
        assert_eq!(apps[1].app_id, "org.mozilla.firefox");
        assert_eq!(apps[1].size, "250.1 MB");
    }

    #[test]
    fn update_list() {
        assert_eq!(
            parse_updates("org.gnome.Calculator\n\nnot an id\norg.mozilla.firefox\n"),
            vec!["org.gnome.Calculator", "org.mozilla.firefox"]
        );
    }
}
