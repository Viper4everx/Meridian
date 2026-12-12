//! Disk encryption with the security chip and a PIN (Milestone 16,
//! decision D51), on the system bus as `org.meridian.Disk1` at
//! `/org/meridian/Disk`.
//!
//! The installer encrypts the disk with a passphrase and prepares the
//! start-up program (see `image/.../usr/lib/meridian/encrypted-disk.sh`).
//! Here the person adds the **security chip (TPM) + a short PIN**, with
//! systemd's standard tool `systemd-cryptenroll`. The passphrase keeps
//! working as the way in if the chip is ever replaced or the PIN forgotten.
//!
//! Setting it up needs the administrator password (polkit
//! `org.meridian.disk.manage`) and the disk's passphrase.
//!
//! What the chip checks before it gives the key (D90): that Secure Boot is
//! unchanged (PCR 7) and that nobody added a key to the start-up program's
//! own key list (PCR 14), as someone could to start a changed system. Adding
//! NVIDIA's driver adds such a key, so after that the disk asks for its
//! passphrase once and the PIN is set up again; a friendly reminder says so
//! (`pin_notice`). A stronger, signed way is on the roadmap (D90).
//!
//! The recovery key (D93): a long key that also opens the disk, for when
//! the passphrase or the PIN is forgotten. The installer makes it and keeps
//! it, readable only by the system, until the person has written it down
//! (Settings → Security); then it is deleted. A new one can be made here,
//! and the old one stops working.

use tracing::{info, warn};
use zbus::message::Header;

use crate::caller::{authorize, identify};

pub const PATH: &str = "/org/meridian/Disk";
const ACTION_DISK: &str = "org.meridian.disk.manage";

/// The shortest PIN accepted. The security chip locks itself after a few
/// wrong PINs, so a short one is safe.
pub const MIN_PIN: usize = 4;

/// The encrypted parts listed in `/etc/crypttab`: (name, device). The
/// device is as written there, often `UUID=…`.
pub fn encrypted_parts(crypttab: &str) -> Vec<(String, String)> {
    crypttab
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            Some((words.next()?.to_string(), words.next()?.to_string()))
        })
        .collect()
}

/// The device path for a crypttab device word.
pub fn device_path(word: &str) -> String {
    if let Some(uuid) = word.strip_prefix("UUID=") {
        format!("/dev/disk/by-uuid/{uuid}")
    } else if let Some(label) = word.strip_prefix("PARTUUID=") {
        format!("/dev/disk/by-partuuid/{label}")
    } else {
        word.to_string()
    }
}

/// Whether `systemd-cryptenroll DEVICE`'s list of key slots has a
/// security-chip slot.
pub fn has_chip_slot(slot_list: &str) -> bool {
    slot_list
        .lines()
        .skip(1)
        .any(|l| l.split_whitespace().nth(1) == Some("tpm2"))
}

/// Problems with a new PIN, in plain words; None when it is fine.
pub fn pin_problem(pin: &str) -> Option<&'static str> {
    if pin.chars().count() < MIN_PIN {
        Some("The PIN needs at least 4 characters.")
    } else if pin.chars().count() > 64 {
        Some("The PIN is too long.")
    } else if pin.chars().any(char::is_control) {
        Some("The PIN can't contain special keys.")
    } else {
        None
    }
}

fn failed(e: impl std::fmt::Display) -> zbus::fdo::Error {
    zbus::fdo::Error::Failed(e.to_string())
}

fn crypttab() -> String {
    std::fs::read_to_string("/etc/crypttab").unwrap_or_default()
}

/// Whether there is a security chip.
fn chip_present() -> bool {
    std::path::Path::new("/dev/tpmrm0").exists() || std::path::Path::new("/dev/tpm0").exists()
}

async fn slots(device: &str) -> String {
    tokio::process::Command::new("systemd-cryptenroll")
        .arg(device)
        .output()
        .await
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// What the chip checks (D90): Secure Boot (7) and the added-keys list (14).
pub const TPM_PCRS: &str = "--tpm2-pcrs=7+14";

/// Left by the NVIDIA driver's set-up when it adds a key while the chip
/// unlocks the disk: the PIN will need setting up again (D90).
pub const PIN_AGAIN_FLAG: &str = "/var/lib/meridian/chip-pin-again";
/// The key the NVIDIA driver's set-up adds (DKMS's).
const DRIVER_KEY: &str = "/var/lib/dkms/mok.pub";

/// Whether the added key is now approved (so the chip no longer matches).
async fn driver_key_enrolled() -> bool {
    tokio::process::Command::new("mokutil")
        .args(["--test-key", DRIVER_KEY])
        .output()
        .await
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("already enrolled"))
        .unwrap_or(false)
}

/// The recovery key the installer made, kept until it is written down
/// (D93).
pub const RECOVERY_KEY_FILE: &str = "/var/lib/meridian/disk-recovery-key";
/// Which key slot holds the recovery key, per encrypted part: one
/// "DEVICE SLOT" line each (DEVICE as in /etc/crypttab, often `UUID=…`).
pub const RECOVERY_SLOTS_FILE: &str = "/var/lib/meridian/disk-recovery-slots";

/// The letters systemd uses for recovery keys ("modhex"): in the same
/// place on most keyboard layouts.
const MODHEX: &[u8; 16] = b"cbdefghijklnrtuv";

/// A recovery key from 32 random bytes: 64 letters in 8 groups of 8.
pub fn recovery_key_from(bytes: &[u8; 32]) -> String {
    let letters: Vec<u8> = bytes
        .iter()
        .flat_map(|b| [MODHEX[usize::from(b >> 4)], MODHEX[usize::from(b & 15)]])
        .collect();
    letters
        .chunks(8)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

fn new_recovery_key() -> std::io::Result<String> {
    use std::io::Read;
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(recovery_key_from(&bytes))
}

/// The recovery key slots noted: (device word, slot).
pub fn parse_slots(text: &str) -> Vec<(String, u32)> {
    text.lines()
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            Some((words.next()?.to_string(), words.next()?.parse().ok()?))
        })
        .collect()
}

/// The slot `systemd-cryptenroll` says it used ("…as key slot 2.").
pub fn enrolled_slot(said: &str) -> Option<u32> {
    let (_, after) = said.split_once("key slot ")?;
    after
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()
}

/// A slot's type in `systemd-cryptenroll DEVICE`'s list ("password",
/// "tpm2", "recovery"...).
pub fn slot_type(slot_list: &str, slot: u32) -> Option<String> {
    slot_list.lines().find_map(|l| {
        let mut words = l.split_whitespace();
        (words.next()?.parse::<u32>().ok()? == slot).then(|| words.next().map(str::to_string))?
    })
}

/// "waiting" (made by the installer, not yet written down), "saved", or
/// "none" (no recovery key, or the disk isn't encrypted).
pub fn recovery_state(encrypted: bool, waiting: bool, noted: bool) -> &'static str {
    match (encrypted, waiting, noted) {
        (false, _, _) => "none",
        (true, true, _) => "waiting",
        (true, false, true) => "saved",
        (true, false, false) => "none",
    }
}

/// The same device, however it is written (`UUID=…` or `/dev/…`).
fn same_device(a: &str, b: &str) -> bool {
    let real = |w: &str| {
        let path = device_path(w);
        std::fs::canonicalize(&path).unwrap_or_else(|_| path.into())
    };
    a == b || real(a) == real(b)
}

/// Whether `passphrase` opens `slot` (then it is the passphrase's own slot,
/// never to be removed).
async fn passphrase_opens(device: &str, slot: u32, passphrase: &str) -> bool {
    use tokio::io::AsyncWriteExt;
    let Ok(mut child) = tokio::process::Command::new("cryptsetup")
        .args([
            "open",
            "--test-passphrase",
            "--key-file=-",
            &format!("--key-slot={slot}"),
            device,
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        // Unsure: treat it as the passphrase's, so it is kept.
        return true;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(passphrase.as_bytes()).await;
    }
    child.wait().await.map(|s| s.success()).unwrap_or(true)
}

/// Writes a file only the system can read.
fn write_private(path: &str, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    if let Some(dir) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    f.write_all(text.as_bytes())
}

#[derive(Default)]
pub struct DiskService {
    /// Who was last shown a recovery key, and when: that person may then
    /// say "I've written it down" without the administrator password
    /// again (it only deletes the computer's copy).
    shown_to: std::sync::Mutex<Option<(u32, std::time::Instant)>>,
}

/// How long after seeing the key "I've written it down" needs no password.
const SHOWN_FOR: std::time::Duration = std::time::Duration::from_secs(30 * 60);

impl DiskService {
    fn note_shown(&self, uid: u32) {
        if let Ok(mut s) = self.shown_to.lock() {
            *s = Some((uid, std::time::Instant::now()));
        }
    }

    fn recently_shown(&self, uid: u32) -> bool {
        self.shown_to
            .lock()
            .ok()
            .and_then(|s| *s)
            .is_some_and(|(who, when)| who == uid && when.elapsed() < SHOWN_FOR)
    }
}

#[zbus::interface(name = "org.meridian.Disk1")]
impl DiskService {
    /// "none" (not encrypted), "passphrase" (encrypted, the passphrase
    /// unlocks it), or "chip" (the security chip and a PIN unlock it).
    /// Anyone may ask.
    #[zbus(property)]
    async fn unlocking(&self) -> String {
        let parts = encrypted_parts(&crypttab());
        let Some((_, device)) = parts.first() else {
            return "none".into();
        };
        if has_chip_slot(&slots(&device_path(device)).await) {
            "chip".into()
        } else {
            "passphrase".into()
        }
    }

    /// Whether this computer has a security chip. Anyone may ask.
    #[zbus(property)]
    fn chip(&self) -> bool {
        chip_present()
    }

    /// Whether the start-up PIN needs setting up again (D90): NVIDIA's
    /// driver added a key and the person approved it, so the chip no longer
    /// gives the key and the disk asked for its passphrase. Anyone may ask.
    #[zbus(property)]
    async fn pin_again(&self) -> bool {
        std::path::Path::new(PIN_AGAIN_FLAG).exists() && driver_key_enrolled().await
    }

    /// The recovery key (D93): "waiting" (the installer made one and it
    /// hasn't been written down yet), "saved", or "none". Anyone may ask.
    #[zbus(property)]
    fn recovery_key(&self) -> String {
        recovery_state(
            !encrypted_parts(&crypttab()).is_empty(),
            std::path::Path::new(RECOVERY_KEY_FILE).exists(),
            std::path::Path::new(RECOVERY_SLOTS_FILE).exists(),
        )
        .into()
    }

    /// The recovery key the installer made, to write down. Needs the
    /// administrator password.
    async fn show_recovery_key(
        &self,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<String> {
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_DISK).await?;
        let key = std::fs::read_to_string(RECOVERY_KEY_FILE)
            .map_err(|_| failed("There is no recovery key to show."))?;
        info!(user = %caller.user, "disk recovery key shown");
        self.note_shown(caller.uid);
        Ok(key.trim().to_string())
    }

    /// The person wrote the key down: this computer forgets it.
    async fn recovery_key_saved(
        &self,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<()> {
        let caller = identify(conn, &header).await?;
        // The person who just saw it: no second password.
        if !self.recently_shown(caller.uid) {
            authorize(conn, &caller, ACTION_DISK).await?;
        }
        let _ = std::fs::remove_file(RECOVERY_KEY_FILE);
        info!(user = %caller.user, "disk recovery key written down");
        Ok(())
    }

    /// Makes a new recovery key and returns it, to write down; the old one
    /// stops working. `passphrase` is the disk's passphrase (or the old
    /// recovery key).
    async fn new_recovery_key(
        &self,
        passphrase: String,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<String> {
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_DISK).await?;
        let parts = encrypted_parts(&crypttab());
        if parts.is_empty() {
            return Err(failed("The disk is not encrypted."));
        }
        let key = new_recovery_key().map_err(failed)?;
        let old = parse_slots(&std::fs::read_to_string(RECOVERY_SLOTS_FILE).unwrap_or_default());
        let mut noted = Vec::new();
        for (name, device) in parts {
            let path = device_path(&device);
            // The new key first, so there is never a moment without one.
            // The passwords go through the environment, never the command
            // line (others could read it).
            let out = tokio::process::Command::new("systemd-cryptenroll")
                .args(["--password", &path])
                .env("PASSWORD", &passphrase)
                .env("NEWPASSWORD", &key)
                .stdin(std::process::Stdio::null())
                .output()
                .await
                .map_err(failed)?;
            let said = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let slot = match enrolled_slot(&said) {
                Some(slot) if out.status.success() => slot,
                _ => {
                    warn!(%name, why = %said.trim(), "recovery key not made");
                    return Err(failed(
                        if said.contains("No key")
                            || said.contains("passphrase")
                            || said.contains("Password")
                        {
                            "Incorrect Passphrase"
                        } else {
                            "The recovery key could not be made."
                        },
                    ));
                }
            };
            // The old key goes, but only a slot that is surely the old
            // key: a password slot that isn't the new one and that the
            // passphrase doesn't open.
            let list = slots(&path).await;
            for (_, old_slot) in old.iter().filter(|(d, _)| same_device(d, &device)) {
                let is_old_key = *old_slot != slot
                    && slot_type(&list, *old_slot).as_deref() == Some("password")
                    && !passphrase_opens(&path, *old_slot, &passphrase).await;
                if !is_old_key {
                    continue;
                }
                let wiped = tokio::process::Command::new("systemd-cryptenroll")
                    .args([&format!("--wipe-slot={old_slot}"), path.as_str()])
                    .env("PASSWORD", &passphrase)
                    .stdin(std::process::Stdio::null())
                    .output()
                    .await
                    .is_ok_and(|o| o.status.success());
                if !wiped {
                    warn!(%name, old_slot, "old recovery key not removed");
                }
            }
            noted.push(format!("{device} {slot}"));
        }
        write_private(RECOVERY_SLOTS_FILE, &(noted.join("\n") + "\n")).map_err(failed)?;
        // A key the installer made, not yet written down, is now replaced.
        let _ = std::fs::remove_file(RECOVERY_KEY_FILE);
        info!(user = %caller.user, "new disk recovery key");
        self.note_shown(caller.uid);
        Ok(key)
    }

    /// Sets up (or replaces) unlocking with the security chip and `pin`;
    /// `passphrase` is the disk's current passphrase.
    async fn set_up_chip_pin(
        &self,
        passphrase: String,
        pin: String,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> zbus::fdo::Result<()> {
        if let Some(problem) = pin_problem(&pin) {
            return Err(zbus::fdo::Error::InvalidArgs(problem.into()));
        }
        if !chip_present() {
            return Err(failed("This computer has no security chip."));
        }
        let caller = identify(conn, &header).await?;
        authorize(conn, &caller, ACTION_DISK).await?;
        let parts = encrypted_parts(&crypttab());
        if parts.is_empty() {
            return Err(failed("The disk is not encrypted."));
        }
        for (name, device) in parts {
            let path = device_path(&device);
            // PCR 7: Secure Boot's state is unchanged; PCR 14: no key was
            // added to the start-up program's list (D90). The passphrase
            // and PIN go through the environment, never the command line
            // (others could read it).
            let out = tokio::process::Command::new("systemd-cryptenroll")
                .args([
                    "--tpm2-device=auto",
                    "--tpm2-with-pin=yes",
                    TPM_PCRS,
                    "--wipe-slot=tpm2",
                    &path,
                ])
                .env("PASSWORD", &passphrase)
                .env("NEWPIN", &pin)
                .stdin(std::process::Stdio::null())
                .output()
                .await
                .map_err(failed)?;
            if !out.status.success() {
                let why = String::from_utf8_lossy(&out.stderr);
                warn!(%name, why = %why.trim(), "security chip set-up failed");
                return Err(failed(
                    if why.contains("No key")
                        || why.contains("passphrase")
                        || why.contains("Password")
                    {
                        "Incorrect Passphrase"
                    } else {
                        "The security chip could not be set up."
                    },
                ));
            }
        }
        info!(user = %caller.user, "disk unlocking: security chip + PIN");
        // Set up again: no reminder needed any more.
        let _ = std::fs::remove_file(PIN_AGAIN_FLAG);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_crypttab() {
        let tab = "# comment\n\nluks-1234 UUID=1234 none luks,tpm2-device=auto\n";
        assert_eq!(
            encrypted_parts(tab),
            vec![("luks-1234".to_string(), "UUID=1234".to_string())]
        );
        assert_eq!(device_path("UUID=1234"), "/dev/disk/by-uuid/1234");
        assert_eq!(device_path("/dev/sda2"), "/dev/sda2");
        assert!(encrypted_parts("# nothing\n").is_empty());
    }

    #[test]
    fn finds_the_chip_slot() {
        let without = "SLOT TYPE\n   0 password\n";
        let with = "SLOT TYPE\n   0 password\n   1 tpm2\n";
        assert!(!has_chip_slot(without));
        assert!(has_chip_slot(with));
    }

    #[test]
    fn the_chip_checks_secure_boot_and_added_keys() {
        assert_eq!(TPM_PCRS, "--tpm2-pcrs=7+14");
    }

    #[test]
    fn recovery_keys_look_like_systemds() {
        let key = recovery_key_from(&[0u8; 32]);
        assert_eq!(key, ["cccccccc"; 8].join("-"));
        let key = recovery_key_from(&[0xffu8; 32]);
        assert_eq!(key.len(), 64 + 7);
        assert!(key.chars().all(|c| c == '-' || "cbdefghijklnrtuv".contains(c)));
        assert_eq!(&key[..8], "vvvvvvvv");
    }

    #[test]
    fn reads_the_recovery_slots() {
        assert_eq!(
            parse_slots("UUID=ab 2\n/dev/sda3 1\nnonsense\n"),
            vec![("UUID=ab".into(), 2), ("/dev/sda3".into(), 1)]
        );
        assert_eq!(enrolled_slot("New password enrolled as key slot 3."), Some(3));
        assert_eq!(enrolled_slot("nothing"), None);
        let list = "SLOT TYPE\n   0 password\n   1 tpm2\n   2 password\n";
        assert_eq!(slot_type(list, 2).as_deref(), Some("password"));
        assert_eq!(slot_type(list, 1).as_deref(), Some("tpm2"));
        assert_eq!(slot_type(list, 5), None);
    }

    #[test]
    fn only_the_person_who_saw_the_key_skips_the_password() {
        let service = DiskService::default();
        assert!(!service.recently_shown(1000));
        service.note_shown(1000);
        assert!(service.recently_shown(1000));
        assert!(!service.recently_shown(1001));
    }

    #[test]
    fn recovery_key_states() {
        assert_eq!(recovery_state(false, true, true), "none");
        assert_eq!(recovery_state(true, true, true), "waiting");
        assert_eq!(recovery_state(true, false, true), "saved");
        assert_eq!(recovery_state(true, false, false), "none");
    }

    #[test]
    fn pin_rules() {
        assert!(pin_problem("123").is_some());
        assert!(pin_problem("1234").is_none());
        assert!(pin_problem("12\u{7}4").is_some());
    }
}
