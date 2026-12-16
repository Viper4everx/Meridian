//! Turns the templates in `image/live-build/` into a real live-build
//! configuration, filling in the distro name and the design-token colors.
//!
//! Templates use markers like `@DISTRO_NAME@`. Only markers we know are
//! replaced; anything else between `@` signs is left alone, because Debian's
//! live-build has markers of its own (for example `@KERNEL_LIVE@`).

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use anyhow::{bail, Context, Result};
use meridian_config::{Branding, Tokens};

use crate::art::Image;
use crate::settings::ImageSettings;

/// The list of markers and what each becomes.
pub struct Vars(Vec<(String, String)>);

impl Vars {
    pub fn new(branding: &Branding, tokens: &Tokens, image: &ImageSettings) -> Self {
        // The default theme (Grid Matte, D88) dresses everything the image
        // ships: other apps' colours, the boot splash, the installer.
        let dark = tokens.palette(meridian_config::appearance::DEFAULT_THEME);
        let title = dark.title_bar.unwrap_or(dark.surface_2);
        let title_text = meridian_config::appearance::readable_on(title);
        let pairs = [
            ("DISTRO_NAME", branding.name.clone()),
            ("DISTRO_SLUG", branding.slug.clone()),
            ("DEBIAN_RELEASE", image.debian_release.clone()),
            ("LIVE_USER", image.live.user.clone()),
            ("LIVE_FULL_NAME", image.live.full_name.clone()),
            ("BOOT_TIMEOUT", image.boot.timeout_seconds.to_string()),
            ("C_BAR", dark.bar.hex()),
            ("C_SURFACE", dark.surface.hex()),
            ("C_SURFACE_2", dark.surface_2.hex()),
            ("C_SURFACE_3", dark.surface_3.hex()),
            ("C_TEXT", dark.text.hex()),
            ("C_TEXT_2", dark.text_2.hex()),
            ("C_TEXT_3", dark.text_3.hex()),
            ("C_ACCENT", dark.accent.hex()),
            ("C_RED", dark.red.hex()),
            ("C_TITLE", title.hex()),
            ("C_TITLE_TEXT", title_text.hex()),
            ("C_WALL_EDGE", tokens.wallpaper.edge.hex()),
            // The boot splash wants colors as three numbers from 0 to 1.
            ("C_BAR_FLOAT", floats(dark.bar)),
            ("C_TEXT_FLOAT", floats(dark.text)),
            ("C_TEXT_3_FLOAT", floats(dark.text_3)),
            ("WINDOW_RADIUS", tokens.window.radius_px.to_string()),
            ("WINDOW_BORDER", tokens.window.border_px.to_string()),
        ];
        // Some file formats want colors without the leading "#". For every
        // `@C_NAME@` marker there is a matching `@H_NAME@` with bare digits.
        let bare: Vec<(String, String)> = pairs
            .iter()
            .filter_map(|(key, value)| {
                let name = key.strip_prefix("C_")?;
                let digits = value.strip_prefix('#')?;
                Some((format!("@H_{name}@"), digits.to_lowercase()))
            })
            .collect();
        Self(
            pairs
                .into_iter()
                .map(|(key, value)| (format!("@{key}@"), value))
                .chain(bare)
                .collect(),
        )
    }

    /// Replaces every known marker in `text`.
    pub fn fill(&self, text: &str) -> String {
        self.0
            .iter()
            .fold(text.to_owned(), |text, (marker, value)| {
                text.replace(marker, value)
            })
    }
}

fn floats(color: meridian_config::Color) -> String {
    let part = |value: u8| format!("{:.3}", f64::from(value) / 255.0);
    format!("{}, {}, {}", part(color.r), part(color.g), part(color.b))
}

/// Copies a folder, filling markers in every text file. Programs and pictures
/// are copied untouched, and files keep their permissions (hooks must stay
/// runnable).
pub fn copy_tree(from: &Path, to: &Path, vars: Option<&Vars>) -> Result<()> {
    fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    let entries = fs::read_dir(from).with_context(|| format!("reading {}", from.display()))?;
    for entry in entries {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(&source, &target, vars)?;
        } else if kind.is_symlink() {
            // A link (used to switch systemd services on) is copied as a link.
            let destination = fs::read_link(&source)?;
            if target.symlink_metadata().is_ok() {
                fs::remove_file(&target)?;
            }
            symlink(&destination, &target)
                .with_context(|| format!("linking {}", target.display()))?;
        } else {
            let bytes =
                fs::read(&source).with_context(|| format!("reading {}", source.display()))?;
            // Rust concept: `match` on a `Result` handles both outcomes. Text
            // files get their markers filled; anything else is copied as is.
            let output = match (vars, String::from_utf8(bytes)) {
                (Some(vars), Ok(text)) => vars.fill(&text).into_bytes(),
                (None, Ok(text)) => text.into_bytes(),
                (_, Err(not_text)) => not_text.into_bytes(),
            };
            fs::write(&target, output).with_context(|| format!("writing {}", target.display()))?;
            fs::set_permissions(&target, fs::metadata(&source)?.permissions())?;
        }
    }
    Ok(())
}

/// Programs built from this repository, and where each goes in the image.
pub const PROGRAMS: &[(&str, &str)] = &[
    ("meridian-comp", "usr/bin/meridian-comp"),
    ("meridian-greeter", "usr/bin/meridian-greeter"),
    ("meridian-session", "usr/bin/meridian-session"),
    ("meridian-shell", "usr/bin/meridian-shell"),
    ("meridian-nexus", "usr/bin/meridian-nexus"),
    // The expanded Messages window and its test-data helper (Milestone 12).
    ("meridian-messages", "usr/bin/meridian-messages"),
    ("meridian-shortcuts", "usr/bin/meridian-shortcuts"),
    ("meridian-audit-log", "usr/bin/meridian-audit-log"),
    ("meridian-terminal", "usr/bin/meridian-terminal"),
    ("meridian-appearance", "usr/bin/meridian-appearance"),
    ("meridian-image-viewer", "usr/bin/meridian-image-viewer"),
    ("meridian-calculator", "usr/bin/meridian-calculator"),
    ("meridian-contacts", "usr/bin/meridian-contacts"),
    ("meridian-calendar", "usr/bin/meridian-calendar"),
    ("meridian-settings", "usr/bin/meridian-settings"),
    ("meridian-app-center", "usr/bin/meridian-app-center"),
    ("live-persistence-setup", "usr/sbin/live-persistence-setup"),
    ("meridian-daemon", "usr/bin/meridian-daemon"),
    ("meridian-portal", "usr/bin/meridian-portal"),
    ("meridianctl", "usr/bin/meridianctl"),
    (
        "meridian-mock-logserver",
        "usr/libexec/meridian-mock-logserver",
    ),
    // The password keyring (D72): oo7, written in Rust, built from its
    // published source (pinned in crates/keyring).
    ("oo7-daemon", "usr/libexec/oo7-daemon"),
    // Its password window service (Meridian's own).
    (
        "meridian-keyring-prompter",
        "usr/bin/meridian-keyring-prompter",
    ),
    ("oo7-daemon-login", "usr/libexec/oo7-daemon-login"),
    (
        "libpam_oo7.so",
        "usr/lib/x86_64-linux-gnu/security/pam_oo7.so",
    ),
];

/// The Cargo packages that produce [`PROGRAMS`].
pub const PACKAGES: &[&str] = &[
    "meridian-comp",
    "meridian-greeter",
    "meridian-session",
    "meridian-shell",
    "meridian-apps",
    "live-tools",
    "meridian-daemon",
    "meridian-portal",
    "oo7-daemon",
    "oo7-pam",
    "meridian-keyring",
];

/// Where things live inside the repository.
pub struct Repo<'a> {
    pub root: &'a Path,
}

/// Builds the complete live-build `config/` folder at `config_dir`.
/// Test ISOs only (`--test-media`): the 20-second test song and film clip
/// from system/test-media go into every new person's Music and Videos
/// (copied from /etc/skel when the account is made), so the media player
/// can be tried without files or internet.
pub fn add_test_media(root: &Path, config_dir: &Path) -> Result<()> {
    let skel = config_dir.join("includes.chroot/etc/skel");
    for entry in fs::read_dir(root.join("system/test-media"))? {
        let path = entry?.path();
        let Some(name) = path.file_name() else { continue };
        let folder = match path.extension().and_then(|e| e.to_str()) {
            Some("ogg" | "mp3" | "flac" | "opus") => "Music",
            Some("mp4" | "mkv" | "webm") => "Videos",
            _ => continue,
        };
        let dir = skel.join(folder);
        fs::create_dir_all(&dir)?;
        fs::copy(&path, dir.join(name))
            .with_context(|| format!("copying {}", path.display()))?;
    }
    Ok(())
}

pub fn render(
    repo: &Repo<'_>,
    config_dir: &Path,
    branding: &Branding,
    tokens: &Tokens,
    image: &ImageSettings,
    programs: Option<&Path>,
) -> Result<()> {
    if config_dir.exists() {
        fs::remove_dir_all(config_dir)
            .with_context(|| format!("clearing {}", config_dir.display()))?;
    }
    let vars = Vars::new(branding, tokens, image);

    // 1. The templates.
    copy_tree(&repo.root.join("image/live-build"), config_dir, Some(&vars))?;

    // 2. Meridian's default settings and the (empty) IT policy folder.
    let chroot = config_dir.join("includes.chroot");
    copy_tree(
        &repo.root.join("system/defaults"),
        &chroot.join("etc/meridian/defaults"),
        None,
    )?;
    copy_tree(
        &repo.root.join("system/policy"),
        &chroot.join("etc/meridian/policy"),
        None,
    )?;
    let share = chroot.join("usr/share/meridian");
    fs::create_dir_all(&share)?;
    fs::copy(
        repo.root.join("theme/tokens.toml"),
        share.join("tokens.toml"),
    )?;
    // Amana's words in other languages (D101): one file per language.
    copy_tree(&repo.root.join("system/lang"), &share.join("lang"), None)?;
    // The firewall rules (Milestone 16, D50), loaded by nftables.service,
    // and the folder where IT adds rules on organization computers.
    fs::copy(
        repo.root.join("system/firewall/nftables.conf"),
        chroot.join("etc/nftables.conf"),
    )?;
    let it_rules = chroot.join("etc/meridian/firewall.d");
    fs::create_dir_all(&it_rules)?;
    fs::copy(
        repo.root
            .join("system/firewall/example-it-rule.nft.example"),
        it_rules.join("example-it-rule.nft.example"),
    )?;
    // Automatic security updates (Milestone 16, D50); never a restart by
    // itself.
    copy_tree(
        &repo.root.join("system/apt"),
        &chroot.join("etc/apt/apt.conf.d"),
        None,
    )?;
    // App Center's one app source (Milestone 15, D46).
    fs::copy(
        repo.root.join("system/flatpak/flathub.flatpakrepo"),
        share.join("flathub.flatpakrepo"),
    )?;

    // 3. Generated pictures.
    let wall = tokens.wallpaper;
    let dark = &tokens.dark;
    let branding_dir = chroot.join("usr/share/os-branding");
    Image::radial(2560, 1440, wall.center, wall.edge).save(&branding_dir.join("wallpaper.png"))?;

    let grub = config_dir.join("bootloaders/grub-pc");
    Image::radial(1024, 768, wall.center, wall.edge).save(&grub.join("splash.png"))?;
    // The highlighted boot-menu row: a stronger background with the 2 px
    // accent bar on its left edge, like Meridian's menus.
    let theme = grub.join("live-theme");
    Image::solid(tokens.menu.highlight_bar_px, 4, dark.accent, 255)
        .save(&theme.join("select_w.png"))?;
    Image::solid(4, 4, dark.bar, 150).save(&theme.join("select_c.png"))?;
    Image::solid(4, 4, dark.bar, 150).save(&theme.join("select_e.png"))?;

    // The Amana logo (your design): silver (Navy's title-bar colour)
    // brightening to white, for contrast on the navy screens (your choice,
    // D44). The boot screen gets the pixel style; the sign-in screen and the
    // installer the clean logo.
    let white = meridian_config::Color::new(0xFF, 0xFF, 0xFF);
    // The silver is kept as it was when Navy was the default (D88).
    let silver = meridian_config::Color::new(0xD5, 0xDB, 0xE5);
    let bright = {
        let c = silver.mix(white, 0.7);
        meridian_config::Color::new(c[0] as u8, c[1] as u8, c[2] as u8)
    };
    let logo_colors = [silver, bright, white];
    let logo_dir = repo.root.join("theme/logo");
    Image::logo(&logo_dir.join("amana-logo.png"), logo_colors, 4)?
        .save(&chroot.join("usr/share/plymouth/themes/os-splash/logo.png"))?;
    // The sign-in screen: the clean logo with the name.
    Image::logo(&logo_dir.join("amana-logo.png"), logo_colors, 1)?
        .save(&branding_dir.join("logo.png"))?;
    let installer = chroot.join("etc/calamares/branding/os");
    Image::logo(&logo_dir.join("amana-mark.png"), logo_colors, 1)?
        .save(&installer.join("logo.png"))?;
    Image::radial(800, 300, wall.center, wall.edge).save(&installer.join("welcome.png"))?;

    // 3a. The wallpapers (decision D34), at 1080p and 4K, with previews.
    crate::wallpapers::write_all(&chroot.join("usr/share/backgrounds/meridian"))?;

    // 3b. The "Meridian" icon theme: app tiles under the names the apps'
    //     own desktop entries ask for, so every app's window and entry shows
    //     Meridian's tile.
    write_icon_theme(&chroot.join("usr/share/icons/Meridian"), tokens)?;

    // 4. Meridian's session files: systemd services, the lock screen's
    //    password-check settings, and session-wide settings.
    copy_tree(
        &repo.root.join("system/systemd/user"),
        &chroot.join("usr/lib/systemd/user"),
        None,
    )?;
    copy_tree(
        &repo.root.join("system/pam.d"),
        &chroot.join("etc/pam.d"),
        None,
    )?;
    copy_tree(
        &repo.root.join("system/environment.d"),
        &chroot.join("usr/lib/environment.d"),
        None,
    )?;
    // The background services (Milestone 3): system services, who may use
    // them on D-Bus, and the administrator-password rules for them.
    copy_tree(
        &repo.root.join("system/systemd/system"),
        &chroot.join("usr/lib/systemd/system"),
        None,
    )?;
    copy_tree(
        &repo.root.join("system/dbus-1"),
        &chroot.join("usr/share/dbus-1"),
        None,
    )?;
    // Which portal backend answers apps' requests (screenshots, Milestone 9).
    copy_tree(
        &repo.root.join("system/xdg-desktop-portal"),
        &chroot.join("usr/share/xdg-desktop-portal"),
        None,
    )?;
    copy_tree(
        &repo.root.join("system/polkit/actions"),
        &chroot.join("usr/share/polkit-1/actions"),
        None,
    )?;
    // Who counts as "administrator" for which action (auditors, D32).
    copy_tree(
        &repo.root.join("system/polkit/rules.d"),
        &chroot.join("usr/share/polkit-1/rules.d"),
        None,
    )?;

    // 5. The programs, compiled for Debian.
    if let Some(dir) = programs {
        for (name, target) in PROGRAMS {
            let from = dir.join(name);
            let to = chroot.join(target);
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&from, &to).with_context(|| format!("copying {}", from.display()))?;
        }
    }

    check_no_stray_name(config_dir, branding)?;
    Ok(())
}

/// Icon names (from the apps' desktop entries) and the tile each gets.
/// `None` as the tile key: the neutral fallback colour.
const THEME_ICONS: &[(&str, meridian_icons::AppSymbol, Option<&str>)] = &[
    (
        "qpdfview",
        meridian_icons::AppSymbol::Document,
        Some("pdf_reader"),
    ),
    (
        "net.waterfox.waterfox",
        meridian_icons::AppSymbol::Globe,
        Some("waterfox"),
    ),
    ("vlc", meridian_icons::AppSymbol::Play, Some("vlc")),
    // Amana's media player (D105): VLC's play tile, which it replaces.
    (
        "meridian-media-player",
        meridian_icons::AppSymbol::Play,
        Some("vlc"),
    ),
    (
        "qps",
        meridian_icons::AppSymbol::Activity,
        Some("task_manager"),
    ),
    (
        "meridian-shortcuts",
        meridian_icons::AppSymbol::Keyboard,
        Some("shortcuts"),
    ),
    (
        "meridian-audit-log",
        meridian_icons::AppSymbol::Shield,
        Some("audit_log"),
    ),
    (
        "meridian-appearance",
        meridian_icons::AppSymbol::Palette,
        Some("appearance"),
    ),
    (
        "meridian-image-viewer",
        meridian_icons::AppSymbol::Picture,
        Some("image_viewer"),
    ),
    (
        "meridian-contacts",
        meridian_icons::AppSymbol::Person,
        Some("contacts"),
    ),
    (
        "meridian-calculator",
        meridian_icons::AppSymbol::Calculator,
        Some("calculator"),
    ),
    (
        "meridian-calendar",
        meridian_icons::AppSymbol::Calendar,
        Some("calendar"),
    ),
    (
        "meridian-settings",
        meridian_icons::AppSymbol::Sliders,
        Some("settings"),
    ),
    (
        "meridian-app-center",
        meridian_icons::AppSymbol::Bag,
        Some("app_center"),
    ),
    ("foot", meridian_icons::AppSymbol::Prompt, Some("terminal")),
    // Meridian's fallback for apps without an icon of their own.
    (
        "application-x-executable",
        meridian_icons::AppSymbol::Fallback,
        None,
    ),
    (
        "application-default-icon",
        meridian_icons::AppSymbol::Fallback,
        None,
    ),
];

/// Folder names in the freedesktop icon naming standard; all get Meridian's
/// folder.
const FOLDER_ICONS: [&str; 9] = [
    "folder",
    "folder-documents",
    "folder-pictures",
    "folder-music",
    "folder-download",
    "folder-videos",
    "user-home",
    "inode-directory",
    "folder-open",
];

/// File types in the freedesktop icon naming standard (the generic names
/// apps fall back to, and the common exact ones).
const FILE_ICONS: &[(meridian_icons::FileKind, &[&str])] = {
    use meridian_icons::FileKind::*;
    &[
        (
            Sheet,
            &[
                "x-office-spreadsheet",
                "application-vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                "application-vnd.ms-excel",
                "application-vnd.oasis.opendocument.spreadsheet",
                "text-csv",
            ],
        ),
        (
            Document,
            &[
                "x-office-document",
                "application-vnd.openxmlformats-officedocument.wordprocessingml.document",
                "application-msword",
                "application-vnd.oasis.opendocument.text",
                "application-rtf",
            ],
        ),
        (
            Slides,
            &[
                "x-office-presentation",
                "application-vnd.openxmlformats-officedocument.presentationml.presentation",
                "application-vnd.ms-powerpoint",
                "application-vnd.oasis.opendocument.presentation",
            ],
        ),
        (Pdf, &["application-pdf"]),
        (Image, &["image-x-generic"]),
        (Audio, &["audio-x-generic"]),
        (Video, &["video-x-generic"]),
        (
            Archive,
            &[
                "package-x-generic",
                "application-zip",
                "application-x-compressed-tar",
            ],
        ),
        (Text, &["text-x-generic", "text-plain"]),
        (Other, &["application-x-generic", "unknown"]),
    ]
};

/// Saves straight RGBA pixels as a PNG.
fn save_rgba(path: &Path, px: u32, pixels: &[u8]) -> Result<()> {
    image::RgbaImage::from_raw(px, px, pixels.to_vec())
        .context("wrong number of pixels")?
        .save(path)
        .with_context(|| format!("saving {}", path.display()))
}

/// Sizes of the icon theme, in pixels.
const THEME_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

/// The neutral colour of the fallback tile (not any app's colour).
const FALLBACK_TILE: (u8, u8, u8) = (0x5B, 0x62, 0x70);

fn write_icon_theme(dir: &Path, tokens: &Tokens) -> Result<()> {
    let mut directories = Vec::new();
    for px in THEME_SIZES {
        let sub = format!("{px}x{px}/apps");
        let folder = dir.join(&sub);
        fs::create_dir_all(&folder)?;
        for (name, symbol, key) in THEME_ICONS {
            let rgb = match key {
                Some(key) => tokens
                    .tiles
                    .get(*key)
                    .map(|c| (c.r, c.g, c.b))
                    .with_context(|| format!("no tile colour \"{key}\" in tokens"))?,
                None => FALLBACK_TILE,
            };
            let tile = meridian_icons::tile(*symbol, rgb, false, px)
                .with_context(|| format!("drawing {name} at {px}px"))?;
            tile.save_png(folder.join(format!("{name}.png")))
                .with_context(|| format!("saving {name}.png"))?;
        }
        directories.push((sub, px, "Applications"));

        // Folders and files for other programs' file windows (Milestone 11):
        // the same purple folder and typed pages as Nexus.
        let sub = format!("{px}x{px}/places");
        let folder = dir.join(&sub);
        fs::create_dir_all(&folder)?;
        let c = |c: meridian_config::Color| (c.r, c.g, c.b);
        let pixels = meridian_icons::folder_rgba(px, c(tokens.folder.top), c(tokens.folder.bottom));
        for name in FOLDER_ICONS {
            save_rgba(&folder.join(format!("{name}.png")), px, &pixels)?;
        }
        directories.push((sub, px, "Places"));
        let sub = format!("{px}x{px}/mimetypes");
        let folder = dir.join(&sub);
        fs::create_dir_all(&folder)?;
        for (kind, names) in FILE_ICONS {
            let pixels = meridian_icons::file_icon_rgba(*kind, px)
                .with_context(|| format!("drawing a file icon at {px}px"))?;
            for name in *names {
                save_rgba(&folder.join(format!("{name}.png")), px, &pixels)?;
            }
        }
        directories.push((sub, px, "MimeTypes"));
    }
    let mut index = String::from(
        "[Icon Theme]\nName=Meridian\nComment=Meridian's app tiles, folders and files\nInherits=hicolor\n",
    );
    let names: Vec<&str> = directories.iter().map(|(s, _, _)| s.as_str()).collect();
    index.push_str(&format!("Directories={}\n", names.join(",")));
    for (sub, px, context) in &directories {
        index.push_str(&format!(
            "\n[{sub}]\nSize={px}\nContext={context}\nType=Fixed\n"
        ));
    }
    fs::write(dir.join("index.theme"), index)?;
    Ok(())
}

/// Guards the "one place" rule: no template may spell out the distro name or
/// leave one of our markers unfilled.
pub fn check_templates(repo: &Repo<'_>, branding: &Branding) -> Result<()> {
    let mut problems = Vec::new();
    scan(&repo.root.join("image/live-build"), &mut |path, text| {
        if text.contains(&branding.name) || text.contains(&branding.slug) {
            problems.push(format!(
                "{} spells out the distro name; use @DISTRO_NAME@ or @DISTRO_SLUG@",
                path.display()
            ));
        }
    })?;
    if !problems.is_empty() {
        bail!("{}", problems.join("\n"));
    }
    Ok(())
}

fn check_no_stray_name(config_dir: &Path, _branding: &Branding) -> Result<()> {
    let mut problems = Vec::new();
    scan(config_dir, &mut |path, text| {
        for marker in [
            "@DISTRO_",
            "@C_",
            "@LIVE_USER@",
            "@LIVE_FULL_NAME@",
            "@BOOT_TIMEOUT@",
        ] {
            if text.contains(marker) {
                problems.push(format!("{} still contains {marker}", path.display()));
            }
        }
    })?;
    if !problems.is_empty() {
        bail!("unfilled markers:\n{}", problems.join("\n"));
    }
    Ok(())
}

/// Calls `visit` for every text file under `dir`.
fn scan(dir: &Path, visit: &mut dyn FnMut(&Path, &str)) -> Result<()> {
    for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            scan(&path, visit)?;
        } else if kind.is_file() {
            if let Ok(text) = fs::read_to_string(&path) {
                visit(&path, &text);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{BootSettings, LiveSettings};

    fn vars() -> Result<Vars> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let tokens = Tokens::load(&root.join("theme/tokens.toml"))?;
        let branding = Branding::parse("name = \"Test OS\"\nslug = \"test-os\"\n")?;
        let image = ImageSettings {
            debian_release: "trixie".into(),
            live: LiveSettings {
                user: "amina".into(),
                full_name: "Amina".into(),
            },
            boot: BootSettings { timeout_seconds: 8 },
        };
        Ok(Vars::new(&branding, &tokens, &image))
    }

    #[test]
    fn fills_known_markers() -> Result<()> {
        let vars = vars()?;
        assert_eq!(vars.fill("Try @DISTRO_NAME@"), "Try Test OS");
        assert_eq!(vars.fill("@DISTRO_SLUG@.iso"), "test-os.iso");
        // The default theme's colours (Grid Matte, D88).
        assert_eq!(vars.fill("color=@C_ACCENT@"), "color=#22D3EE");
        assert_eq!(vars.fill("(@C_TEXT_FLOAT@)"), "(0.945, 0.961, 0.976)");
        assert_eq!(vars.fill("#ff@H_ACCENT@"), "#ff22d3ee");
        // Dark title bars with white text.
        assert_eq!(vars.fill("@C_TITLE@"), "#151820");
        assert_eq!(vars.fill("@C_TITLE_TEXT@"), "#FFFFFF");
        Ok(())
    }

    #[test]
    fn leaves_live_build_markers_alone() -> Result<()> {
        let vars = vars()?;
        let line = "linux @KERNEL_LIVE@ @APPEND_LIVE@";
        assert_eq!(vars.fill(line), line);
        Ok(())
    }

    #[test]
    fn similar_markers_do_not_clash() -> Result<()> {
        // @C_SURFACE@ must not eat the start of @C_SURFACE_2@.
        let vars = vars()?;
        assert_eq!(vars.fill("@C_SURFACE_2@ @C_SURFACE@"), "#101217 #13161C");
        assert_eq!(vars.fill("@C_TEXT_3@ @C_TEXT@"), "#94A3B8 #F1F5F9");
        assert_eq!(vars.fill("@C_TITLE_TEXT@ @C_TITLE@"), "#FFFFFF #151820");
        Ok(())
    }

    #[test]
    fn copy_tree_fills_text_and_keeps_binary() -> Result<()> {
        let vars = vars()?;
        let base = std::env::temp_dir().join(format!("xtask-test-{}", std::process::id()));
        let (from, to) = (base.join("from"), base.join("to"));
        fs::create_dir_all(from.join("sub"))?;
        fs::write(from.join("sub/a.txt"), "Hello @DISTRO_NAME@")?;
        fs::write(from.join("b.bin"), [0xFF, 0x00, 0xFE])?;
        copy_tree(&from, &to, Some(&vars))?;
        assert_eq!(fs::read_to_string(to.join("sub/a.txt"))?, "Hello Test OS");
        assert_eq!(fs::read(to.join("b.bin"))?, [0xFF, 0x00, 0xFE]);
        fs::remove_dir_all(&base)?;
        Ok(())
    }
}
