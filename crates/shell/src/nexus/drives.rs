//! Nexus's network drives (Shared Drives, decision D35): the list a person
//! saved, remembered passwords (only if "Remember" was ticked, in a file
//! only they can read, never logged), and asking the system service to
//! connect or disconnect one.
//!
//! `~/.config/meridian/drives.toml` holds the list; passwords are in
//! `~/.config/meridian/drive-passwords` (mode 0600).

use std::path::{Path, PathBuf};

use meridian_config::drives;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub label: String,
    pub address: String,
    #[serde(default)]
    pub user: String,
}

impl Saved {
    /// Its folder's name under the person's drives folder.
    pub fn folder(&self) -> String {
        drives::folder_name(&self.label)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    drive: Vec<Saved>,
}

/// The person's settings folder for Meridian.
pub fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|c| c.join("meridian"))
}

pub fn load(dir: &Path) -> Vec<Saved> {
    std::fs::read_to_string(dir.join("drives.toml"))
        .ok()
        .and_then(|t| toml::from_str::<File>(&t).ok())
        .map(|f| f.drive)
        .unwrap_or_default()
}

pub fn save(dir: &Path, list: &[Saved]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let text = toml::to_string(&File {
        drive: list.to_vec(),
    })
    .map_err(std::io::Error::other)?;
    std::fs::write(dir.join("drives.toml"), text)
}

/// Adds or updates a drive (by address).
pub fn add(dir: &Path, drive: Saved) -> std::io::Result<()> {
    let mut list = load(dir);
    list.retain(|d| d.address != drive.address);
    list.push(drive);
    save(dir, &list)
}

/// Removes a drive and its remembered password.
pub fn forget(dir: &Path, address: &str) -> std::io::Result<()> {
    let mut list = load(dir);
    list.retain(|d| d.address != address);
    save(dir, &list)?;
    set_password(dir, address, None)
}

fn read_passwords(dir: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(dir.join("drive-passwords"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(a, p)| (a.to_string(), p.to_string()))
        .collect()
}

pub fn password(dir: &Path, address: &str) -> Option<String> {
    read_passwords(dir)
        .into_iter()
        .find(|(a, _)| a == address)
        .map(|(_, p)| p)
}

/// Remembers (Some) or forgets (None) a drive's password.
pub fn set_password(dir: &Path, address: &str, password: Option<&str>) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut all: Vec<(String, String)> = read_passwords(dir)
        .into_iter()
        .filter(|(a, _)| a != address)
        .collect();
    if let Some(p) = password {
        if p.contains(['\n', '\t']) {
            return Err(std::io::Error::other("unusable password"));
        }
        all.push((address.to_string(), p.to_string()));
    }
    std::fs::create_dir_all(dir)?;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(dir.join("drive-passwords"))?;
    for (a, p) in all {
        writeln!(f, "{a}\t{p}")?;
    }
    Ok(())
}

/// Where a saved drive is when connected.
pub fn mount_point(uid: u32, drive: &Saved) -> PathBuf {
    Path::new(drives::MOUNT_ROOT)
        .join(uid.to_string())
        .join(drive.folder())
}

/// Whether something is mounted exactly at `dir`.
pub fn is_connected(dir: &Path) -> bool {
    let want = dir.to_string_lossy();
    std::fs::read_to_string("/proc/self/mounts")
        .map(|m| {
            m.lines().any(|l| {
                l.split(' ')
                    .nth(1)
                    .is_some_and(|p| p.replace("\\040", " ") == want)
            })
        })
        .unwrap_or(false)
}

const BUS: (&str, &str, &str) = (
    "org.meridian.Daemon",
    "/org/meridian/Audit",
    "org.meridian.Audit1",
);

/// Asks the system service to connect a drive; answers where it is.
pub async fn connect(address: &str, user: &str, password: &str) -> Result<PathBuf, String> {
    let conn = zbus::Connection::system()
        .await
        .map_err(|e| e.to_string())?;
    let reply = conn
        .call_method(
            Some(BUS.0),
            BUS.1,
            Some(BUS.2),
            "ConnectDrive",
            &(address, user, password),
        )
        .await
        .map_err(|e| match e {
            zbus::Error::MethodError(_, Some(why), _) => why,
            other => other.to_string(),
        })?;
    let path: String = reply.body().deserialize().map_err(|e| e.to_string())?;
    Ok(PathBuf::from(path))
}

pub async fn disconnect(folder: &str) -> Result<(), String> {
    let conn = zbus::Connection::system()
        .await
        .map_err(|e| e.to_string())?;
    conn.call_method(
        Some(BUS.0),
        BUS.1,
        Some(BUS.2),
        "DisconnectDrive",
        &(folder,),
    )
    .await
    .map(|_| ())
    .map_err(|e| match e {
        zbus::Error::MethodError(_, Some(why), _) => why,
        other => other.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drives_and_passwords_are_kept_privately() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("meridian-drives-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let nas = Saved {
            label: "photos on nas".into(),
            address: "smb://nas/photos".into(),
            user: "amina".into(),
        };
        add(&dir, nas.clone())?;
        add(&dir, nas.clone())?;
        assert_eq!(load(&dir), vec![nas.clone()]);
        assert_eq!(nas.folder(), "photos-on-nas");
        set_password(&dir, &nas.address, Some("s3cret pass"))?;
        assert_eq!(password(&dir, &nas.address).as_deref(), Some("s3cret pass"));
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.join("drive-passwords"))?
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(set_password(&dir, "x", Some("a\nb")).is_err());
        forget(&dir, &nas.address)?;
        assert!(load(&dir).is_empty());
        assert_eq!(password(&dir, &nas.address), None);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
