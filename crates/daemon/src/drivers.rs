//! Graphics drivers (D68, your answers): `org.meridian.Drivers1` at
//! `/org/meridian/Drivers` on the system bus.
//!
//! Every computer starts on the open drivers. On computers with an NVIDIA
//! card, Settings → About → Graphics offers **Install NVIDIA's driver**:
//!
//! - **Personal computer:** with the administrator password.
//! - **Organization computer:** only when IT allows it
//!   (`[drivers] nvidia_driver = true` in a policy file), and then with the
//!   administrator password. Recorded in the audit log.
//! - Not in "Try Amana" (nothing would be kept).
//!
//! The work is done by `/usr/lib/meridian/nvidia-driver.sh`, run as root
//! outside this service's sandbox; its lines are passed on as `Progress`.

use std::path::Path;

use meridian_audit::Event;
use meridian_config::settings::{Layers, SettingsDirs};
use meridian_config::Purpose;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Mutex;
use tracing::{info, warn};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;

use crate::caller::{authorize, identify};
use crate::system::{daemon_sender, Audit};

pub const PATH: &str = "/org/meridian/Drivers";
const ACTION: &str = "org.meridian.drivers.manage";
const SCRIPT: &str = "/usr/lib/meridian/nvidia-driver.sh";
const NVIDIA: &str = "0x10de";

/// A graphics card: who made it and which driver runs it now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub vendor: String,
    pub driver: String,
}

/// The maker's name from the PCI vendor number.
pub fn vendor_name(id: &str) -> &'static str {
    match id.trim() {
        "0x10de" => "NVIDIA",
        "0x8086" => "Intel",
        "0x1002" | "0x1022" => "AMD",
        "0x1af4" | "0x1234" | "0x15ad" | "0x1b36" => "Virtual",
        _ => "Other",
    }
}

/// Graphics cards (PCI display class 0x03…) from a sysfs folder.
pub fn cards_in(devices: &Path) -> Vec<Card> {
    let Ok(entries) = std::fs::read_dir(devices) else {
        return Vec::new();
    };
    let mut cards: Vec<Card> = entries
        .flatten()
        .filter_map(|e| {
            let dir = e.path();
            let class = std::fs::read_to_string(dir.join("class")).ok()?;
            if !class.trim().starts_with("0x03") {
                return None;
            }
            let vendor = std::fs::read_to_string(dir.join("vendor")).ok()?;
            let driver = std::fs::read_link(dir.join("driver"))
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default();
            Some(Card {
                vendor: vendor.trim().to_string(),
                driver,
            })
        })
        .collect();
    cards.sort_by(|a, b| a.vendor.cmp(&b.vendor));
    cards
}

/// What Settings shows (see `Graphics`).
pub fn describe(cards: &[Card]) -> String {
    if cards.is_empty() {
        return "Unknown".into();
    }
    cards
        .iter()
        .map(|c| {
            let driver = match c.driver.as_str() {
                "nvidia" => "NVIDIA's driver",
                "" => "no driver",
                "nouveau" | "i915" | "xe" | "amdgpu" | "radeon" => "open driver",
                other => other,
            };
            format!("{} ({driver})", vendor_name(&c.vendor))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// May NVIDIA's driver be offered? On organization computers only when
/// IT allows it in policy.
pub fn allowed(organization: bool, it_allows: bool) -> bool {
    !organization || it_allows
}

fn it_allows() -> bool {
    let layers = Layers::load(&SettingsDirs::installed(false), Purpose::Organization);
    layers
        .get("drivers", "nvidia_driver")
        .and_then(|e| e.value.as_bool())
        .unwrap_or(false)
}

fn live() -> bool {
    std::fs::read_to_string("/proc/cmdline")
        .is_ok_and(|c| c.split_whitespace().any(|w| w == "boot=live"))
}

fn installed() -> bool {
    Path::new("/etc/modprobe.d/meridian-nvidia.conf").exists()
}

pub struct DriversService {
    audit: Audit,
    busy: Mutex<()>,
}

impl DriversService {
    pub fn new(audit: Audit) -> Self {
        Self {
            audit,
            busy: Mutex::new(()),
        }
    }
}

fn failed(e: impl std::fmt::Display) -> zbus::fdo::Error {
    zbus::fdo::Error::Failed(e.to_string())
}

#[zbus::interface(name = "org.meridian.Drivers1")]
impl DriversService {
    /// The graphics cards in words ("NVIDIA (open driver)"), and what may
    /// be done: "" (nothing), "offer" (Install NVIDIA's driver),
    /// "installed" (installed, waiting for a restart or in use),
    /// "managed" (the organization doesn't allow it), "live" (Try Amana).
    async fn graphics(&self) -> (String, String) {
        let cards = cards_in(Path::new("/sys/bus/pci/devices"));
        let has_nvidia = cards.iter().any(|c| c.vendor == NVIDIA);
        let state = if !has_nvidia {
            ""
        } else if installed() || cards.iter().any(|c| c.driver == "nvidia") {
            "installed"
        } else if live() {
            "live"
        } else if !allowed(self.audit.is_organization().await, it_allows()) {
            "managed"
        } else {
            "offer"
        };
        (describe(&cards), state.to_string())
    }

    /// Installs NVIDIA's driver. Answers the one-time code for the key
    /// approval at the next restart (Secure Boot), or "" when none is
    /// needed.
    async fn install_nvidia(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<String> {
        let caller = identify(conn, &header).await?;
        if live() {
            return Err(zbus::fdo::Error::AccessDenied(
                "Install Amana first: nothing is kept in Try Amana".into(),
            ));
        }
        if !cards_in(Path::new("/sys/bus/pci/devices"))
            .iter()
            .any(|c| c.vendor == NVIDIA)
        {
            return Err(failed("this computer has no NVIDIA card"));
        }
        if !allowed(self.audit.is_organization().await, it_allows()) {
            return Err(zbus::fdo::Error::AccessDenied(
                "your organization chooses the graphics driver".into(),
            ));
        }
        authorize(conn, &caller, ACTION).await?;
        let Ok(_job) = self.busy.try_lock() else {
            return Err(failed("NVIDIA's driver is already being installed"));
        };
        let mut child = tokio::process::Command::new("systemd-run")
            .args(["--wait", "--quiet", "--collect", "--pipe", "--", SCRIPT])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(failed)?;
        let mut code = String::new();
        let mut problem = None;
        if let Some(out) = child.stdout.take() {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(step) = line.strip_prefix("STEP ") {
                    let _ = Self::progress(&emitter, step).await;
                } else if let Some(k) = line.strip_prefix("KEY ") {
                    code = k.trim().to_string();
                } else if let Some(why) = line.strip_prefix("FAIL ") {
                    problem = Some(why.to_string());
                }
            }
        }
        let status = child.wait().await.map_err(failed)?;
        if let Some(why) = problem {
            warn!(%why, "NVIDIA driver not installed");
            return Err(failed(why));
        }
        if !status.success() {
            return Err(failed("installing didn't work"));
        }
        info!(by = %caller.user, "NVIDIA driver installed");
        let event = Event::SettingChanged {
            section: "drivers".into(),
            key: "graphics".into(),
            from: "open driver".into(),
            to: "NVIDIA's driver".into(),
        };
        if let Err(e) = self
            .audit
            .add(&daemon_sender(&caller.user, caller.uid), event)
            .await
        {
            warn!("drivers audit: {e}");
        }
        Ok(code)
    }

    /// What the installation is doing now, in words.
    #[zbus(signal)]
    async fn progress(emitter: &SignalEmitter<'_>, step: &str) -> zbus::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(dir: &Path, name: &str, class: &str, vendor: &str) -> std::io::Result<()> {
        let d = dir.join(name);
        std::fs::create_dir_all(&d)?;
        std::fs::write(d.join("class"), format!("{class}\n"))?;
        std::fs::write(d.join("vendor"), format!("{vendor}\n"))
    }

    #[test]
    fn graphics_cards_are_found_and_named() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("meridian-drivers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        card(&dir, "0000:01:00.0", "0x030000", "0x10de")?;
        card(&dir, "0000:00:02.0", "0x030000", "0x8086")?;
        card(&dir, "0000:00:1f.3", "0x040300", "0x8086")?; // sound, not graphics
        let cards = cards_in(&dir);
        assert_eq!(cards.len(), 2);
        assert_eq!(describe(&cards), "NVIDIA (no driver), Intel (no driver)");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(describe(&[]), "Unknown");
        assert_eq!(
            describe(&[Card {
                vendor: NVIDIA.into(),
                driver: "nouveau".into()
            }]),
            "NVIDIA (open driver)"
        );
        Ok(())
    }

    #[test]
    fn organizations_need_it_to_allow_nvidia() {
        assert!(allowed(false, false));
        assert!(!allowed(true, false));
        assert!(allowed(true, true));
    }
}
