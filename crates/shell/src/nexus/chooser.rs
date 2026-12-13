//! Nexus as Meridian's Open and Save window (your answer, decision D35):
//! `meridian-nexus --choose open|save [--multiple] [--folders] [--title T]
//! [--name N] [--folder F]`. The chosen paths are printed, one per line,
//! and Nexus ends with exit code 0; cancelling ends with 1. The portal
//! (`meridian-portal`) starts it for apps; Meridian's own apps start it
//! directly.

use std::path::{Path, PathBuf};
use meridian_config::words::t;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Choose existing files (or folders, with `folders`).
    Open { multiple: bool, folders: bool },
    /// Choose a folder and a name to save under.
    Save { name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub mode: Mode,
    pub title: String,
    /// Where to start.
    pub folder: Option<PathBuf>,
}

/// Reads the command line (without the program's own name). None when
/// Nexus was not asked to choose.
pub fn parse(args: &[String]) -> Option<Request> {
    let mut it = args.iter();
    let (mut kind, mut multiple, mut folders) = (None, false, false);
    let (mut title, mut name, mut folder) = (None, String::new(), None);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--choose" => kind = it.next().cloned(),
            "--multiple" => multiple = true,
            "--folders" => folders = true,
            "--title" => title = it.next().cloned(),
            "--name" => name = it.next().cloned().unwrap_or_default(),
            "--folder" => folder = it.next().map(PathBuf::from).filter(|p| p.is_absolute()),
            _ => {}
        }
    }
    let mode = match kind?.as_str() {
        "open" => Mode::Open { multiple, folders },
        "save" => Mode::Save { name },
        _ => return None,
    };
    let title = title.filter(|t| !t.trim().is_empty()).unwrap_or_else(|| {
        match &mode {
            Mode::Open { folders: true, .. } => t("Choose a folder"),
            Mode::Open { .. } => t("Open"),
            Mode::Save { .. } => t("Save"),
        }
        .to_string()
    });
    Some(Request {
        mode,
        title,
        folder,
    })
}

/// Where Save puts the file: `name` in `dir`, if the name can be used.
pub fn save_target(dir: &Path, name: &str) -> Result<PathBuf, &'static str> {
    let name = name.trim();
    super::files::check_name(name)?;
    Ok(dir.join(name))
}

/// What is printed for the app: one absolute path per line.
pub fn answer(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .filter(|p| p.is_absolute() && !p.to_string_lossy().contains('\n'))
        .map(|p| format!("{}\n", p.to_string_lossy()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn requests_are_read() {
        assert_eq!(parse(&args(&["/home/a"])), None);
        let open = parse(&args(&[
            "--choose",
            "open",
            "--multiple",
            "--title",
            "Upload",
        ]));
        assert_eq!(
            open,
            Some(Request {
                mode: Mode::Open {
                    multiple: true,
                    folders: false
                },
                title: "Upload".into(),
                folder: None,
            })
        );
        let save = parse(&args(&[
            "--choose",
            "save",
            "--name",
            "Report.pdf",
            "--folder",
            "/home/a/Documents",
        ]));
        assert_eq!(
            save.as_ref().map(|r| r.mode.clone()),
            Some(Mode::Save {
                name: "Report.pdf".into()
            })
        );
        assert_eq!(save.map(|r| r.title), Some("Save".into()));
        assert_eq!(
            parse(&args(&["--choose", "open", "--folders"])).map(|r| r.title),
            Some("Choose a folder".into())
        );
        // A relative starting folder is ignored.
        assert_eq!(
            parse(&args(&["--choose", "open", "--folder", "x"])).and_then(|r| r.folder),
            None
        );
        assert_eq!(parse(&args(&["--choose", "delete"])), None);
    }

    #[test]
    fn save_names_are_checked_and_answers_are_plain() {
        let dir = Path::new("/home/a");
        assert_eq!(save_target(dir, " notes.txt "), Ok(dir.join("notes.txt")));
        assert!(save_target(dir, "a/b").is_err());
        assert!(save_target(dir, "").is_err());
        assert_eq!(
            answer(&[
                PathBuf::from("/a b.txt"),
                PathBuf::from("rel"),
                PathBuf::from("/x\ny")
            ]),
            "/a b.txt\n"
        );
    }
}
