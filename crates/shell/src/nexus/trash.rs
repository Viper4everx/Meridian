//! The Trash, as the freedesktop.org standard describes it, so other
//! programs see the same Trash: each deleted item is moved into
//! `~/.local/share/Trash/files/` and a small `.trashinfo` file in
//! `Trash/info/` remembers where it came from and when.
//!
//! Items on other drives (a USB stick, a NAS) can't be moved here; Nexus then
//! asks whether to delete them permanently.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, CONTROLS};
use meridian_config::words::word;

/// Characters escaped in the remembered path (the standard uses URL
/// escaping; "/" stays as it is).
const PATH_ESCAPE: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}');

/// One item in the Trash.
#[derive(Debug, Clone, PartialEq)]
pub struct Trashed {
    /// Its name inside the Trash.
    pub name: String,
    /// Where it came from.
    pub original: PathBuf,
    /// When it was deleted, as written ("2026-11-23T14:05:00", local time).
    pub deleted: String,
    /// Where it is now.
    pub path: PathBuf,
}

pub struct Trash {
    root: PathBuf,
}

impl Trash {
    /// The signed-in person's Trash.
    pub fn home() -> Option<Self> {
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
        Some(Self::at(data.join("Trash")))
    }

    /// A Trash in a given folder (tests).
    pub fn at(root: PathBuf) -> Self {
        Self { root }
    }

    /// Where the Trash keeps the items and their notes (watched for
    /// changes by Nexus, D100).
    pub fn folders(&self) -> [PathBuf; 2] {
        [self.files(), self.info()]
    }

    fn files(&self) -> PathBuf {
        self.root.join("files")
    }

    fn info(&self) -> PathBuf {
        self.root.join("info")
    }

    /// Moves `path` into the Trash; returns its name there. `now` is the
    /// local time to record ("2026-11-23T14:05:00").
    ///
    /// Items on another drive can't be moved here: that gives an error of
    /// kind `CrossesDevices` (see [`is_other_drive`]), and nothing changes.
    /// (Comparing drive numbers first is not reliable: the live system's
    /// layered disk reports different numbers for files and folders.)
    pub fn put(&self, path: &Path, now: &str) -> io::Result<String> {
        std::fs::create_dir_all(self.files())?;
        std::fs::create_dir_all(self.info())?;
        let original = std::path::absolute(path)?;
        let base = original
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, word("no name")))?
            .to_string_lossy()
            .into_owned();
        // Claim a name by creating its info file first (the standard's way
        // of making two programs never pick the same name).
        let mut n = 1;
        let (name, mut info) = loop {
            let name = if n == 1 {
                base.clone()
            } else {
                match base.rfind('.').filter(|&i| i > 0) {
                    Some(i) => format!("{}.{n}{}", &base[..i], &base[i..]),
                    None => format!("{base}.{n}"),
                }
            };
            let info_path = self.info().join(format!("{name}.trashinfo"));
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&info_path)
            {
                Ok(file) if std::fs::symlink_metadata(self.files().join(&name)).is_err() => {
                    break (name, file);
                }
                Ok(_) => {
                    let _ = std::fs::remove_file(&info_path);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
            n += 1;
        };
        let encoded = utf8_percent_encode(&original.to_string_lossy(), PATH_ESCAPE).to_string();
        write!(info, "[Trash Info]\nPath={encoded}\nDeletionDate={now}\n")?;
        drop(info);
        if let Err(e) = std::fs::rename(&original, self.files().join(&name)) {
            let _ = std::fs::remove_file(self.info().join(format!("{name}.trashinfo")));
            return Err(e);
        }
        Ok(name)
    }

    /// Everything in the Trash, most recently deleted first.
    pub fn list(&self) -> Vec<Trashed> {
        let Ok(dir) = std::fs::read_dir(self.info()) else {
            return Vec::new();
        };
        let mut out: Vec<Trashed> = dir
            .flatten()
            .filter_map(|item| {
                let file = item.file_name().to_string_lossy().into_owned();
                let name = file.strip_suffix(".trashinfo")?.to_string();
                let text = std::fs::read_to_string(item.path()).ok()?;
                let (original, deleted) = parse_info(&text)?;
                let path = self.files().join(&name);
                std::fs::symlink_metadata(&path).ok()?;
                Some(Trashed {
                    name,
                    original,
                    deleted,
                    path,
                })
            })
            .collect();
        out.sort_by(|a, b| b.deleted.cmp(&a.deleted).then_with(|| a.name.cmp(&b.name)));
        out
    }

    /// Puts an item back where it came from (under a free name if something
    /// else is there now); returns where it went.
    pub fn restore(&self, name: &str) -> io::Result<PathBuf> {
        let item = self
            .list()
            .into_iter()
            .find(|t| t.name == name)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, word("not in the Trash")))?;
        let parent = item
            .original
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, word("no folder")))?;
        std::fs::create_dir_all(parent)?;
        let original_name = item
            .original
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or(item.name.clone());
        let target = super::files::free_name(parent, &original_name);
        std::fs::rename(&item.path, &target)?;
        let _ = std::fs::remove_file(self.info().join(format!("{name}.trashinfo")));
        Ok(target)
    }

    /// Deletes one item permanently.
    pub fn erase(&self, name: &str) -> io::Result<()> {
        if name.contains('/') || name == ".." || name == "." || name.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, word("bad name")));
        }
        let path = self.files().join(name);
        match std::fs::symlink_metadata(&path) {
            Ok(m) if m.is_dir() => std::fs::remove_dir_all(&path)?,
            Ok(_) => std::fs::remove_file(&path)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let _ = std::fs::remove_file(self.info().join(format!("{name}.trashinfo")));
        Ok(())
    }

    /// Deletes everything in the Trash permanently; returns how many items.
    pub fn empty(&self) -> io::Result<usize> {
        let items = self.list();
        for t in &items {
            self.erase(&t.name)?;
        }
        Ok(items.len())
    }
}

/// Whether an error from [`Trash::put`] means "on another drive".
pub fn is_other_drive(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::CrossesDevices || e.raw_os_error() == Some(18)
}

/// Reads a `.trashinfo` file: the original path and the deletion date.
fn parse_info(text: &str) -> Option<(PathBuf, String)> {
    let mut lines = text.lines().map(str::trim);
    if lines.next()? != "[Trash Info]" {
        return None;
    }
    let (mut path, mut date) = (None, String::new());
    for line in lines {
        if let Some(p) = line.strip_prefix("Path=") {
            path = Some(PathBuf::from(
                percent_decode_str(p).decode_utf8_lossy().into_owned(),
            ));
        } else if let Some(d) = line.strip_prefix("DeletionDate=") {
            date = d.to_string();
        }
    }
    Some((path?, date))
}

/// The local time now, as the standard writes it.
pub fn now_local() -> String {
    let (day, minutes) =
        crate::dates::local(crate::dates::now_secs(), crate::dates::local_offset());
    let secs = crate::dates::now_secs() % 60;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{secs:02}",
        day.year,
        day.month,
        day.day,
        minutes / 60,
        minutes % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("meridian-trash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn delete_and_restore() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("roundtrip");
        let trash = Trash::at(dir.join("Trash"));
        let file = dir.join("My report #1.txt");
        std::fs::write(&file, "x")?;
        let name = trash.put(&file, "2026-11-23T10:00:00")?;
        assert!(!file.exists());
        let items = trash.list();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].original, file);
        assert_eq!(items[0].deleted, "2026-11-23T10:00:00");
        // The info file escapes the path as the standard asks.
        let info = std::fs::read_to_string(dir.join(format!("Trash/info/{name}.trashinfo")))?;
        assert!(info.contains("My%20report%20%231.txt"), "{info}");
        assert_eq!(trash.restore(&name)?, file);
        assert_eq!(std::fs::read_to_string(&file)?, "x");
        assert!(trash.list().is_empty());
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn same_names_get_numbers_and_restoring_never_overwrites(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("names");
        let trash = Trash::at(dir.join("Trash"));
        let file = dir.join("a.txt");
        std::fs::write(&file, "1")?;
        let first = trash.put(&file, "2026-11-23T10:00:00")?;
        std::fs::write(&file, "2")?;
        let second = trash.put(&file, "2026-11-23T11:00:00")?;
        assert_eq!(first, "a.txt");
        assert_eq!(second, "a.2.txt");
        // Newest first.
        assert_eq!(trash.list()[0].name, "a.2.txt");
        std::fs::write(&file, "3")?;
        let back = trash.restore("a.txt")?;
        assert_eq!(back, dir.join("a (2).txt"));
        assert_eq!(std::fs::read_to_string(&file)?, "3");
        assert_eq!(trash.empty()?, 1);
        assert!(trash.list().is_empty());
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn folders_go_whole_and_bad_names_are_refused() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp("folders");
        let trash = Trash::at(dir.join("Trash"));
        std::fs::create_dir_all(dir.join("f/g"))?;
        let name = trash.put(&dir.join("f"), "2026-11-23T10:00:00")?;
        assert!(trash.list()[0].path.join("g").is_dir());
        assert!(trash.erase("../x").is_err());
        trash.erase(&name)?;
        assert!(trash.list().is_empty());
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }
}
