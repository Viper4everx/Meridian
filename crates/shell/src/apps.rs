//! The apps the drawer lists, from the system's desktop entries
//! (freedesktop.org `.desktop` files), arranged by Meridian's catalogue.
//!
//! Meridian knows the apps it ships (names, categories, tiles). Apps people
//! install later are placed in a category from their own description and
//! get a fallback tile in a colour of their own.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use meridian_icons::AppSymbol;

/// The drawer's categories, in the blueprint's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Office,
    Communication,
    InternetMedia,
    System,
    Administration,
}

impl Category {
    pub const ALL: [Category; 5] = [
        Category::Office,
        Category::Communication,
        Category::InternetMedia,
        Category::System,
        Category::Administration,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Category::Office => "Office",
            Category::Communication => "Communication",
            Category::InternetMedia => "Internet & media",
            Category::System => "System",
            Category::Administration => "Administration",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub symbol: AppSymbol,
    pub rgb: (u8, u8, u8),
    pub dark_symbol: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct App {
    /// The desktop entry's id, like `vlc.desktop`.
    pub id: String,
    /// The name people see.
    pub name: String,
    /// Other names searching should find (the program's own name, keywords).
    pub aliases: Vec<String>,
    pub category: Category,
    pub tile: Tile,
    /// The tile's name in the design tokens (`pdf_reader`), or for apps
    /// Meridian does not know, the desktop id without `.desktop`. Uploaded
    /// icon packs name their pictures by it.
    pub tile_key: String,
    /// Program and arguments, ready to start.
    pub exec: Vec<String>,
    /// Apps installed from Flathub: their own icon's name (`Icon=`), shown
    /// instead of the tile when chosen in Appearance Studio.
    pub own_icon: Option<String>,
    /// The short line under the name in the drawer ("Web browser").
    pub description: String,
}

/// What Meridian knows about an app it ships, matched by the program that
/// the desktop entry starts.
struct Known {
    program: &'static str,
    name: &'static str,
    category: Category,
    symbol: AppSymbol,
    /// Key in `[tiles]` of theme/tokens.toml.
    tile: &'static str,
    /// Put before the command (for example a setting for one app only).
    before: &'static [&'static str],
    /// Added after the program name.
    after: &'static [&'static str],
}

/// Brave is told to draw natively on Wayland: Meridian has no X11 support
/// (question B8), and Brave still defaults to X11. VLC 3 uses Qt 5, whose
/// colour settings come from qt5ct (Qt 6 apps use qt6ct, set for the whole
/// session).
const KNOWN: &[Known] = &[
    known(
        "qpdfview",
        "PDF Reader",
        Category::Office,
        AppSymbol::Document,
        "pdf_reader",
        &[],
        &[],
    ),
    known(
        "brave-browser",
        "Brave",
        Category::InternetMedia,
        AppSymbol::Globe,
        "brave",
        &[],
        WAYLAND,
    ),
    known(
        "brave-browser-stable",
        "Brave",
        Category::InternetMedia,
        AppSymbol::Globe,
        "brave",
        &[],
        WAYLAND,
    ),
    known(
        "vlc",
        "VLC",
        Category::InternetMedia,
        AppSymbol::Play,
        "vlc",
        QT5,
        &[],
    ),
    known(
        "meridian-shortcuts",
        "Shortcuts",
        Category::System,
        AppSymbol::Keyboard,
        "shortcuts",
        &[],
        &[],
    ),
    known(
        "meridian-audit-log",
        "Audit Log",
        Category::System,
        AppSymbol::Shield,
        "audit_log",
        &[],
        &[],
    ),
    known(
        "meridian-appearance",
        "Appearance Studio",
        Category::System,
        AppSymbol::Palette,
        "appearance",
        &[],
        &[],
    ),
    known(
        "meridian-image-viewer",
        "Image Viewer",
        Category::InternetMedia,
        AppSymbol::Picture,
        "image_viewer",
        &[],
        &[],
    ),
    known(
        "meridian-contacts",
        "Contacts",
        Category::Communication,
        AppSymbol::Person,
        "contacts",
        &[],
        &[],
    ),
    known(
        "meridian-calculator",
        "Calculator",
        Category::Office,
        AppSymbol::Calculator,
        "calculator",
        &[],
        &[],
    ),
    known(
        "meridian-calendar",
        "Calendar",
        Category::Communication,
        AppSymbol::Calendar,
        "calendar",
        &[],
        &[],
    ),
    known(
        "meridian-app-center",
        "App Center",
        Category::System,
        AppSymbol::Bag,
        "app_center",
        &[],
        &[],
    ),
    known(
        "meridian-settings",
        "Settings",
        Category::System,
        AppSymbol::Sliders,
        "settings",
        &[],
        &[],
    ),
    known(
        "qps",
        "Task Manager",
        Category::System,
        AppSymbol::Activity,
        "task_manager",
        &[],
        &[],
    ),
    known(
        // Through Meridian's launcher, which asks IT's policy first
        // (Milestone 10); foot's own entries are hidden.
        "meridian-terminal",
        "Terminal",
        Category::Administration,
        AppSymbol::Prompt,
        "terminal",
        &[],
        &[],
    ),
];

const WAYLAND: &[&str] = &["--ozone-platform=wayland"];
const QT5: &[&str] = &["env", "QT_QPA_PLATFORMTHEME=qt5ct"];

#[allow(clippy::too_many_arguments)]
const fn known(
    program: &'static str,
    name: &'static str,
    category: Category,
    symbol: AppSymbol,
    tile: &'static str,
    before: &'static [&'static str],
    after: &'static [&'static str],
) -> Known {
    Known {
        program,
        name,
        category,
        symbol,
        tile,
        before,
        after,
    }
}

/// Programs whose entries are helpers, not apps people open from the drawer.
const HIDDEN_PROGRAMS: &[&str] = &[
    "calamares",
    "calamares-install-debian",
    "install-debian",
    "qt5ct",
    "qt6ct",
    "footclient",
    "foot",
    "xdg-open",
    "debian-uxterm",
    "debian-xterm",
];

/// Colours for apps Meridian does not know. Chosen so white symbols read
/// well and none matches a Meridian tile.
const EXTRA_COLOURS: &[(u8, u8, u8)] = &[
    (0x8B, 0x5C, 0xF6),
    (0x0F, 0x76, 0x6E),
    (0xBE, 0x18, 0x5D),
    (0x9A, 0x34, 0x12),
    (0x1D, 0x4E, 0xD8),
    (0x43, 0x38, 0xCA),
    (0x04, 0x78, 0x57),
    (0x6D, 0x28, 0xD9),
    (0x0E, 0x74, 0x90),
    (0xA2, 0x1C, 0xAF),
    (0x15, 0x80, 0x3D),
    (0x7C, 0x2D, 0x12),
];

/// A parsed desktop entry (only the parts the drawer needs).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub name: String,
    pub generic_name: String,
    /// `Comment=`: a sentence about the app.
    pub comment: String,
    pub exec: String,
    pub categories: Vec<String>,
    pub keywords: Vec<String>,
    pub no_display: bool,
    pub hidden: bool,
    pub terminal: bool,
    pub is_application: bool,
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
    /// `X-Meridian-Auditors-Only=true`: the Audit Log (Milestone 10).
    pub auditors_only: bool,
    /// `Icon=`: the app's own icon (a name, or a full path).
    pub icon: String,
}

fn list(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

/// Reads the `[Desktop Entry]` group of a `.desktop` file.
pub fn parse_entry(text: &str) -> Entry {
    let mut entry = Entry::default();
    let mut in_group = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
            continue;
        }
        if !in_group || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Type" => entry.is_application = value == "Application",
            "Name" => entry.name = value.to_string(),
            "GenericName" => entry.generic_name = value.to_string(),
            "Comment" => entry.comment = value.to_string(),
            "Exec" => entry.exec = value.to_string(),
            "Categories" => entry.categories = list(value),
            "Keywords" => entry.keywords = list(value),
            "NoDisplay" => entry.no_display = value == "true",
            "Hidden" => entry.hidden = value == "true",
            "Terminal" => entry.terminal = value == "true",
            "OnlyShowIn" => entry.only_show_in = list(value),
            "NotShowIn" => entry.not_show_in = list(value),
            "X-Meridian-Auditors-Only" => entry.auditors_only = value == "true",
            "Icon" => entry.icon = value.to_string(),
            _ => {}
        }
    }
    entry
}

/// Splits an `Exec` line into program and arguments, following the desktop
/// entry rules for quotes, and drops field codes (`%f`, `%U`...): the drawer
/// opens apps without files.
pub fn parse_exec(exec: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = exec.chars().peekable();
    let mut started = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if quoted => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        args.push(current);
    }
    args.into_iter()
        .filter(|a| !(a.len() == 2 && a.starts_with('%') && a != "%%"))
        .map(|a| a.replace("%%", "%"))
        .collect()
}

fn program_name(exec: &[String]) -> String {
    exec.first()
        .and_then(|p| Path::new(p).file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The drawer category for an app Meridian does not know.
pub fn category_for(categories: &[String]) -> Category {
    let has = |names: &[&str]| categories.iter().any(|c| names.contains(&c.as_str()));
    if has(&[
        "Office",
        "WordProcessor",
        "Spreadsheet",
        "Presentation",
        "Viewer",
        "Publishing",
    ]) {
        Category::Office
    } else if has(&[
        "Email",
        "Chat",
        "InstantMessaging",
        "ContactManagement",
        "Calendar",
        "Telephony",
        "VideoConference",
    ]) {
        Category::Communication
    } else if has(&[
        "WebBrowser",
        "Network",
        "AudioVideo",
        "Audio",
        "Video",
        "Graphics",
        "Photography",
        "Game",
        "Player",
    ]) {
        Category::InternetMedia
    } else {
        Category::System
    }
}

/// The folders desktop entries live in, most important first:
/// `$XDG_DATA_HOME` (the person's own), then `$XDG_DATA_DIRS`.
pub fn entry_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    home.into_iter()
        .chain(
            system
                .split(':')
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
        )
        .map(|d| d.join("applications"))
        .collect()
}

/// Every `.desktop` file under `dir`, with its desktop-file id
/// (path below `dir`, `/` replaced by `-`).
fn entries_in(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for item in read.flatten() {
        let path = item.path();
        let name = item.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            entries_in(&path, &format!("{prefix}{name}-"), out);
        } else if name.ends_with(".desktop") {
            out.push((format!("{prefix}{name}"), path));
        }
    }
}

fn exec_parts(exec: &str) -> Vec<String> {
    parse_exec(exec)
}

/// Builds the app list from entries (id, parsed entry). `tiles` maps
/// catalogue tile keys to colours (from the design tokens).
pub fn build(entries: Vec<(String, Entry)>, tiles: &BTreeMap<String, (u8, u8, u8)>) -> Vec<App> {
    build_for(entries, tiles, false)
}

/// [`build`], for someone who may or may not be an auditor: apps marked
/// for auditors only (the Audit Log) are listed for auditors only.
pub fn build_for(
    entries: Vec<(String, Entry)>,
    tiles: &BTreeMap<String, (u8, u8, u8)>,
    auditor: bool,
) -> Vec<App> {
    let mut seen_ids = HashSet::new();
    let mut seen_known = HashSet::new();
    let mut apps = Vec::new();
    let mut unknown = Vec::new();
    for (id, entry) in entries {
        // The first entry with an id wins (the person's own over the system's).
        if !seen_ids.insert(id.clone()) {
            continue;
        }
        if !entry.is_application || entry.no_display || entry.hidden || entry.terminal {
            continue;
        }
        if !entry.only_show_in.is_empty() && !entry.only_show_in.iter().any(|d| d == "Meridian") {
            continue;
        }
        if entry.not_show_in.iter().any(|d| d == "Meridian") {
            continue;
        }
        if entry.auditors_only && !auditor {
            continue;
        }
        let exec = parse_exec(&entry.exec);
        let program = program_name(&exec);
        if program.is_empty()
            || HIDDEN_PROGRAMS.contains(&program.as_str())
            || exec.iter().any(|a| a == "--server")
        {
            continue;
        }
        let mut aliases = vec![
            entry.name.clone(),
            entry.generic_name.clone(),
            program.clone(),
        ];
        aliases.extend(entry.keywords.iter().cloned());
        aliases.retain(|a| !a.is_empty());
        if let Some(known) = KNOWN.iter().find(|k| k.program == program) {
            // Extra entries that open something specific (VLC's "Open
            // DVD", with an address like dvd://) are not the app itself.
            if exec.iter().any(|a| a.contains("://")) {
                continue;
            }
            // One entry per known app (some ship several).
            if !seen_known.insert(known.name) {
                continue;
            }
            let rgb = tiles.get(known.tile).copied().unwrap_or((0x7D, 0x87, 0x96));
            let mut exec: Vec<String> = known.before.iter().map(|s| (*s).to_string()).collect();
            let mut original = exec_parts(&entry.exec);
            if !original.is_empty() {
                let program = original.remove(0);
                exec.push(program);
                exec.extend(known.after.iter().map(|s| (*s).to_string()));
                exec.extend(original);
            }
            apps.push(App {
                id,
                name: known.name.to_string(),
                aliases,
                category: known.category,
                tile: Tile {
                    symbol: known.symbol,
                    rgb,
                    dark_symbol: false,
                },
                tile_key: known.tile.to_string(),
                exec,
                own_icon: None,
                description: known_description(known.name).to_string(),
            });
        } else {
            unknown.push((id, entry, exec, aliases));
        }
    }
    // Unknown apps: colours handed out in a fixed order (by id), never one a
    // Meridian tile uses, never twice.
    unknown.sort_by(|a, b| a.0.cmp(&b.0));
    let used: HashSet<(u8, u8, u8)> = tiles.values().copied().collect();
    let mut colours = EXTRA_COLOURS.iter().copied().filter(|c| !used.contains(c));
    for (n, (id, entry, exec, aliases)) in unknown.into_iter().enumerate() {
        let rgb = colours.next().unwrap_or_else(|| generated_colour(n));
        let tile_key = id.trim_end_matches(".desktop").to_string();
        // Flathub apps start through `flatpak run`.
        let own_icon = (program_name(&exec) == "flatpak" && !entry.icon.is_empty())
            .then(|| entry.icon.clone());
        apps.push(App {
            id,
            name: entry.name.clone(),
            aliases,
            category: category_for(&entry.categories),
            tile: Tile {
                symbol: AppSymbol::Fallback,
                rgb,
                dark_symbol: false,
            },
            tile_key,
            exec,
            own_icon,
            description: description_of(&entry),
        });
    }
    apps.sort_by(|a, b| {
        (a.category, a.name.to_lowercase()).cmp(&(b.category, b.name.to_lowercase()))
    });
    apps
}

/// The line under the name for the apps Amana ships.
fn known_description(name: &str) -> &'static str {
    match name {
        "PDF Reader" => "Read PDF files",
        "Brave" => "Web browser",
        "VLC" => "Videos and music",
        "Shortcuts" => "Keyboard shortcuts",
        "Audit Log" => "What happened on this computer",
        "Appearance Studio" => "Themes, colors and icons",
        "Image Viewer" => "Look at pictures",
        "Contacts" => "People you can message",
        "Calculator" => "Add, subtract, multiply, divide",
        "Calendar" => "Your month and events",
        "App Center" => "Install and update apps",
        "Settings" => "Network, sound, display and more",
        "Task Manager" => "See and stop running programs",
        "Terminal" => "Type commands",
        _ => "",
    }
}

/// The line under the name for other apps: what kind of app it is
/// (`GenericName=`), else its own sentence (`Comment=`), cut to fit.
pub fn description_of(entry: &Entry) -> String {
    const MAX: usize = 48;
    let text = if entry.generic_name.is_empty() {
        entry.comment.trim()
    } else {
        entry.generic_name.trim()
    };
    if text.chars().count() <= MAX {
        return text.to_string();
    }
    let cut: String = text.chars().take(MAX - 1).collect();
    format!("{}\u{2026}", cut.trim_end())
}

/// More colours once the fixed list runs out: hues around the colour wheel,
/// dark enough for white symbols.
fn generated_colour(n: usize) -> (u8, u8, u8) {
    let hue = (n as f32 * 137.508) % 360.0; // golden angle: well spread
    let (s, l) = (0.55_f32, 0.38_f32);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match hue as u32 / 60 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (to(r), to(g), to(b))
}

/// Reads every desktop entry on the system and builds the app list.
pub fn load() -> Vec<App> {
    let (entries, tiles) = installed();
    let hidden = hidden_by_it();
    build_for(entries, &tiles, is_auditor())
        .into_iter()
        .filter(|a| !a.exec.first().is_some_and(|p| hidden.contains(&p.as_str())))
        .collect()
}

/// The programs IT has hidden on this organization computer (Terminal,
/// Appearance Studio). The system service refuses them anyway; this keeps
/// them out of the drawer and search.
fn hidden_by_it() -> Vec<&'static str> {
    use meridian_config::protected::{access, Access, ProtectedApp};
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    // Defaults and IT's policy only, as the system service reads them.
    let layers = meridian_config::settings::Layers::load(
        &meridian_config::settings::SettingsDirs::installed(false),
        purpose,
    );
    ProtectedApp::ALL
        .into_iter()
        .filter(|app| access(&layers, purpose, *app) == Access::Hidden)
        .map(|app| match app {
            ProtectedApp::Terminal => "meridian-terminal",
            ProtectedApp::AppearanceStudio => "meridian-appearance",
        })
        .collect()
}

type Tiles = BTreeMap<String, (u8, u8, u8)>;

/// Every desktop entry on the system, and the tile colours.
fn installed() -> (Vec<(String, Entry)>, Tiles) {
    let tokens = meridian_config::Tokens::installed_or_built_in();
    let tiles: BTreeMap<String, (u8, u8, u8)> = tokens
        .tiles
        .iter()
        .map(|(k, c)| (k.clone(), (c.r, c.g, c.b)))
        .collect();
    let mut files = Vec::new();
    for dir in entry_dirs() {
        entries_in(&dir, "", &mut files);
    }
    let entries = files
        .into_iter()
        .filter_map(|(id, path)| Some((id, parse_entry(&std::fs::read_to_string(path).ok()?))))
        .collect();
    (entries, tiles)
}

/// Every app, auditors-only ones included: for showing the tile of a
/// window that is already open (the window switcher), never for listing.
pub fn load_all() -> Vec<App> {
    let (entries, tiles) = installed();
    build_for(entries, &tiles, true)
}

/// An auditor on an organization computer (decision D32)? The group is
/// the one IT manages with `meridianctl auditor add NAME`.
pub fn is_auditor() -> bool {
    let (purpose, _) =
        meridian_config::read_purpose(std::path::Path::new(meridian_config::PURPOSE_FILE));
    if !purpose.is_organization() {
        return false;
    }
    let Ok(me) = std::env::var("USER") else {
        return false;
    };
    std::fs::read_to_string("/etc/group")
        .ok()
        .and_then(|text| {
            text.lines()
                .find(|l| l.starts_with("meridian-auditors:"))
                .map(|l| {
                    l.rsplit(':')
                        .next()
                        .unwrap_or("")
                        .split(',')
                        .any(|m| m == me)
                })
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, exec: &str, categories: &str) -> Entry {
        parse_entry(&format!(
            "[Desktop Entry]\nType=Application\nName={name}\nExec={exec}\nCategories={categories}\n"
        ))
    }

    fn tiles() -> BTreeMap<String, (u8, u8, u8)> {
        [
            ("mail", (0x0E, 0x8F, 0xB8)),
            ("pdf_reader", (0xB4, 0x23, 0x5A)),
            ("vlc", (0xF5, 0x9E, 0x0B)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }

    #[test]
    fn exec_lines_are_split_and_cleaned() {
        assert_eq!(
            parse_exec("vlc --started-from-file %U"),
            ["vlc", "--started-from-file"]
        );
        assert_eq!(
            parse_exec(r#""/opt/My App/run" --x "a b" %f"#),
            ["/opt/My App/run", "--x", "a b"]
        );
        assert_eq!(parse_exec("echo 100%%"), ["echo", "100%"]);
        assert_eq!(parse_exec(""), Vec::<String>::new());
    }

    #[test]
    fn entries_parse_only_their_group() {
        let e = parse_entry(
            "[Desktop Entry]\nType=Application\nName=VLC media player\nExec=vlc %U\nKeywords=video;music;\n\
             [Desktop Action new]\nName=New window\nExec=vlc --new\n",
        );
        assert_eq!(e.name, "VLC media player");
        assert_eq!(e.exec, "vlc %U");
        assert_eq!(e.keywords, ["video", "music"]);
    }

    #[test]
    fn known_apps_get_meridian_names_and_tiles() {
        let apps = build(
            vec![
                (
                    "qpdfview.desktop".into(),
                    entry(
                        "qpdfview",
                        "/usr/bin/qpdfview --unique %F",
                        "Office;Viewer;",
                    ),
                ),
                (
                    "vlc.desktop".into(),
                    entry(
                        "VLC media player",
                        "/usr/bin/vlc --started-from-file %U",
                        "AudioVideo;",
                    ),
                ),
            ],
            &tiles(),
        );
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].name, "PDF Reader");
        assert_eq!(apps[0].category, Category::Office);
        assert_eq!(apps[0].tile.rgb, (0xB4, 0x23, 0x5A));
        assert!(apps[0].aliases.contains(&"qpdfview".to_string()));
        assert_eq!(apps[1].name, "VLC");
        assert_eq!(
            apps[1].exec,
            [
                "env",
                "QT_QPA_PLATFORMTHEME=qt5ct",
                "/usr/bin/vlc",
                "--started-from-file"
            ]
        );
    }

    #[test]
    fn brave_is_told_to_use_wayland() {
        let apps = build(
            vec![(
                "brave-browser.desktop".into(),
                entry("Brave Web Browser", "/usr/bin/brave-browser-stable %U", ""),
            )],
            &tiles(),
        );
        assert_eq!(
            apps[0].exec,
            ["/usr/bin/brave-browser-stable", "--ozone-platform=wayland"]
        );
    }

    #[test]
    fn helpers_and_hidden_entries_are_skipped() {
        let mut hidden = entry("Hidden", "hidden", "");
        hidden.no_display = true;
        let mut term_app = entry("htop", "htop", "System;");
        term_app.terminal = true;
        let mut kde_only = entry("KDE thing", "kthing", "");
        kde_only.only_show_in = vec!["KDE".into()];
        let apps = build(
            vec![
                ("a.desktop".into(), hidden),
                ("b.desktop".into(), term_app),
                ("c.desktop".into(), kde_only),
                (
                    "d.desktop".into(),
                    entry("Install Debian", "install-debian", "System;"),
                ),
                (
                    "g.desktop".into(),
                    entry("Install Debian", "calamares-install-debian", "System;"),
                ),
                (
                    "vlc-opendvd.desktop".into(),
                    entry(
                        "VLC DVD",
                        "/usr/bin/vlc --started-from-file dvd://",
                        "AudioVideo;",
                    ),
                ),
                (
                    "e.desktop".into(),
                    entry("Qt6 Settings", "qt6ct", "Settings;"),
                ),
                (
                    "f.desktop".into(),
                    entry("Foot Server", "foot --server", "System;"),
                ),
            ],
            &tiles(),
        );
        assert!(apps.is_empty(), "{apps:?}");
    }

    #[test]
    fn the_persons_own_entry_wins_and_known_apps_appear_once() {
        let apps = build(
            vec![
                ("x.desktop".into(), entry("Mine", "mine", "Office;")),
                ("x.desktop".into(), entry("System one", "system", "Office;")),
                (
                    "meridian-terminal.desktop".into(),
                    entry("Terminal", "meridian-terminal", "System;"),
                ),
                (
                    "other-terminal.desktop".into(),
                    entry("Terminal", "meridian-terminal", "System;"),
                ),
                // foot's own entry is hidden: Terminal opens through
                // Meridian's launcher (Milestone 10).
                ("foot.desktop".into(), entry("Foot", "foot", "System;")),
            ],
            &tiles(),
        );
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Mine", "Terminal"]);
    }

    #[test]
    fn unknown_apps_get_a_category_and_unique_colours() {
        let entries: Vec<(String, Entry)> = (0..30)
            .map(|i| {
                (
                    format!("app{i:02}.desktop"),
                    entry(&format!("App {i}"), &format!("app{i}"), "Graphics;"),
                )
            })
            .collect();
        let apps = build(entries, &tiles());
        assert!(apps.iter().all(|a| a.category == Category::InternetMedia));
        let colours: HashSet<_> = apps.iter().map(|a| a.tile.rgb).collect();
        assert_eq!(colours.len(), 30, "colours repeat");
        assert!(!colours.contains(&(0x0E, 0x8F, 0xB8)));
        assert!(apps
            .iter()
            .all(|a| !meridian_icons::wants_dark_symbol(a.tile.rgb)));
    }

    #[test]
    fn categories_follow_the_blueprint_order() {
        let apps = build(
            vec![
                (
                    "t.desktop".into(),
                    entry("Terminal", "meridian-terminal", ""),
                ),
                ("m.desktop".into(), entry("Chat", "chat", "Chat;")),
                ("o.desktop".into(), entry("Writer", "writer", "Office;")),
            ],
            &tiles(),
        );
        let cats: Vec<Category> = apps.iter().map(|a| a.category).collect();
        assert_eq!(
            cats,
            [
                Category::Office,
                Category::Communication,
                Category::Administration
            ]
        );
        assert_eq!(category_for(&["Utility".to_string()]), Category::System);
    }

    #[test]
    fn the_audit_log_is_listed_for_auditors_only() {
        let mut log = entry("Audit Log", "meridian-audit-log", "System;");
        log.auditors_only = true;
        let names = |auditor| {
            build_for(
                vec![("meridian-audit-log.desktop".into(), log.clone())],
                &tiles(),
                auditor,
            )
            .into_iter()
            .map(|a| a.name)
            .collect::<Vec<_>>()
        };
        assert_eq!(names(true), vec!["Audit Log".to_string()]);
        assert!(names(false).is_empty());
        let parsed = parse_entry(
            "[Desktop Entry]\nType=Application\nName=A\nExec=a\nX-Meridian-Auditors-Only=true\n",
        );
        assert!(parsed.auditors_only);
    }

    #[test]
    fn the_line_under_an_apps_name() {
        let mut e = Entry {
            generic_name: "Web Browser".into(),
            comment: "Access the Internet".into(),
            ..Entry::default()
        };
        assert_eq!(description_of(&e), "Web Browser");
        e.generic_name.clear();
        assert_eq!(description_of(&e), "Access the Internet");
        e.comment = "A very long sentence about what this app does for the person using it".into();
        let line = description_of(&e);
        assert!(line.chars().count() <= 48 && line.ends_with('\u{2026}'));
        assert_eq!(known_description("Brave"), "Web browser");
        assert_eq!(known_description("Terminal"), "Type commands");
    }
}
