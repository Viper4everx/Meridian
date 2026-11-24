//! Cut and Copy in Nexus: the chosen files are remembered in a small private
//! file, so Paste works in any Nexus window (and after closing the one you
//! copied from).

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Copy,
    Cut,
}

/// What Cut or Copy chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub mode: Mode,
    pub paths: Vec<PathBuf>,
}

/// Where it is kept: the person's private runtime folder.
pub fn location() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("meridian-nexus-clipboard"))
}

pub fn encode(held: &Held) -> String {
    let mut out = String::from(match held.mode {
        Mode::Copy => "copy\n",
        Mode::Cut => "cut\n",
    });
    for p in &held.paths {
        // Paths with a line break can't be written this way; they are left
        // out rather than misread.
        let s = p.to_string_lossy();
        if !s.contains('\n') && p.is_absolute() {
            out.push_str(&s);
            out.push('\n');
        }
    }
    out
}

pub fn decode(text: &str) -> Option<Held> {
    let mut lines = text.lines();
    let mode = match lines.next()? {
        "copy" => Mode::Copy,
        "cut" => Mode::Cut,
        _ => return None,
    };
    let paths: Vec<PathBuf> = lines
        .filter(|l| l.starts_with('/'))
        .map(PathBuf::from)
        .collect();
    (!paths.is_empty()).then_some(Held { mode, paths })
}

pub fn save(file: &Path, held: &Held) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(file)?;
    f.write_all(encode(held).as_bytes())
}

pub fn load(file: &Path) -> Option<Held> {
    decode(&std::fs::read_to_string(file).ok()?)
}

pub fn clear(file: &Path) {
    let _ = std::fs::remove_file(file);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_rejects() -> Result<(), Box<dyn std::error::Error>> {
        let held = Held {
            mode: Mode::Cut,
            paths: vec![PathBuf::from("/a/b c.txt"), PathBuf::from("/d")],
        };
        assert_eq!(decode(&encode(&held)), Some(held));
        assert_eq!(decode("move\n/a"), None);
        assert_eq!(decode("copy\n"), None);
        assert_eq!(
            decode("copy\nrelative\n/x").ok_or("missing")?.paths,
            [PathBuf::from("/x")]
        );
        let odd = Held {
            mode: Mode::Copy,
            paths: vec![PathBuf::from("/a\nb"), PathBuf::from("/ok")],
        };
        assert_eq!(
            decode(&encode(&odd)).ok_or("missing")?.paths,
            [PathBuf::from("/ok")]
        );
        Ok(())
    }
}
