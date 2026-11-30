//! Fingerprint sign-in (Milestone 16, decisions D50 and D51).
//!
//! Linux checks passwords and fingerprints through PAM, one step after the
//! other. So that a typed password never waits for a finger, Meridian's
//! sign-in screen, lock screen and administrator prompt have a **"Use
//! fingerprint"** button. It sends [`MARKER`] instead of a password; the
//! PAM rules (`system/pam.d/meridian-auth`) see it through
//! `meridian-daemon pam-fingerprint` and go to the fingerprint reader
//! instead of the password check.
//!
//! The marker starts with a control character, which no keyboard types into
//! a password box, so no real password can be mistaken for it.

/// What the "Use fingerprint" button sends in place of a password.
pub const MARKER: &str = "\u{1}meridian-fingerprint";

/// Whether PAM should go to the fingerprint reader: the marker was sent,
/// and (for administrator prompts) the computer is not an organization's,
/// where administrator prompts always need the password (D50).
///
/// `given` is what PAM's `pam_exec` passes on (the password, followed by a
/// zero byte).
pub fn use_reader(given: &[u8], admin_prompt: bool, organization: bool) -> bool {
    let given = given.strip_suffix(b"\0").unwrap_or(given);
    let given = given.strip_suffix(b"\n").unwrap_or(given);
    given == MARKER.as_bytes() && !(admin_prompt && organization)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_marker_goes_to_the_reader() {
        let marker = format!("{MARKER}\0");
        assert!(use_reader(marker.as_bytes(), false, false));
        assert!(use_reader(MARKER.as_bytes(), false, true));
        // A typed password, an empty one, or the marker's text without its
        // control character: the normal password check.
        assert!(!use_reader(b"hunter2\0", false, false));
        assert!(!use_reader(b"\0", false, false));
        assert!(!use_reader(b"meridian-fingerprint\0", false, false));
    }

    #[test]
    fn organization_admin_prompts_need_the_password() {
        let marker = format!("{MARKER}\0");
        // Personal computer: the finger is enough everywhere.
        assert!(use_reader(marker.as_bytes(), true, false));
        // Organization computer: sign-in yes, administrator prompts no.
        assert!(use_reader(marker.as_bytes(), false, true));
        assert!(!use_reader(marker.as_bytes(), true, true));
    }
}
