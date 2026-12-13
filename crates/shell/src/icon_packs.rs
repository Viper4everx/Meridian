//! Icon packs (blueprint 7.2, Milestone 10): the three built-in packs
//! (Standard, Outline, Monochrome) and packs people upload.
//!
//! An uploaded pack is a folder of pictures named after the apps they
//! replace (`brave.png`, `calculator.svg`, `pdf-reader.png`). Each picture
//! is checked and redrawn into a fresh 128-pixel PNG kept in
//! `~/.local/share/meridian/icon-packs/NAME/`, named by the app's tile key;
//! nothing of the original file is kept. Apps without a picture keep their
//! standard tile.
//!
//! Safety (uploads are untrusted): PNG and SVG only, at most 1 MB each and
//! 200 files per pack; SVG files with scripts, event handlers, embedded web
//! content, links to other files or addresses, or entity definitions are
//! refused; the SVG reader used is pure Rust and never fetches anything.

use std::path::{Path, PathBuf};

use crate::apps::App;
use meridian_config::words::{t, tf};

/// Largest picture accepted.
pub const MAX_BYTES: u64 = 1024 * 1024;
/// Most pictures looked at in one folder.
pub const MAX_FILES: usize = 200;
/// The size pictures are redrawn at.
pub const STORED_PX: u32 = 128;

/// Why a picture was not used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skipped {
    NotAPicture,
    TooBig,
    NoSuchApp,
    Unsafe(&'static str),
    Unreadable,
}

impl Skipped {
    pub fn reason(&self) -> String {
        match self {
            Skipped::NotAPicture => t("not a PNG or SVG picture").into(),
            Skipped::TooBig => t("larger than 1 MB").into(),
            Skipped::NoSuchApp => t("no app has this name").into(),
            Skipped::Unsafe(what) => tf("refused for safety: {what}", &[("what", &what)]),
            Skipped::Unreadable => t("the picture could not be read").into(),
        }
    }
}

/// The names a picture may have for an app: its tile key (`pdf_reader`),
/// its name (`PDF Reader`), its program (`qpdfview`) and its desktop id
/// (`org.example.Viewer`), each compared without case, spaces, dashes or
/// underscores.
fn simple(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The app a picture is for, by the picture's file name without ending.
pub fn match_app<'a>(stem: &str, apps: &'a [App]) -> Option<&'a App> {
    let wanted = simple(stem);
    if wanted.is_empty() {
        return None;
    }
    apps.iter().find(|app| {
        let id = app.id.trim_end_matches(".desktop");
        let program = app.exec.first().map(String::as_str).unwrap_or("");
        let program = program.rsplit('/').next().unwrap_or(program);
        [app.tile_key.as_str(), app.name.as_str(), program, id]
            .iter()
            .any(|n| simple(n) == wanted)
    })
}

/// What in an SVG file is refused, if anything.
pub fn svg_danger(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    let squeezed: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
    if squeezed.contains("<script") {
        return Some(t("it contains a script"));
    }
    if squeezed.contains("javascript:") {
        return Some(t("it contains a script address"));
    }
    if squeezed.contains("<foreignobject") || squeezed.contains("<iframe") {
        return Some(t("it embeds web content"));
    }
    if squeezed.contains("<!entity") || squeezed.contains("<!doctype") {
        return Some(t("it defines entities"));
    }
    // Event handlers like onload= or onclick=: an attribute name starting
    // with "on", after a space, then "=" (spaces allowed around it).
    let bytes = lower.as_bytes();
    for (at, _) in lower.match_indices("on") {
        let after_space = at
            .checked_sub(1)
            .is_some_and(|b| bytes[b].is_ascii_whitespace() || bytes[b] == b'/');
        let rest = &lower[at + 2..];
        let name_len = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
        if after_space && name_len > 0 && rest[name_len..].trim_start().starts_with('=') {
            return Some(t("it contains event handlers"));
        }
    }
    // Links: only links inside the file itself (#id) are allowed.
    for marker in ["href=\"", "href='"] {
        for (i, _) in squeezed.match_indices(marker) {
            if !squeezed[i + marker.len()..].starts_with('#') {
                return Some(t("it links to other files or addresses"));
            }
        }
    }
    if squeezed.contains("url(") && !squeezed.contains("url(#") {
        return Some(t("it links to other files or addresses"));
    }
    None
}

/// Checks one picture and redraws it as a fresh square PNG.
pub fn sanitize(path: &Path) -> Result<Vec<u8>, Skipped> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext != "png" && ext != "svg" {
        return Err(Skipped::NotAPicture);
    }
    let meta = std::fs::symlink_metadata(path).map_err(|_| Skipped::Unreadable)?;
    if !meta.is_file() {
        return Err(Skipped::NotAPicture);
    }
    if meta.len() > MAX_BYTES {
        return Err(Skipped::TooBig);
    }
    let bytes = std::fs::read(path).map_err(|_| Skipped::Unreadable)?;
    let source = if ext == "png" {
        tiny_skia::Pixmap::decode_png(&bytes).map_err(|_| Skipped::Unreadable)?
    } else {
        let text = std::str::from_utf8(&bytes).map_err(|_| Skipped::Unreadable)?;
        if let Some(why) = svg_danger(text) {
            return Err(Skipped::Unsafe(why));
        }
        render_svg(text).ok_or(Skipped::Unreadable)?
    };
    let squared = fit(&source, STORED_PX).ok_or(Skipped::Unreadable)?;
    squared.encode_png().map_err(|_| Skipped::Unreadable)
}

fn render_svg(text: &str) -> Option<tiny_skia::Pixmap> {
    let options = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_str(text, &options).ok()?;
    let size = tree.size();
    let scale = STORED_PX as f32 / size.width().max(size.height()).max(1.0);
    let mut pixmap = tiny_skia::Pixmap::new(STORED_PX, STORED_PX)?;
    let dx = (STORED_PX as f32 - size.width() * scale) / 2.0;
    let dy = (STORED_PX as f32 - size.height() * scale) / 2.0;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, dx, dy),
        &mut pixmap.as_mut(),
    );
    Some(pixmap)
}

/// The picture scaled into a `px` square, centred, keeping its shape.
fn fit(source: &tiny_skia::Pixmap, px: u32) -> Option<tiny_skia::Pixmap> {
    let mut out = tiny_skia::Pixmap::new(px, px)?;
    let (w, h) = (source.width() as f32, source.height() as f32);
    let scale = px as f32 / w.max(h).max(1.0);
    let dx = (px as f32 - w * scale) / 2.0;
    let dy = (px as f32 - h * scale) / 2.0;
    out.draw_pixmap(
        0,
        0,
        source.as_ref(),
        &tiny_skia::PixmapPaint {
            quality: tiny_skia::FilterQuality::Bicubic,
            ..tiny_skia::PixmapPaint::default()
        },
        tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, dx, dy),
        None,
    );
    Some(out)
}

/// Where uploaded packs are kept.
pub fn packs_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/meridian/icon-packs"))
}

/// The uploaded packs, by name.
pub fn list() -> Vec<String> {
    let Some(dir) = packs_dir() else {
        return Vec::new();
    };
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| meridian_config::appearance::valid_pack_name(n))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// What an upload did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// (file name, app name)
    pub matched: Vec<(String, String)>,
    /// (file name, why)
    pub skipped: Vec<(String, String)>,
}

/// Makes pack `name` from the pictures in `folder`.
pub fn import(folder: &Path, name: &str, apps: &[App]) -> Result<Report, String> {
    if !meridian_config::appearance::valid_pack_name(name) {
        return Err(t("Give the pack a name: letters, digits, spaces, - and _").into());
    }
    let root = packs_dir().ok_or(t("no home folder"))?;
    let entries = std::fs::read_dir(folder).map_err(|e| tf("cannot open the folder: {e}", &[("e", &e)]))?;
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    files.sort();
    let mut report = Report::default();
    let mut pictures: Vec<(String, Vec<u8>)> = Vec::new();
    for path in files.into_iter().take(MAX_FILES) {
        let file = path
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        if file.starts_with('.') {
            continue;
        }
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let result = sanitize(&path).and_then(|png| {
            let app = match_app(&stem, apps).ok_or(Skipped::NoSuchApp)?;
            Ok((app, png))
        });
        match result {
            Ok((app, png)) => {
                if pictures.iter().any(|(k, _)| k == &app.tile_key) {
                    report.skipped.push((
                        file,
                        tf("another picture is already used for {v1}", &[("v1", &app.name)]),
                    ));
                    continue;
                }
                report.matched.push((file, app.name.clone()));
                pictures.push((app.tile_key.clone(), png));
            }
            Err(why) => report.skipped.push((file, why.reason())),
        }
    }
    if pictures.is_empty() {
        return Err(t("No picture matched an app, so no pack was made.").into());
    }
    let dir = root.join(name.trim());
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (key, png) in pictures {
        std::fs::write(dir.join(format!("{key}.png")), png).map_err(|e| e.to_string())?;
    }
    Ok(report)
}

/// Removes an uploaded pack.
pub fn delete(name: &str) -> Result<(), String> {
    if !meridian_config::appearance::valid_pack_name(name) {
        return Err(t("not a pack name").into());
    }
    let dir = packs_dir().ok_or("no home folder")?.join(name);
    std::fs::remove_dir_all(dir).map_err(|e| e.to_string())
}

/// An app's picture in a custom pack, as RGBA at `px`, if the pack has one.
pub fn custom_rgba(pack: &str, tile_key: &str, px: u32) -> Option<Vec<u8>> {
    if !meridian_config::appearance::valid_pack_name(pack) || tile_key.contains('/') {
        return None;
    }
    let path = packs_dir()?.join(pack).join(format!("{tile_key}.png"));
    let meta = std::fs::metadata(&path).ok()?;
    if meta.len() > MAX_BYTES {
        return None;
    }
    let source = tiny_skia::Pixmap::decode_png(&std::fs::read(path).ok()?).ok()?;
    let scaled = fit(&source, px)?;
    Some(
        scaled
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect(),
    )
}

/// The folders an app's own icon can be in: every data folder's
/// `icons/hicolor`, the Flathub ones included.
fn icon_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = crate::apps::entry_dirs()
        .into_iter()
        .filter_map(|d| d.parent().map(Path::to_path_buf))
        .collect();
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/flatpak/exports/share"));
    }
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share"));
    dirs.dedup();
    dirs.into_iter().map(|d| d.join("icons/hicolor")).collect()
}

/// Finds the file of icon `name` (biggest first; an SVG draws sharpest).
fn find_icon(name: &str) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name));
    }
    if name.is_empty() || name.contains('/') || name.contains("..") {
        return None;
    }
    let sizes = [
        "scalable", "512x512", "256x256", "128x128", "96x96", "64x64", "48x48",
    ];
    for dir in icon_dirs() {
        for size in sizes {
            for ext in ["svg", "png"] {
                let path = dir.join(size).join("apps").join(format!("{name}.{ext}"));
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }
    None
}

/// Own icons already read (name → the picture as PNG, or None if missing).
static OWN: std::sync::Mutex<Option<std::collections::HashMap<String, Option<Vec<u8>>>>> =
    std::sync::Mutex::new(None);

/// A Flathub app's own icon `name` as RGBA at `px`, if it can be found and
/// read safely (the same checks as uploaded packs).
pub fn own_rgba(name: &str, px: u32) -> Option<Vec<u8>> {
    let png = {
        let mut cache = OWN.lock().ok()?;
        let cache = cache.get_or_insert_with(Default::default);
        cache
            .entry(name.to_string())
            .or_insert_with(|| find_icon(name).and_then(|p| sanitize(&p).ok()))
            .clone()?
    };
    let source = tiny_skia::Pixmap::decode_png(&png).ok()?;
    let scaled = fit(&source, px)?;
    Some(
        scaled
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect(),
    )
}

/// An app's picture: its own icon for Flathub apps when `own_icons` is
/// on (Appearance Studio), otherwise its tile in pack `pack`.
pub fn app_rgba(pack: &str, own_icons: bool, app: &App, px: u32) -> Vec<u8> {
    if own_icons {
        if let Some(rgba) = app.own_icon.as_deref().and_then(|n| own_rgba(n, px)) {
            return rgba;
        }
    }
    tile_rgba(pack, app, px)
}

/// An app's tile in pack `pack` ("standard", "outline", "monochrome" or
/// "custom:NAME"), as RGBA at `px`.
pub fn tile_rgba(pack: &str, app: &App, px: u32) -> Vec<u8> {
    if let Some(name) = pack.strip_prefix("custom:") {
        if let Some(rgba) = custom_rgba(name, &app.tile_key, px) {
            return rgba;
        }
    }
    let built_in = meridian_icons::Pack::parse(pack);
    meridian_icons::tile_rgba_in(
        built_in,
        app.tile.symbol,
        app.tile.rgb,
        app.tile.dark_symbol,
        px,
    )
    .unwrap_or_else(|| vec![0; (px * px * 4) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{Category, Tile};

    fn app(key: &str, name: &str, program: &str) -> App {
        App {
            id: format!("{program}.desktop"),
            name: name.into(),
            aliases: Vec::new(),
            category: Category::System,
            tile: Tile {
                symbol: meridian_icons::AppSymbol::Fallback,
                rgb: (1, 2, 3),
                dark_symbol: false,
            },
            tile_key: key.into(),
            exec: vec![program.into()],
            own_icon: None,
        }
    }

    #[test]
    fn own_icons_fall_back_to_the_tile() {
        // Names that would reach outside the icon folders are refused.
        assert!(find_icon("../../etc/passwd").is_none());
        assert!(find_icon("a/b").is_none());
        assert!(find_icon("").is_none());
        // A Flathub app whose icon can't be found keeps its tile.
        let mut flathub = app("com.example.Missing", "Missing", "flatpak");
        flathub.own_icon = Some("com.example.Missing.NoSuchIcon".into());
        assert_eq!(
            app_rgba("standard", true, &flathub, 16),
            tile_rgba("standard", &flathub, 16)
        );
    }

    #[test]
    fn pictures_find_their_app_by_any_name() {
        let apps = [
            app("pdf_reader", "PDF Reader", "qpdfview"),
            app("brave", "Brave", "brave-browser"),
        ];
        for stem in ["pdf-reader", "PDF Reader", "pdf_reader", "qpdfview"] {
            assert_eq!(
                match_app(stem, &apps).map(|a| a.name.as_str()),
                Some("PDF Reader")
            );
        }
        assert_eq!(
            match_app("Brave-Browser", &apps).map(|a| a.name.as_str()),
            Some("Brave")
        );
        assert!(match_app("spreadsheets", &apps).is_none());
        assert!(match_app("", &apps).is_none());
    }

    #[test]
    fn dangerous_svg_is_refused() {
        let ok = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><defs><linearGradient id="g"/></defs><rect width="10" height="10" fill="url(#g)"/><use href="#g"/></svg>"##;
        assert_eq!(svg_danger(ok), None);
        for (bad, why) in [
            ("<svg><script>alert(1)</script></svg>", "script"),
            ("<svg onload=\"x()\"></svg>", "event"),
            ("<svg><rect ONCLICK = 'x'/></svg>", "event"),
            (
                "<svg><image href=\"http://example.com/a.png\"/></svg>",
                "links",
            ),
            (
                "<svg><image xlink:href='file:///etc/passwd'/></svg>",
                "links",
            ),
            ("<svg><foreignObject><iframe/></foreignObject></svg>", "web"),
            (
                "<!DOCTYPE svg [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><svg/>",
                "entit",
            ),
            (
                "<svg><rect style=\"fill:url(http://e.com/x)\"/></svg>",
                "links",
            ),
            ("<svg><a href=\"javascript:x()\"/></svg>", "script"),
        ] {
            let found = svg_danger(bad).unwrap_or("");
            assert!(found.contains(why), "{bad}: {found}");
        }
        // Words that merely contain "on" are fine.
        assert_eq!(
            svg_danger("<svg><polygon points=\"1\" stroke-linejoin=\"round\"/></svg>"),
            None
        );
    }

    #[test]
    fn uploads_are_checked_and_redrawn() {
        let dir = std::env::temp_dir().join(format!("meridian-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap_or_default();
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="red"/></svg>"#;
        std::fs::write(dir.join("brave.svg"), svg).unwrap_or_default();
        std::fs::write(dir.join("evil.svg"), "<svg><script/></svg>").unwrap_or_default();
        std::fs::write(dir.join("notes.txt"), "hello").unwrap_or_default();
        std::fs::write(dir.join("big.png"), vec![0u8; (MAX_BYTES + 1) as usize])
            .unwrap_or_default();
        let png = sanitize(&dir.join("brave.svg"));
        let Ok(png) = png else { panic!("{png:?}") };
        let back = tiny_skia::Pixmap::decode_png(&png).ok();
        assert_eq!(
            back.as_ref().map(|p| (p.width(), p.height())),
            Some((128, 128))
        );
        // A wide picture is centred: the top row is empty, the middle red.
        let p = back.unwrap_or_else(|| unreachable!());
        assert_eq!(p.pixel(64, 2).map(|c| c.alpha()), Some(0));
        assert_eq!(p.pixel(64, 64).map(|c| c.red()), Some(255));
        assert!(matches!(
            sanitize(&dir.join("evil.svg")),
            Err(Skipped::Unsafe(_))
        ));
        assert_eq!(sanitize(&dir.join("notes.txt")), Err(Skipped::NotAPicture));
        assert_eq!(sanitize(&dir.join("big.png")), Err(Skipped::TooBig));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
