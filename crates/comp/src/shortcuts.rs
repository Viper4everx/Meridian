//! Shortcuts from the settings (Milestone 8): the table is built from the
//! defaults, IT policy and the person's own changes, and rebuilt whenever
//! the settings service says shortcuts changed. Custom and IT shortcuts
//! open an app, a file or a web page, never a command.

use meridian_config::settings::{Layers, SettingsDirs};
use meridian_config::shortcut_settings::{self, StoredShortcut};
use meridian_wm::{Opener, Opens, Shortcuts};
use tracing::{info, warn};

use crate::state::Meridian;

/// The settings sections whose changes mean "rebuild the table".
pub const SECTIONS: &[&str] = &["shortcuts", "custom_shortcuts", "it_shortcuts"];

/// How long system shortcuts stay off while the Shortcuts app records.
pub const PAUSE: std::time::Duration = std::time::Duration::from_secs(12);

fn openers(items: Vec<StoredShortcut>, whose: &str) -> Vec<Opener> {
    items
        .into_iter()
        .filter_map(
            |s| match Opener::from_fields(&s.name, &s.opens, &s.target, &s.keys) {
                Ok(o) => Some(o),
                Err(err) => {
                    warn!("{whose} shortcut \"{}\" skipped: {err}", s.name);
                    None
                }
            },
        )
        .collect()
}

/// Builds the table from the installed settings.
pub fn load() -> Shortcuts {
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    let layers = Layers::load(&SettingsDirs::installed(true), purpose);
    let custom = openers(shortcut_settings::custom(&layers), "custom");
    let it = openers(shortcut_settings::it(&layers), "IT");
    let shortcuts = Shortcuts::build(
        |id| shortcut_settings::system_keys(&layers, id),
        &custom,
        &it,
    );
    info!(custom = custom.len(), it = it.len(), "shortcuts loaded");
    shortcuts
}

/// Opens what a custom or IT shortcut points to, through
/// `meridian-shell open KIND TARGET` (which knows the apps). The target is
/// checked again here; no shell is involved, so nothing in it can run as a
/// command.
pub fn open(state: &mut Meridian, opener: &Opener) {
    let Ok(target) = meridian_wm::shortcuts::valid_target(opener.opens, &opener.target) else {
        warn!("shortcut \"{}\" refused: bad target", opener.name);
        return;
    };
    let kind = match opener.opens {
        Opens::App => "app",
        Opens::File => "file",
        Opens::Web => "web",
    };
    info!(name = %opener.name, kind, "shortcut opens");
    let _ = crate::spawn::spawn(state, "meridian-shell", &["open", kind, &target]);
}

impl Meridian {
    pub fn reload_shortcuts(&mut self) {
        if self.mode == crate::state::SessionMode::Desktop {
            self.shortcuts = load();
        }
    }

    pub fn pause_shortcuts(&mut self, on: bool) {
        self.shortcuts_paused_until = on.then(|| std::time::Instant::now() + PAUSE);
    }
}
