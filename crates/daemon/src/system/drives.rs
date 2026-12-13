//! Network drives: connecting and mounting them outside this service's
//! sandbox, and the rights (polkit actions) the account calls check.

use super::*;

/// Runs an account command (groupadd, gpasswd) as a separate systemd job,
/// outside this service's sandbox, and waits for it. True if it worked.
pub(super) async fn outside_sandbox(command: &[&str]) -> std::io::Result<bool> {
    let status = tokio::process::Command::new("systemd-run")
        .args([
            "--wait",
            "--quiet",
            "--collect",
            "--service-type=oneshot",
            "--",
        ])
        .args(command)
        .status()
        .await?;
    Ok(status.success())
}

/// The polkit action for connecting network drives.
pub(super) const ACTION_CONNECT_DRIVE: &str = "org.meridian.drives.connect";
/// Settings → Account: your own name and password (your own password).
pub(super) const ACTION_ACCOUNT_CHANGE: &str = "org.meridian.account.change";
/// Settings → Account → People on this computer: adding a person (D74).
pub(super) const ACTION_ACCOUNTS: &str = "org.meridian.accounts.manage";

/// The folder a person's drive is connected at, made if needed: the
/// person's own folder is theirs alone (0700).
pub(super) fn drive_dir(uid: u32, name: &str) -> zbus::fdo::Result<std::path::PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let mine = std::path::Path::new(meridian_config::drives::MOUNT_ROOT).join(uid.to_string());
    std::fs::create_dir_all(&mine).map_err(failed)?;
    std::os::unix::fs::chown(&mine, Some(uid), Some(primary_gid(uid))).map_err(failed)?;
    std::fs::set_permissions(&mine, std::fs::Permissions::from_mode(0o700)).map_err(failed)?;
    let dir = mine.join(name);
    std::fs::create_dir_all(&dir).map_err(failed)?;
    std::os::unix::fs::chown(&dir, Some(uid), Some(primary_gid(uid))).map_err(failed)?;
    Ok(dir)
}

/// A person's main group, from /etc/passwd (their user id if unknown).
pub(super) fn primary_gid(uid: u32) -> u32 {
    std::fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let f: Vec<&str> = line.split(':').collect();
                (f.get(2)?.parse::<u32>().ok()? == uid).then(|| f.get(3)?.parse().ok())?
            })
        })
        .unwrap_or(uid)
}

/// Whether something is mounted exactly at `dir`.
pub(super) fn is_mounted(dir: &std::path::Path) -> bool {
    let want = dir.to_string_lossy();
    std::fs::read_to_string("/proc/self/mounts")
        .map(|m| {
            m.lines().any(|l| {
                // Spaces in mount points are written as \040.
                l.split(' ')
                    .nth(1)
                    .is_some_and(|p| p.replace("\\040", " ") == want)
            })
        })
        .unwrap_or(false)
}

/// Writes a secret to a new private file in the service's runtime folder.
pub(super) fn write_secret(text: &str) -> zbus::fdo::Result<std::path::PathBuf> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let nonce: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ u64::from(std::process::id());
    let path = std::path::PathBuf::from(format!("/run/meridian/drive-{nonce:x}.secret"));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(failed)?;
    f.write_all(text.as_bytes()).map_err(failed)?;
    Ok(path)
}

/// Runs mount or umount as a separate job outside this service's sandbox
/// (as group changes are), with a time limit for drives that don't answer.
pub(super) async fn mount_job(command: &[&str]) -> std::io::Result<bool> {
    let status = tokio::process::Command::new("systemd-run")
        .args([
            "--wait",
            "--quiet",
            "--collect",
            "--service-type=oneshot",
            "--property=TimeoutStartSec=40",
            "--",
        ])
        .args(command)
        .status()
        .await?;
    Ok(status.success())
}
