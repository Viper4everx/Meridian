//! Network drives (NAS) for Nexus's Shared Drives (your answer, decision D35):
//! reading what people type as a drive's address, and the safe names used
//! for it. Shared by Nexus (which asks) and the system service (which
//! connects), so both read an address the same way.
//!
//! Accepted: `\\nas\photos`, `//nas/photos`, `smb://nas.local/photos` (a
//! Windows-style share, which almost every NAS offers) and `nas:/export`,
//! `nfs://nas/export` (NFS). Only plain host names and share names get
//! through: nothing in them can change what the mount command does.

/// The two kinds of network share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Smb,
    Nfs,
}

/// A network share, read from what someone typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
    pub protocol: Protocol,
    pub host: String,
    /// The share's name (SMB) or exported path (NFS, starting with "/").
    pub share: String,
}

impl Share {
    /// What the mount command is given as the source.
    pub fn source(&self) -> String {
        match self.protocol {
            Protocol::Smb => format!("//{}/{}", self.host, self.share),
            Protocol::Nfs => format!("{}:{}", self.host, self.share),
        }
    }

    /// How it is written back for people ("smb://nas/photos").
    pub fn address(&self) -> String {
        match self.protocol {
            Protocol::Smb => format!("smb://{}/{}", self.host, self.share),
            Protocol::Nfs => format!("nfs://{}{}", self.host, self.share),
        }
    }

    /// A name for the sidebar: "photos on nas".
    pub fn label(&self) -> String {
        let last = self
            .share
            .trim_matches('/')
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("share");
        let host = self.host.split('.').next().unwrap_or(&self.host);
        format!("{last} on {host}")
    }
}

/// Why an address was not accepted, in words for people.
pub const BAD_ADDRESS: &str =
    "That doesn't look like a drive address. Try \\\\nas\\photos, smb://nas/photos or nas:/export.";

fn host_ok(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['-', '.'])
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn share_ok(share: &str) -> bool {
    !share.is_empty()
        && share.len() <= 200
        && !share.split('/').any(|part| part == "..")
        && !share.contains("//")
        // No characters that mean something to the mount command or its
        // options, and no control characters.
        && !share
            .chars()
            .any(|c| c.is_control() || matches!(c, ',' | '\\' | '"' | '\'' | ':' | ';' | '=' | '`' | '$'))
}

/// Reads an address. `Err` holds [`BAD_ADDRESS`].
pub fn parse(address: &str) -> Result<Share, &'static str> {
    let a = address.trim();
    let (protocol, rest) = if let Some(r) = a.strip_prefix("smb://") {
        (Protocol::Smb, r.to_string())
    } else if let Some(r) = a.strip_prefix("nfs://") {
        (Protocol::Nfs, r.to_string())
    } else if a.starts_with("\\\\") {
        (Protocol::Smb, a.trim_start_matches('\\').replace('\\', "/"))
    } else if let Some(r) = a.strip_prefix("//") {
        (Protocol::Smb, r.to_string())
    } else if a.contains("://") {
        // Some other kind of address (http://, ftp://, …).
        return Err(BAD_ADDRESS);
    } else if let Some((host, path)) = a.split_once(":/") {
        // host:/export
        return nfs(host, &format!("/{path}"));
    } else {
        return Err(BAD_ADDRESS);
    };
    let (host, share) = rest.split_once('/').ok_or(BAD_ADDRESS)?;
    match protocol {
        Protocol::Nfs => nfs(host, &format!("/{share}")),
        Protocol::Smb => {
            let share = share.trim_end_matches('/');
            if !host_ok(host) || !share_ok(share) {
                return Err(BAD_ADDRESS);
            }
            Ok(Share {
                protocol,
                host: host.to_lowercase(),
                share: share.to_string(),
            })
        }
    }
}

fn nfs(host: &str, path: &str) -> Result<Share, &'static str> {
    let path = path.trim_end_matches('/');
    let path = if path.is_empty() { "/" } else { path };
    if !host_ok(host) || !share_ok(path) || !path.starts_with('/') {
        return Err(BAD_ADDRESS);
    }
    Ok(Share {
        protocol: Protocol::Nfs,
        host: host.to_lowercase(),
        share: path.to_string(),
    })
}

/// A user name for the share (SMB): letters, digits and `. _ - @`, at most
/// 64; may be empty (guest access).
pub fn user_ok(user: &str) -> bool {
    user.len() <= 64
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))
}

/// A folder name for the connected drive: the label's safe characters,
/// at most 48.
pub fn folder_name(label: &str) -> String {
    let mut out: String = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    out = out.trim_matches(['-', '.']).to_string();
    out.truncate(48);
    if out.is_empty() {
        "drive".into()
    } else {
        out
    }
}

/// Where a person's connected drives live: `/run/meridian/drives/UID/NAME`.
pub const MOUNT_ROOT: &str = "/run/meridian/drives";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_of_writing_an_address() {
        let smb = Share {
            protocol: Protocol::Smb,
            host: "nas".into(),
            share: "photos".into(),
        };
        for typed in [
            "\\\\nas\\photos",
            "//nas/photos",
            "smb://NAS/photos/",
            "  smb://nas/photos ",
        ] {
            assert_eq!(parse(typed), Ok(smb.clone()), "{typed}");
        }
        assert_eq!(smb.source(), "//nas/photos");
        assert_eq!(smb.label(), "photos on nas");
        let nfs = parse("nas.local:/export/media").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(nfs.protocol, Protocol::Nfs);
        assert_eq!(nfs.source(), "nas.local:/export/media");
        assert_eq!(nfs.label(), "media on nas");
        assert_eq!(parse("nfs://nas.local/export/media"), Ok(nfs));
        assert_eq!(
            parse("\\\\192.168.1.20\\Family Photos").map(|s| s.share),
            Ok("Family Photos".to_string())
        );
    }

    #[test]
    fn nothing_unsafe_gets_through() {
        for bad in [
            "",
            "nas",
            "http://nas/photos",
            "//nas",
            "//-o/photos",
            "//nas/photos,uid=0",
            "//nas/../../etc",
            "//nas/a'b",
            "//na s/photos",
            "//nas/ph\0otos",
            "nas:/export,rw",
            "//nas/$(reboot)",
        ] {
            assert_eq!(parse(bad), Err(BAD_ADDRESS), "{bad:?}");
        }
        assert!(user_ok("amina.haddad@council"));
        assert!(user_ok(""));
        assert!(!user_ok("a,uid=0"));
        assert!(!user_ok("a b"));
    }

    #[test]
    fn folder_names_are_plain() {
        assert_eq!(folder_name("photos on nas"), "photos-on-nas");
        assert_eq!(folder_name("../.."), "drive");
        assert_eq!(folder_name(&"x".repeat(80)).len(), 48);
    }
}
