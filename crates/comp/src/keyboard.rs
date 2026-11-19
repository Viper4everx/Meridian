//! The keyboard layout people chose (in the installer, or `keyboard-layouts=`
//! when starting the live system): Debian keeps it in /etc/default/keyboard.
//! Before Milestone 8 nothing passed it on, so every session used the US
//! layout (found while testing French shortcuts).

/// The four XKB values from /etc/default/keyboard. Empty when not set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    pub model: String,
    pub layout: String,
    pub variant: String,
    pub options: String,
}

/// Reads the file's text: shell-style `NAME="value"` lines.
pub fn parse(text: &str) -> Layout {
    let mut out = Layout::default();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let value = value
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .to_string();
        match name.trim() {
            "XKBMODEL" => out.model = value,
            "XKBLAYOUT" => out.layout = value,
            "XKBVARIANT" => out.variant = value,
            "XKBOPTIONS" => out.options = value,
            _ => {}
        }
    }
    out
}

/// The installed setting, or the defaults (US) if there is none.
pub fn installed() -> Layout {
    std::fs::read_to_string("/etc/default/keyboard")
        .map(|t| parse(&t))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_debians_keyboard_file() {
        let l = parse(
            "# KEYBOARD CONFIGURATION FILE\nXKBMODEL=\"pc105\"\nXKBLAYOUT=\"fr\"\nXKBVARIANT=\"\"\nXKBOPTIONS=\"compose:ralt\"\n\nBACKSPACE=\"guess\"\n",
        );
        assert_eq!(
            l,
            Layout {
                model: "pc105".into(),
                layout: "fr".into(),
                variant: String::new(),
                options: "compose:ralt".into(),
            }
        );
        assert_eq!(
            parse("XKBLAYOUT=de,us\nXKBVARIANT='nodeadkeys,'").layout,
            "de,us"
        );
        assert_eq!(parse("").layout, "");
    }
}
