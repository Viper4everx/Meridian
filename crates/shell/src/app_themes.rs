//! Other apps' look (Milestone 10): when the look changes, Appearance
//! Studio writes the person's own GTK and Qt colour files, so Brave's
//! dialogs, VLC and the others follow the theme (apps opened afterwards;
//! open apps keep their colours until they restart). With an icon pack
//! other than Standard, it also writes a standard icon theme from the
//! pack (blueprint 7.2), which those apps use for app icons.
//!
//! Only files in the person's own folders are written:
//! `~/.config/gtk-3.0/gtk.css`, `~/.config/gtk-3.0/settings.ini`,
//! `~/.config/qt6ct/` and `~/.config/qt5ct/`, `~/.local/share/icons/`.

use std::path::{Path, PathBuf};

use meridian_config::appearance::{Appearance, Colors};
use meridian_config::Color;

/// The icon theme made from a pack.
pub const PACK_THEME: &str = "Meridian-Pack";
/// The size icons are written at.
const ICON_PX: u32 = 64;

const GTK_MARK: &str = "/* Written by Appearance Studio (Meridian). */";

/// The GTK colours for a look.
pub fn gtk_css(c: &Colors, light: bool) -> String {
    let base = if light {
        "resource:///org/gtk/libgtk/theme/Adwaita/gtk-contained.css"
    } else {
        "resource:///org/gtk/libgtk/theme/Adwaita/gtk-contained-dark.css"
    };
    format!(
        "{GTK_MARK}\n@import url(\"{base}\");\n\n\
         @define-color theme_bg_color {surface};\n\
         @define-color theme_base_color {surface_2};\n\
         @define-color theme_fg_color {text};\n\
         @define-color theme_text_color {text};\n\
         @define-color theme_selected_bg_color {accent};\n\
         @define-color theme_selected_fg_color {on_accent};\n\
         @define-color insensitive_fg_color {text_3};\n\
         @define-color borders {surface_3};\n\n\
         window, .background {{ background-color: {surface}; color: {text}; }}\n\
         headerbar, .titlebar {{ background-color: {title}; background-image: none; color: {title_text}; }}\n\
         *:selected, selection {{ background-color: {accent}; color: {on_accent}; }}\n\
         entry:focus, button:focus {{ outline-color: {accent}; border-color: {accent}; }}\n",
        surface = c.surface.hex(),
        surface_2 = c.surface_2.hex(),
        surface_3 = c.surface_3.hex(),
        text = c.text.hex(),
        text_3 = c.text_3.hex(),
        accent = c.accent.hex(),
        on_accent = c.on_accent.hex(),
        title = c.title_bar.hex(),
        title_text = c.title_text.hex(),
    )
}

/// The first line of the terminal settings Appearance Studio writes; a
/// file without it is the person's own and is left alone.
const FOOT_MARK: &str = "# Written by Appearance Studio (Meridian).";

/// `c` blended toward `other` by `t`, as foot writes colours (no `#`).
fn blend(c: meridian_config::Color, other: meridian_config::Color, t: f64) -> String {
    let [r, g, b] = c.mix(other, t);
    format!(
        "{:02x}{:02x}{:02x}",
        r.round() as u8,
        g.round() as u8,
        b.round() as u8
    )
}

/// The terminal's (foot) settings for a look: the whole-system themes
/// (D53) colour the terminal too. Its 16 colours come from the theme; it
/// keeps its own fixed-width font (the interface font would space letters
/// unevenly, seen in the VM test).
/// `opacity` (1.0 solid): see-through themes make the terminal
/// see-through too (D88), with the blur behind in blur themes.
pub fn foot_ini(c: &Colors, opacity: f64) -> String {
    let plain = |x: meridian_config::Color| blend(x, x, 0.0);
    // Bright colours lean toward the text colour (lighter on dark themes,
    // darker on light ones), so they stay readable.
    let bright = |x: meridian_config::Color| blend(x, c.text, 0.25);
    let cyan = blend(c.accent, c.green, 0.5);
    format!(
        "{FOOT_MARK}\n\
         [colors]\n\
         foreground={fg}\nbackground={bg}\n\
         selection-foreground={sel_fg}\nselection-background={sel_bg}\n\
         regular0={r0}\nregular1={r1}\nregular2={r2}\nregular3={r3}\n\
         regular4={r4}\nregular5={r5}\nregular6={cyan}\nregular7={r7}\n\
         bright0={b0}\nbright1={b1}\nbright2={b2}\nbright3={b3}\n\
         bright4={b4}\nbright5={b5}\nbright6={b6}\nbright7={b7}\n{alpha}",
        fg = plain(c.text),
        bg = plain(c.surface),
        sel_fg = plain(c.on_accent),
        sel_bg = plain(c.accent),
        r0 = plain(c.surface_3),
        r1 = plain(c.red),
        r2 = plain(c.green),
        r3 = plain(c.amber),
        r4 = plain(c.accent),
        r5 = plain(c.accent_2),
        r7 = plain(c.text_2),
        b0 = plain(c.text_3),
        b1 = bright(c.red),
        b2 = bright(c.green),
        b3 = bright(c.amber),
        b4 = bright(c.accent),
        b5 = bright(c.accent_2),
        b6 = blend(c.accent, c.green, 0.5),
        b7 = plain(c.text),
        alpha = if opacity < 1.0 {
            format!("alpha={:.2}\n", opacity.clamp(0.4, 1.0))
        } else {
            String::new()
        },
    )
}

/// The Qt colour scheme (qt5ct / qt6ct format) for a look.
pub fn qt_colors(c: &Colors) -> String {
    let h = |x: Color| format!("#ff{}", x.hex().trim_start_matches('#').to_lowercase());
    // Qt's roles in its fixed order (see image/.../qt6ct/colors/os.conf).
    let roles = |text: Color| {
        [
            text,
            c.surface_3,
            c.surface_3,
            c.surface,
            c.bar,
            c.surface_2,
            text,
            text,
            text,
            c.surface_2,
            c.surface,
            c.bar,
            c.accent,
            c.on_accent,
            c.accent,
            c.accent,
            c.surface,
            c.surface,
            c.bar,
            c.text,
            c.text_3,
            c.accent,
        ]
        .iter()
        .map(|x| h(*x))
        .collect::<Vec<_>>()
        .join(", ")
    };
    format!(
        "# Written by Appearance Studio (Meridian).\n[ColorScheme]\n\
         active_colors={}\ninactive_colors={}\ndisabled_colors={}\n",
        roles(c.text),
        roles(c.text),
        roles(c.text_3)
    )
}

/// Sets `key=value` in one section of an INI-style file's text, keeping
/// everything else.
pub fn set_ini(text: &str, section: &str, key: &str, value: &str) -> String {
    let mut out = Vec::new();
    let mut in_section = false;
    let mut done = false;
    let mut seen_section = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            if in_section && !done {
                out.push(format!("{key}={value}"));
                done = true;
            }
            in_section = trimmed == format!("[{section}]");
            seen_section |= in_section;
        } else if in_section && trimmed.split('=').next().map(str::trim) == Some(key) {
            if !done {
                out.push(format!("{key}={value}"));
                done = true;
            }
            continue;
        }
        out.push(line.to_string());
    }
    if !done {
        if !seen_section {
            out.push(format!("[{section}]"));
        }
        out.push(format!("{key}={value}"));
    }
    out.join("\n") + "\n"
}

/// The icon theme's description file.
pub fn index_theme() -> String {
    format!(
        "[Icon Theme]\nName={PACK_THEME}\nComment=Made by Appearance Studio from an icon pack\n\
         Inherits=Meridian,hicolor\nDirectories={ICON_PX}x{ICON_PX}/apps\n\n\
         [{ICON_PX}x{ICON_PX}/apps]\nSize={ICON_PX}\nContext=Applications\nType=Fixed\n"
    )
}

/// The names an app's icon may be asked for by: its desktop id and its
/// program (what desktop entries usually put in `Icon=`).
pub fn icon_names(app: &crate::apps::App) -> Vec<String> {
    let mut names = vec![app.id.trim_end_matches(".desktop").to_string()];
    if let Some(program) = app.exec.first() {
        let program = program.rsplit('/').next().unwrap_or(program).to_string();
        if !names.contains(&program) {
            names.push(program);
        }
    }
    names.retain(|n| {
        !n.is_empty()
            && n.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    });
    names
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)
}

/// Writes every file for `look`. Problems are returned, not fatal.
pub fn apply(look: &Appearance, apps: &[crate::apps::App]) -> Vec<String> {
    let Some(home) = home() else {
        return vec!["no home folder".into()];
    };
    let mut problems = Vec::new();
    let mut note = |r: std::io::Result<()>, what: &str| {
        if let Err(e) = r {
            problems.push(format!("{what}: {e}"));
        }
    };
    let c = &look.colors;
    let gtk = home.join(".config/gtk-3.0");
    // gtk.css: only replace a file Appearance Studio wrote (or none).
    let css = gtk.join("gtk.css");
    let ours = std::fs::read_to_string(&css)
        .map(|t| t.starts_with(GTK_MARK))
        .unwrap_or(true);
    if ours {
        note(write(&css, &gtk_css(c, look.light)), "GTK colours");
    }
    let settings = gtk.join("settings.ini");
    let old = std::fs::read_to_string(&settings).unwrap_or_default();
    let mut new = set_ini(
        &old,
        "Settings",
        "gtk-application-prefer-dark-theme",
        if look.light { "false" } else { "true" },
    );
    let icon_theme = if look.icon_pack == "standard" {
        "Meridian"
    } else {
        PACK_THEME
    };
    new = set_ini(&new, "Settings", "gtk-icon-theme-name", icon_theme);
    new = set_ini(
        &new,
        "Settings",
        "gtk-font-name",
        &format!("{} 10", look.font_family),
    );
    note(write(&settings, &new), "GTK settings");

    for qt in ["qt6ct", "qt5ct"] {
        let dir = home.join(".config").join(qt);
        let scheme = dir.join("colors/meridian.conf");
        note(write(&scheme, &qt_colors(c)), "Qt colours");
        let conf = dir.join(format!("{qt}.conf"));
        let old = std::fs::read_to_string(&conf).unwrap_or_default();
        let mut new = set_ini(
            &old,
            "Appearance",
            "color_scheme_path",
            &scheme.to_string_lossy(),
        );
        new = set_ini(&new, "Appearance", "custom_palette", "true");
        new = set_ini(&new, "Appearance", "icon_theme", icon_theme);
        note(write(&conf, &new), "Qt settings");
    }

    // The terminal (foot): only replace a file Appearance Studio wrote.
    let foot = home.join(".config/foot/foot.ini");
    let ours = std::fs::read_to_string(&foot)
        .map(|t| t.starts_with(FOOT_MARK))
        .unwrap_or(true);
    if ours {
        note(write(&foot, &foot_ini(c, look.panel_opacity)), "terminal colours");
    }

    // The icon theme from the pack.
    let theme = home.join(".local/share/icons").join(PACK_THEME);
    let _ = std::fs::remove_dir_all(&theme);
    if look.icon_pack != "standard" {
        note(
            write(&theme.join("index.theme"), &index_theme()),
            "icon theme",
        );
        let dir = theme.join(format!("{ICON_PX}x{ICON_PX}/apps"));
        for app in apps {
            // Flathub apps showing their own icons keep them in their
            // windows too.
            if look.flathub_own_icons && app.own_icon.is_some() {
                continue;
            }
            let rgba = crate::icon_packs::tile_rgba(&look.icon_pack, app, ICON_PX);
            let png = tiny_skia::IntSize::from_wh(ICON_PX, ICON_PX)
                .and_then(|size| {
                    // Straight colours to the premultiplied form PNG writing takes.
                    let mut px = rgba.clone();
                    for p in px.chunks_mut(4) {
                        let a = u16::from(p[3]);
                        for v in &mut p[..3] {
                            *v = ((u16::from(*v) * a + 127) / 255) as u8;
                        }
                    }
                    tiny_skia::Pixmap::from_vec(px, size)
                })
                .and_then(|p| p.encode_png().ok());
            let Some(png) = png else { continue };
            for name in icon_names(app) {
                let path = dir.join(format!("{name}.png"));
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                note(std::fs::write(path, &png), "icon");
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_colours_follow_the_theme() {
        let tokens = meridian_config::Tokens::built_in();
        let look = meridian_config::appearance::resolve(&tokens, |k| {
            (k == "theme").then(|| "executive_pro".to_string())
        });
        let ini = foot_ini(&look.colors, 1.0);
        assert!(ini.starts_with(FOOT_MARK));
        assert!(ini.contains("background=1b1f29"));
        assert!(ini.contains("regular4=3b82f6"));
        // The terminal keeps its own fixed-width font.
        assert!(!ini.contains("font="));
        assert_eq!(ini.lines().filter(|l| l.starts_with("regular")).count(), 8);
        assert_eq!(ini.lines().filter(|l| l.starts_with("bright")).count(), 8);
        // Solid themes: no see-through line; see-through ones get one.
        assert!(!ini.contains("alpha="));
        assert!(foot_ini(&look.colors, 0.8).contains("alpha=0.80"));
    }

    #[test]
    fn ini_values_are_replaced_or_added() {
        let text =
            "# hi\n[Settings]\ngtk-theme-name=Meridian\ngtk-icon-theme-name=Old\n[Other]\nx=1\n";
        let out = set_ini(text, "Settings", "gtk-icon-theme-name", "New");
        assert!(out.contains("gtk-icon-theme-name=New") && !out.contains("Old"));
        assert!(out.contains("gtk-theme-name=Meridian") && out.contains("[Other]\nx=1"));
        let added = set_ini(text, "Settings", "gtk-font-name", "Inter 10");
        let at = added.find("gtk-font-name").unwrap_or(0);
        assert!(at > 0 && at < added.find("[Other]").unwrap_or(0));
        assert_eq!(set_ini("", "Appearance", "a", "b"), "[Appearance]\na=b\n");
    }

    #[test]
    fn colour_files_carry_the_look() {
        let a = meridian_config::appearance::resolve(&meridian_config::Tokens::built_in(), |k| {
            (k == "theme").then(|| "cyberpunk".to_string())
        });
        let css = gtk_css(&a.colors, a.light);
        assert!(css.starts_with(GTK_MARK));
        assert!(css.contains(&a.colors.accent.hex()));
        assert!(css.contains("gtk-contained-dark.css"));
        let qt = qt_colors(&a.colors);
        // 22 roles per line.
        let line = qt
            .lines()
            .find(|l| l.starts_with("active_colors="))
            .unwrap_or("");
        assert_eq!(line.split(", ").count(), 22);
        assert!(index_theme().contains("Inherits=Meridian"));
    }
}
