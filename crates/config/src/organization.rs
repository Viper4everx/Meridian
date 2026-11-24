//! Settings → Account → Work or school (Milestone 14, decision D42): the
//! organization a computer is connected to. Connect asks for the
//! organization's address and the administrator password; until a real
//! management system exists, any well-formed address connects to the
//! made-up organization. Kept in `/etc/meridian/organization.toml`.

use std::path::Path;

pub const ORGANIZATION_FILE: &str = "/etc/meridian/organization.toml";

/// Why an address isn't accepted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AddressError {
    #[error("Type your organization's address, for example northwind.example.")]
    Empty,
    #[error("That doesn't look like an organization's address. It looks like northwind.example or https://northwind.example.")]
    NotAnAddress,
}

/// Checks an address and gives it in its plain form: "northwind.example"
/// (from "https://Northwind.Example/" too). Letters, digits and hyphens,
/// in at least two parts separated by dots.
pub fn check_address(text: &str) -> Result<String, AddressError> {
    let t = text.trim();
    if t.is_empty() {
        return Err(AddressError::Empty);
    }
    let t = t
        .strip_prefix("https://")
        .or_else(|| t.strip_prefix("http://"))
        .unwrap_or(t)
        .trim_end_matches('/')
        .to_ascii_lowercase();
    let parts: Vec<&str> = t.split('.').collect();
    let part_ok = |p: &&str| {
        !p.is_empty()
            && p.len() <= 63
            && !p.starts_with('-')
            && !p.ends_with('-')
            && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    if parts.len() < 2 || t.len() > 253 || !parts.iter().all(part_ok) {
        return Err(AddressError::NotAnAddress);
    }
    Ok(t)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct File {
    address: String,
}

/// The connected organization's address, if any.
pub fn read(file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    let f: File = toml::from_str(&text).ok()?;
    check_address(&f.address).ok()
}

pub fn write(file: &Path, address: &str) -> std::io::Result<()> {
    let text = toml::to_string(&File {
        address: address.to_string(),
    })
    .map_err(std::io::Error::other)?;
    let tmp = file.with_extension("toml.new");
    std::fs::write(
        &tmp,
        format!("# Written by Settings → Work or school.\n{text}"),
    )?;
    std::fs::rename(tmp, file)
}

pub fn forget(file: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(
            check_address("northwind.example"),
            Ok("northwind.example".into())
        );
        assert_eq!(
            check_address(" https://Northwind.Example/ "),
            Ok("northwind.example".into())
        );
        assert_eq!(
            check_address("it.city-council.gov.uk"),
            Ok("it.city-council.gov.uk".into())
        );
        assert_eq!(check_address(""), Err(AddressError::Empty));
        for bad in [
            "northwind",
            "north wind.example",
            "-a.example",
            "a..b",
            "a.example/path",
            "ftp://a.b?x",
        ] {
            assert_eq!(check_address(bad), Err(AddressError::NotAnAddress), "{bad}");
        }
    }

    #[test]
    fn kept_and_forgotten() {
        let dir = std::env::temp_dir().join(format!("meridian-org-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("organization.toml");
        assert_eq!(read(&f), None);
        write(&f, "northwind.example").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read(&f), Some("northwind.example".into()));
        forget(&f).unwrap_or_else(|e| panic!("{e}"));
        forget(&f).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read(&f), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
