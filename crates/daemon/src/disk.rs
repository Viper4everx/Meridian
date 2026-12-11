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

pub struct DiskService;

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
    fn pin_rules() {
        assert!(pin_problem("123").is_some());
        assert!(pin_problem("1234").is_none());
        assert!(pin_problem("12\u{7}4").is_some());
    }
}
