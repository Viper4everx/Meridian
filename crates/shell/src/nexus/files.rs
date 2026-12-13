//! Files and folders for Nexus (Milestone 11): listing a folder, what kind of
//! file something is, sizes, safe new names, copying and moving.
//!
//! Plain logic with tests; the Nexus window (`meridian-nexus`) draws it.

use std::cmp::Ordering;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use meridian_config::words::{t, tf};

/// What a file is, for its icon and type label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Folder,
    Image,
    Pdf,
    Document,
    Spreadsheet,
    Presentation,
    Text,
    Audio,
    Video,
    Archive,
    Other,
}

impl Kind {
    /// Pictures Nexus can show a real thumbnail of.
    pub fn has_thumbnail(self) -> bool {
        self == Kind::Image
    }

    /// The kind's name in Properties ("PDF document").
    pub fn describe(self) -> &'static str {
        match self {
            Kind::Folder => t("Folder"),
            Kind::Image => t("Picture"),
            Kind::Pdf => t("PDF document"),
            Kind::Document => t("Document"),
            Kind::Spreadsheet => t("Spreadsheet"),
            Kind::Presentation => t("Presentation"),
            Kind::Text => t("Text"),
            Kind::Audio => t("Sound"),
            Kind::Video => t("Video"),
            Kind::Archive => t("Archive"),
            Kind::Other => t("File"),
        }
    }
}

/// What a file is, as the list's Kind column says it (D95, as in your
/// theme pictures): "PNG Image", "Plain Text", "Markdown"...; the general
/// kind for anything else.
pub fn kind_label(name: &str, is_dir: bool) -> String {
    if is_dir {
        return t("Folder").into();
    }
    let ext = extension(name);
    let named = match ext.as_str() {
        "md" | "markdown" => t("Markdown"),
        "txt" | "text" => t("Plain Text"),
        "png" => t("PNG Image"),
        "jpg" | "jpeg" => t("JPEG Image"),
        "gif" => t("GIF Image"),
        "webp" => "WebP Image",
        "svg" => t("SVG Image"),
        "pdf" => t("PDF Document"),
        "ods" | "xlsx" | "xls" | "csv" => t("Spreadsheet"),
        "odt" | "docx" | "doc" | "rtf" => t("Document"),
        "odp" | "pptx" | "ppt" => t("Presentation"),
        "mp3" => t("MP3 Audio"),
        "ogg" | "opus" => t("Ogg Audio"),
        "flac" => t("FLAC Audio"),
        "wav" => t("WAV Audio"),
        "mp4" => t("MP4 Video"),
        "webm" => "WebM Video",
        "mkv" => t("MKV Video"),
        "zip" => t("ZIP Archive"),
        "html" | "htm" => t("Web Page"),
        _ => return kind_of(name, false).describe().to_string(),
    };
    named.to_string()
}

/// The part of a name after the last dot, lower case ("" if none). A name
/// starting with a dot and no other dot has none (".bashrc").
pub fn extension(name: &str) -> String {
    match name.rfind('.') {
        Some(0) | None => String::new(),
        Some(i) => name[i + 1..].to_lowercase(),
    }
}

/// What kind of file a name is, from its extension.
pub fn kind_of(name: &str, is_dir: bool) -> Kind {
    if is_dir {
        return Kind::Folder;
    }
    match extension(name).as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "ico" => Kind::Image,
        "svg" | "heic" | "avif" => Kind::Image,
        "pdf" => Kind::Pdf,
        "doc" | "docx" | "odt" | "rtf" => Kind::Document,
        "xls" | "xlsx" | "ods" | "csv" => Kind::Spreadsheet,
        "ppt" | "pptx" | "odp" | "key" => Kind::Presentation,
        "txt" | "md" | "log" | "json" | "toml" | "yaml" | "yml" | "xml" | "html" | "htm" => {
            Kind::Text
        }
        "mp3" | "flac" | "ogg" | "oga" | "opus" | "wav" | "m4a" | "aac" => Kind::Audio,
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "ogv" => Kind::Video,
        "zip" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "7z" | "rar" | "zst" => Kind::Archive,
        _ => Kind::Other,
    }
}

/// The short label printed on a file's icon: its extension in capitals, at
/// most four letters ("XLSX", "PDF"); "FILE" when it has none.
pub fn type_label(name: &str) -> String {
    let ext = extension(name);
    if ext.is_empty() || ext.chars().count() > 4 || !ext.chars().all(char::is_alphanumeric) {
        return "FILE".into();
    }
    ext.to_uppercase()
}

/// The program that opens `path` from Nexus: folders in a new Nexus window,
/// pictures in Image Viewer (Milestone 11), everything else with its usual
/// app (`xdg-open`).
pub fn opener_program(path: &Path, is_dir: bool) -> &'static str {
    if is_dir {
        "meridian-nexus"
    } else if matches!(
        extension(&path.to_string_lossy()).as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
    ) {
        "meridian-image-viewer"
    } else {
        "xdg-open"
    }
}

/// One file or folder in a listing.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    /// Bytes (0 for folders).
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub kind: Kind,
}

impl Entry {
    /// The entry for one path (follows links, as people expect a link to a
    /// folder to open the folder).
    pub fn of(path: &Path) -> io::Result<Self> {
        let meta = std::fs::metadata(path)?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        let is_dir = meta.is_dir();
        Ok(Self {
            kind: kind_of(&name, is_dir),
            name,
            path: path.to_path_buf(),
            is_dir,
            size: if is_dir { 0 } else { meta.len() },
            modified: meta.modified().ok(),
        })
    }
}

/// Compares names the way people read them: case does not matter, and
/// numbers count as numbers ("Photo 2" before "Photo 10").
pub fn compare_names(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(&ch) = it.peek() {
                        if !ch.is_ascii_digit() {
                            break;
                        }
                        digits.push(ch);
                        it.next();
                    }
                    digits
                };
                let (m, n) = (take(&mut x), take(&mut y));
                let (m2, n2) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
                let order = m2.len().cmp(&n2.len()).then_with(|| m2.cmp(n2));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(c), Some(d)) => {
                let order = c.to_lowercase().cmp(d.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Folders first, then files, each by name.
pub fn sort(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| compare_names(&a.name, &b.name))
    });
}

/// What the list view's columns sort by (decision D39).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Size,
    Modified,
    Kind,
}

/// Sorts by a column, A to Z (or smallest, oldest first) when `ascending`,
/// the other way round otherwise. Folders always come before files; ties
/// are broken by name.
pub fn sort_by(entries: &mut [Entry], by: SortBy, ascending: bool) {
    entries.sort_by(|a, b| {
        let order = match by {
            SortBy::Name => compare_names(&a.name, &b.name),
            SortBy::Size => a.size.cmp(&b.size),
            SortBy::Modified => a.modified.cmp(&b.modified),
            SortBy::Kind => a.kind.describe().cmp(b.kind.describe()),
        }
        .then_with(|| compare_names(&a.name, &b.name));
        b.is_dir
            .cmp(&a.is_dir)
            .then(if ascending { order } else { order.reverse() })
    });
}

/// A folder's contents, folders first. Hidden files (names starting with a
/// dot) are left out. Entries that vanish while reading are skipped.
pub fn list(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for item in std::fs::read_dir(dir)? {
        let Ok(item) = item else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if let Ok(entry) = Entry::of(&item.path()) {
            out.push(entry);
        }
    }
    sort(&mut out);
    Ok(out)
}

/// A size for people: "512 bytes", "1.5 KB", "23 MB", "4.1 GB".
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return if bytes == 1 {
            t("1 byte").into()
        } else {
            tf("{bytes} bytes", &[("bytes", &bytes)])
        };
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if value < 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

/// Whether `name` can be a file or folder name; the reason if not.
pub fn check_name(name: &str) -> Result<(), &'static str> {
    if name.trim().is_empty() {
        return Err(t("A name can't be empty."));
    }
    if name == "." || name == ".." {
        return Err(t("That name is reserved."));
    }
    if name.contains('/') || name.contains('\0') {
        return Err("A name can't contain \"/\".");
    }
    if name.len() > 255 {
        return Err(t("That name is too long."));
    }
    Ok(())
}

/// A name in `dir` that is not taken yet: `name` itself, or "Report (2).pdf",
/// "Report (3).pdf", …
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if std::fs::symlink_metadata(&first).is_err() {
        return first;
    }
    let ext = extension(name);
    let stem = if ext.is_empty() {
        name
    } else {
        &name[..name.len() - ext.len() - 1]
    };
    (2..)
        .map(|n| {
            if ext.is_empty() {
                dir.join(format!("{stem} ({n})"))
            } else {
                // Keep the extension's original spelling.
                dir.join(format!("{stem} ({n}){}", &name[stem.len()..]))
            }
        })
        .find(|p| std::fs::symlink_metadata(p).is_err())
        .unwrap_or(first)
}

/// Whether `inner` is `outer` or inside it (a folder can't be copied or
/// moved into itself).
pub fn is_within(inner: &Path, outer: &Path) -> bool {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    canon(inner).starts_with(canon(outer))
}

/// Copies a file or folder into `dest_dir`, under a free name. Links are
/// copied as links, not followed.
pub fn copy_into(src: &Path, dest_dir: &Path) -> io::Result<PathBuf> {
    if is_within(dest_dir, src) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            t("a folder can't be copied into itself"),
        ));
    }
    let name = src
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, t("no name")))?;
    let target = free_name(dest_dir, &name.to_string_lossy());
    copy_tree(src, &target)?;
    Ok(target)
}

fn copy_tree(src: &Path, dest: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(src)?, dest)
    } else if meta.is_dir() {
        std::fs::create_dir(dest)?;
        for item in std::fs::read_dir(src)? {
            let item = item?;
            copy_tree(&item.path(), &dest.join(item.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dest).map(|_| ())
    }
}

/// Moves a file or folder into `dest_dir`, under a free name: a rename on
/// the same drive, a copy then delete across drives.
pub fn move_into(src: &Path, dest_dir: &Path) -> io::Result<PathBuf> {
    if src.parent() == Some(dest_dir) {
        return Ok(src.to_path_buf());
    }
    if is_within(dest_dir, src) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            t("a folder can't be moved into itself"),
        ));
    }
    let name = src
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, t("no name")))?;
    let target = free_name(dest_dir, &name.to_string_lossy());
    match std::fs::rename(src, &target) {
        Ok(()) => Ok(target),
        // EXDEV: another drive.
        Err(e) if e.raw_os_error() == Some(18) => {
            copy_tree(src, &target)?;
            if std::fs::symlink_metadata(src)?.is_dir() {
                std::fs::remove_dir_all(src)?;
            } else {
                std::fs::remove_file(src)?;
            }
            Ok(target)
        }
        Err(e) => Err(e),
    }
}

/// Renames in place, refusing names that are taken or invalid.
pub fn rename(path: &Path, new_name: &str) -> io::Result<PathBuf> {
    check_name(new_name).map_err(|why| io::Error::new(io::ErrorKind::InvalidInput, why))?;
    let target = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, t("no folder")))?
        .join(new_name);
    if target == path {
        return Ok(target);
    }
    if std::fs::symlink_metadata(&target).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            t("something with that name is already there"),
        ));
    }
    std::fs::rename(path, &target)?;
    Ok(target)
}

/// The folders from the top down to `path`, for the clickable path along
/// Nexus's bottom: (name, folder). Below `home`, the path starts at "Home".
pub fn breadcrumbs(path: &Path, home: &Path) -> Vec<(String, PathBuf)> {
    let mut crumbs = Vec::new();
    let (start, rest) = match path.strip_prefix(home) {
        Ok(rest) => {
            crumbs.push((t("Home").to_string(), home.to_path_buf()));
            (home.to_path_buf(), rest)
        }
        Err(_) => {
            crumbs.push(("Computer".to_string(), PathBuf::from("/")));
            (PathBuf::from("/"), path.strip_prefix("/").unwrap_or(path))
        }
    };
    let mut at = start;
    for part in rest.components() {
        at.push(part);
        crumbs.push((part.as_os_str().to_string_lossy().into_owned(), at.clone()));
    }
    crumbs
}

#[cfg(test)]
mod tests {
    #[test]
    fn sorting_by_columns_keeps_folders_first() {
        let at = |secs: u64| Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs));
        let e = |name: &str, dir: bool, size: u64, t: u64| Entry {
            name: name.into(),
            path: PathBuf::from(format!("/x/{name}")),
            is_dir: dir,
            size,
            modified: at(t),
            kind: kind_of(name, dir),
        };
        let mut list = vec![
            e("b.txt", false, 300, 1),
            e("Zoo", true, 0, 5),
            e("a.png", false, 10, 9),
            e("Alpha", true, 0, 2),
            e("c.pdf", false, 2000, 4),
        ];
        let names = |l: &[Entry]| l.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        sort_by(&mut list, SortBy::Name, true);
        assert_eq!(names(&list), ["Alpha", "Zoo", "a.png", "b.txt", "c.pdf"]);
        sort_by(&mut list, SortBy::Name, false);
        assert_eq!(names(&list), ["Zoo", "Alpha", "c.pdf", "b.txt", "a.png"]);
        sort_by(&mut list, SortBy::Size, false);
        assert_eq!(names(&list), ["Zoo", "Alpha", "c.pdf", "b.txt", "a.png"]);
        sort_by(&mut list, SortBy::Modified, true);
        assert_eq!(names(&list), ["Alpha", "Zoo", "b.txt", "c.pdf", "a.png"]);
        sort_by(&mut list, SortBy::Kind, true);
        assert_eq!(names(&list), ["Alpha", "Zoo", "c.pdf", "a.png", "b.txt"]);
    }

    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("meridian-nexus-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn kinds_and_labels_come_from_the_extension() {
        assert_eq!(kind_of("Budget.XLSX", false), Kind::Spreadsheet);
        assert_eq!(kind_of("notes.docx", false), Kind::Document);
        assert_eq!(kind_of("deck.pptx", false), Kind::Presentation);
        assert_eq!(kind_of("a.pdf", false), Kind::Pdf);
        assert_eq!(kind_of("cat.JPG", false), Kind::Image);
        assert_eq!(kind_of("photos.jpg", true), Kind::Folder);
        assert_eq!(kind_of(".bashrc", false), Kind::Other);
        assert_eq!(type_label("Budget.xlsx"), "XLSX");
        assert_eq!(type_label("README"), "FILE");
        assert_eq!(type_label("archive.tar.gz"), "GZ");
        assert_eq!(type_label("weird.toolongext"), "FILE");
    }

    #[test]
    fn folders_pictures_and_files_open_in_the_right_program() {
        assert_eq!(
            opener_program(Path::new("/h/Pictures"), true),
            "meridian-nexus"
        );
        assert_eq!(
            opener_program(Path::new("/h/Pictures/a b.JPG"), false),
            "meridian-image-viewer"
        );
        assert_eq!(opener_program(Path::new("/h/x.pdf"), false), "xdg-open");
    }

    #[test]
    fn names_sort_the_way_people_read_them() {
        let mut names = vec!["photo 10", "Photo 2", "apple", "Banana", "photo 1"];
        names.sort_by(|a, b| compare_names(a, b));
        assert_eq!(names, ["apple", "Banana", "photo 1", "Photo 2", "photo 10"]);
    }

    #[test]
    fn listing_puts_folders_first_and_hides_dot_files() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("list");
        std::fs::create_dir(dir.join("zeta"))?;
        std::fs::write(dir.join("alpha.txt"), "hi")?;
        std::fs::write(dir.join(".hidden"), "")?;
        let names: Vec<_> = list(&dir)?.into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["zeta", "alpha.txt"]);
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(human_size(1), "1 byte");
        assert_eq!(human_size(999), "999 bytes");
        assert_eq!(human_size(1500), "1.5 KB");
        assert_eq!(human_size(23_000_000), "23 MB");
        assert_eq!(human_size(4_100_000_000), "4.1 GB");
    }

    #[test]
    fn bad_names_are_refused_with_a_reason() {
        assert!(check_name("Report.pdf").is_ok());
        assert!(check_name("").is_err());
        assert!(check_name("  ").is_err());
        assert!(check_name("a/b").is_err());
        assert!(check_name("..").is_err());
        assert!(check_name(&"x".repeat(256)).is_err());
    }

    #[test]
    fn copies_get_a_free_name_and_folders_copy_whole() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("copy");
        std::fs::write(dir.join("Report.pdf"), "1")?;
        assert_eq!(free_name(&dir, "Report.pdf"), dir.join("Report (2).pdf"));
        assert_eq!(free_name(&dir, "New"), dir.join("New"));
        let copy = copy_into(&dir.join("Report.pdf"), &dir)?;
        assert_eq!(copy, dir.join("Report (2).pdf"));
        std::fs::create_dir_all(dir.join("a/b"))?;
        std::fs::write(dir.join("a/b/c.txt"), "x")?;
        std::fs::create_dir(dir.join("dest"))?;
        let tree = copy_into(&dir.join("a"), &dir.join("dest"))?;
        assert_eq!(std::fs::read_to_string(tree.join("b/c.txt"))?, "x");
        // Never into itself.
        assert!(copy_into(&dir.join("a"), &dir.join("a/b")).is_err());
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn moving_and_renaming() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("move");
        std::fs::create_dir(dir.join("to"))?;
        std::fs::write(dir.join("f.txt"), "x")?;
        let moved = move_into(&dir.join("f.txt"), &dir.join("to"))?;
        assert_eq!(moved, dir.join("to/f.txt"));
        assert!(!dir.join("f.txt").exists());
        let renamed = rename(&moved, "g.txt")?;
        assert_eq!(renamed, dir.join("to/g.txt"));
        std::fs::write(dir.join("to/h.txt"), "y")?;
        assert!(rename(&renamed, "h.txt").is_err());
        assert!(rename(&renamed, "a/b").is_err());
        assert!(move_into(&dir.join("to"), &dir.join("to")).is_err());
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn breadcrumbs_start_at_home() {
        let home = Path::new("/home/a");
        let crumbs = breadcrumbs(Path::new("/home/a/Documents/Taxes"), home);
        let names: Vec<_> = crumbs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Home", "Documents", "Taxes"]);
        assert_eq!(crumbs[2].1, PathBuf::from("/home/a/Documents/Taxes"));
        let outside = breadcrumbs(Path::new("/media/usb"), home);
        let names: Vec<_> = outside.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Computer", "media", "usb"]);
    }
}
