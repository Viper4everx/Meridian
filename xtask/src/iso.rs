//! Runs Debian's live-build to produce the ISO, then names it and writes its
//! checksum.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use meridian_config::Branding;
use sha2::{Digest, Sha256};

use crate::settings::ImageSettings;

/// Where packages are downloaded from while building. These only affect the
/// build; the finished system always points at Debian's official servers.
pub struct Mirrors {
    pub debian: String,
    pub security: String,
}

/// Fails with a helpful message unless this is a Debian system of the right
/// release, run by the administrator.
pub fn check_build_machine(image: &ImageSettings) -> Result<()> {
    let os = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let wanted = format!("VERSION_CODENAME={}", image.debian_release);
    if !os.lines().any(|line| line.trim() == wanted) {
        bail!(
            "the ISO must be built on Debian {} (a container or VM is fine). \
             See docs/build.md.",
            image.debian_release
        );
    }
    let uid = Command::new("id")
        .arg("-u")
        .output()
        .context("running id")?;
    if String::from_utf8_lossy(&uid.stdout).trim() != "0" {
        bail!("building the ISO needs administrator rights; run this with sudo");
    }
    if Command::new("lb").arg("--version").output().is_err() {
        bail!("live-build is not installed; run: apt install live-build apt-utils");
    }
    Ok(())
}

/// The options given to `lb config`. Kept in one function so they can be read
/// (and tested) in one place.
pub fn lb_config_args(
    branding: &Branding,
    image: &ImageSettings,
    mirrors: &Mirrors,
) -> Vec<String> {
    let boot_line = format!(
        "boot=live components quiet splash username={} user-fullname={} hostname={}",
        image.live.user, image.live.full_name, branding.slug
    );
    // An ISO volume label may be at most 32 characters.
    let volume: String = branding.slug.to_uppercase().chars().take(32).collect();
    let pairs: Vec<(&str, &str)> = vec![
        ("--distribution", &image.debian_release),
        ("--architecture", "amd64"),
        // "Hybrid" means the same file works as a DVD and on a USB stick.
        ("--binary-image", "iso-hybrid"),
        // GRUB for both old BIOS computers and modern UEFI ones, so there is
        // one boot menu to brand.
        ("--bootloaders", "grub-pc,grub-efi"),
        // Use Debian's Microsoft-signed shim and signed GRUB. The build fails
        // if they are missing, rather than quietly making an unsigned image.
        ("--uefi-secure-boot", "enable"),
        // "non-free-firmware" holds the Wi-Fi and graphics firmware most
        // laptops need.
        ("--archive-areas", "main non-free-firmware"),
        ("--debian-installer", "none"),
        ("--memtest", "none"),
        ("--apt-recommends", "false"),
        ("--firmware-chroot", "false"),
        ("--firmware-binary", "false"),
        ("--security", "true"),
        ("--updates", "true"),
        ("--backports", "false"),
        // The bootstrapped system has no CA certificates, so apt in the chroot
        // cannot check Brave's HTTPS repository and quietly skips it, which
        // ends in "Unable to locate package brave-browser". Install them
        // during bootstrap, before lb adds the Brave repository.
        ("--debootstrap-options", "--include=ca-certificates"),
        ("--mirror-bootstrap", &mirrors.debian),
        ("--mirror-chroot", &mirrors.debian),
        ("--mirror-chroot-security", &mirrors.security),
        ("--mirror-binary", "https://deb.debian.org/debian"),
        (
            "--mirror-binary-security",
            "https://security.debian.org/debian-security",
        ),
        ("--iso-application", &branding.name),
        ("--iso-publisher", &branding.name),
        ("--iso-preparer", "live-build"),
        ("--iso-volume", &volume),
        ("--image-name", &branding.slug),
        ("--bootappend-live", &boot_line),
        ("--bootappend-live-failsafe", "none"),
        ("--checksums", "sha256"),
        ("--zsync", "false"),
    ];
    pairs
        .into_iter()
        .flat_map(|(option, value)| [option.to_owned(), value.to_owned()])
        .collect()
}

/// Runs one live-build step and stops with an error if it fails.
fn lb(build_dir: &Path, args: &[String]) -> Result<()> {
    println!(
        "==> lb {}",
        args.first().map(String::as_str).unwrap_or_default()
    );
    let status = Command::new("lb")
        .args(args)
        .current_dir(build_dir)
        .status()
        .context("starting lb (live-build)")?;
    if !status.success() {
        bail!("`lb {}` failed; the lines above say why", args.join(" "));
    }
    Ok(())
}

/// Runs `lb clean`, `lb config` and `lb build` in `build_dir`. The rendered
/// `config/` folder must already be there. Returns the ISO that lb produced.
pub fn build(
    build_dir: &Path,
    branding: &Branding,
    image: &ImageSettings,
    mirrors: &Mirrors,
) -> Result<PathBuf> {
    // `lb clean` removes the previous result but keeps downloaded packages.
    // It also empties config/ of lb's own files, so it runs before `config`.
    lb(build_dir, &["clean".to_owned()])?;
    let mut config = vec!["config".to_owned()];
    config.extend(lb_config_args(branding, image, mirrors));
    lb(build_dir, &config)?;
    lb(build_dir, &["build".to_owned()])?;

    let iso = fs::read_dir(build_dir)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .find(|path| path.extension().is_some_and(|ext| ext == "iso"))
        .context("live-build finished but produced no .iso file")?;
    Ok(iso)
}

/// The agreed file name: `distro-name-20261117-milestone-1-amd64.iso`.
pub fn iso_file_name(branding: &Branding, date: &str, milestone: u32) -> String {
    format!("{}-{date}-milestone-{milestone}-amd64.iso", branding.slug)
}

/// Moves the ISO into `out_dir` under its final name and writes a `.sha256`
/// file beside it. Returns the ISO's new path and its checksum.
pub fn publish(iso: &Path, out_dir: &Path, file_name: &str) -> Result<(PathBuf, String)> {
    fs::create_dir_all(out_dir)?;
    let target = out_dir.join(file_name);
    // `rename` is instant but fails across disks; fall back to copying.
    if fs::rename(iso, &target).is_err() {
        fs::copy(iso, &target).with_context(|| format!("copying to {}", target.display()))?;
        fs::remove_file(iso)?;
    }
    let checksum = sha256_of(&target)?;
    // Same layout `sha256sum` writes, so `sha256sum -c` can check it.
    fs::write(
        out_dir.join(format!("{file_name}.sha256")),
        format!("{checksum}  {file_name}\n"),
    )?;
    Ok((target, checksum))
}

/// The SHA-256 checksum of a file, as 64 hex characters.
pub fn sha256_of(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    loop {
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{BootSettings, LiveSettings};

    fn fixtures() -> Result<(Branding, ImageSettings)> {
        let branding = Branding::parse("name = \"Test OS\"\nslug = \"test-os\"\n")?;
        let image = ImageSettings {
            debian_release: "trixie".into(),
            live: LiveSettings {
                user: "amina".into(),
                full_name: "Amina".into(),
            },
            boot: BootSettings { timeout_seconds: 8 },
        };
        Ok((branding, image))
    }

    #[test]
    fn names_the_iso_as_agreed() -> Result<()> {
        let (branding, _) = fixtures()?;
        assert_eq!(
            iso_file_name(&branding, "20261117", 1),
            "test-os-20261117-milestone-1-amd64.iso"
        );
        Ok(())
    }

    #[test]
    fn config_uses_the_branding_and_keeps_secure_boot() -> Result<()> {
        let (branding, image) = fixtures()?;
        let mirrors = Mirrors {
            debian: "http://mirror.test/debian".into(),
            security: "http://mirror.test/security".into(),
        };
        let args = lb_config_args(&branding, &image, &mirrors);
        let value_of = |option: &str| {
            args.iter()
                .position(|arg| arg == option)
                .and_then(|index| args.get(index + 1))
                .cloned()
        };
        assert_eq!(value_of("--uefi-secure-boot").as_deref(), Some("enable"));
        assert_eq!(value_of("--iso-application").as_deref(), Some("Test OS"));
        assert_eq!(value_of("--iso-volume").as_deref(), Some("TEST-OS"));
        assert_eq!(
            value_of("--bootloaders").as_deref(),
            Some("grub-pc,grub-efi")
        );
        // The build mirror must never leak into the finished system.
        assert_eq!(
            value_of("--mirror-binary").as_deref(),
            Some("https://deb.debian.org/debian")
        );
        // Without CA certificates in the chroot, Brave's HTTPS repository
        // cannot be reached while building.
        assert!(value_of("--debootstrap-options")
            .unwrap_or_default()
            .contains("ca-certificates"));
        let boot = value_of("--bootappend-live").unwrap_or_default();
        assert!(boot.contains("username=amina"));
        assert!(boot.contains("hostname=test-os"));
        Ok(())
    }

    #[test]
    fn checksum_matches_a_known_value() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("xtask-sha-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let file = dir.join("abc.iso");
        fs::write(&file, "abc")?;
        // The standard test value for the text "abc".
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256_of(&file)?, expected);

        let (published, checksum) = publish(&file, &dir.join("out"), "final.iso")?;
        assert!(published.exists() && !file.exists());
        assert_eq!(checksum, expected);
        let sidecar = fs::read_to_string(dir.join("out/final.iso.sha256"))?;
        assert_eq!(sidecar, format!("{expected}  final.iso\n"));
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
