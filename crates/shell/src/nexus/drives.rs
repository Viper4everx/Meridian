//! Nexus's network drives (Shared Drives, decision D35): the list a person
//! saved, remembered passwords (only if "Remember" was ticked, never
//! logged), and asking the system service to connect or disconnect one.
//!
//! `~/.config/meridian/drives.toml` holds the list. Passwords are in the
//! person's **keyring** (D72), encrypted with their sign-in password.
//! Before D72 they were in `~/.config/meridian/drive-passwords` (mode
//! 0600); a password found there moves into the keyring the first time it
//! is used, and leaves the file.

use std::path::{Path, PathBuf};

use meridian_config::drives;
use serde::{Deserialize, Serialize};
use meridian_config::words::tf;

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
pub async fn forget(dir: &Path, address: &str) -> std::io::Result<()> {
    let mut list = load(dir);
    list.retain(|d| d.address != address);
    save(dir, &list)?;
    set_password(dir, address, None).await
}

/// What a drive's password is filed under in the keyring.
fn attributes(address: &str) -> [(&'static str, &str); 2] {
    [("xdg:schema", "org.meridian.Drive"), ("address", address)]
}

/// The remembered password, from the keyring (or the old file, moving it
/// into the keyring).
pub async fn password(dir: &Path, address: &str) -> Option<String> {
    if let Ok(keyring) = oo7::Keyring::new().await {
        if let Ok(items) = keyring.search_items(&attributes(address)).await {
            for item in items {
                if let Ok(secret) = item.secret().await {
                    return String::from_utf8(secret.as_bytes().to_vec()).ok();
                }
            }
        }
    }
    let old = legacy_password(dir, address)?;
    // Move it into the keyring; the file keeps it only if that fails.
    if set_password(dir, address, Some(&old)).await.is_err() {
        tracing::warn!("a remembered drive password could not move into the keyring");
    }
    Some(old)
}

/// Remembers (Some) or forgets (None) a drive's password, in the keyring.
/// It is never written to a plain file: if the keyring can't take it, it
/// is not remembered (an error).
pub async fn set_password(
    dir: &Path,
    address: &str,
    password: Option<&str>,
) -> std::io::Result<()> {
    let keyring = oo7::Keyring::new().await.map_err(std::io::Error::other);
    match (password, keyring) {
        (Some(p), Ok(keyring)) => {
            keyring
                .create_item(
                    &tf("Network drive {address}", &[("address", &address)]),
                    &attributes(address),
                    p,
                    true,
                )
                .await
                .map_err(std::io::Error::other)?;
        }
        (Some(_), Err(e)) => return Err(e),
        (None, Ok(keyring)) => {
            let _ = keyring.delete(&attributes(address)).await;
        }
        (None, Err(_)) => {}
    }
    // Either way it no longer belongs in the old file.
    remove_legacy_password(dir, address)
}

fn read_legacy(dir: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(dir.join("drive-passwords"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(a, p)| (a.to_string(), p.to_string()))
        .collect()
}

fn legacy_password(dir: &Path, address: &str) -> Option<String> {
    read_legacy(dir)
        .into_iter()
        .find(|(a, _)| a == address)
        .map(|(_, p)| p)
}

/// Takes one drive out of the old password file (removing the file once
/// it is empty).
fn remove_legacy_password(dir: &Path, address: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let file = dir.join("drive-passwords");
    if !file.exists() {
        return Ok(());
    }
    let rest: Vec<(String, String)> = read_legacy(dir)
        .into_iter()
        .filter(|(a, _)| a != address)
        .collect();
    if rest.is_empty() {
        return std::fs::remove_file(&file);
    }
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&file)?;
    for (a, p) in rest {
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
    fn drives_are_listed_and_old_passwords_leave_the_file() -> Result<(), Box<dyn std::error::Error>>
    {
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
        // A file from before the keyring (D72).
        std::fs::write(
            dir.join("drive-passwords"),
            "smb://nas/photos\ts3cret pass\nsmb://nas/music\tother\n",
        )?;
        assert_eq!(
            legacy_password(&dir, &nas.address).as_deref(),
            Some("s3cret pass")
        );
        remove_legacy_password(&dir, &nas.address)?;
        assert_eq!(legacy_password(&dir, &nas.address), None);
        assert_eq!(
            legacy_password(&dir, "smb://nas/music").as_deref(),
            Some("other")
        );
        remove_legacy_password(&dir, "smb://nas/music")?;
        assert!(!dir.join("drive-passwords").exists());
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
