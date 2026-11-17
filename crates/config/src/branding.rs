//! The operating system's name, read from `image/branding.toml`.

use std::path::Path;

use serde::Deserialize;

use crate::ConfigError;

/// The distro's name in its two forms.
///
/// This is the only type in the project that carries the name. Anything that
/// needs to show it takes a `&Branding`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Branding {
    /// The name people see, for example in the boot menu.
    pub name: String,
    /// The name for file names: lowercase letters, digits, hyphens.
    pub slug: String,
}

impl Branding {
    /// Reads and checks the branding file.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_owned(),
            source,
        })?;
        Self::parse(&text).map_err(|error| match error {
            // Add the file name to parse errors so the message says where to look.
            ConfigError::Parse { source, .. } => ConfigError::Parse {
                path: path.to_owned(),
                source,
            },
            other => other,
        })
    }

    /// Parses branding from TOML text and checks it.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let branding: Self = toml::from_str(text).map_err(|source| ConfigError::Parse {
            path: "branding.toml".into(),
            source: Box::new(source),
        })?;
        branding.validate()?;
        Ok(branding)
    }

    /// Checks the rules the name must follow.
    fn validate(&self) -> Result<(), ConfigError> {
        let name = self.name.trim();
        let bad_name = |why| ConfigError::BadName(self.name.clone(), why);

        if name.is_empty() {
            return Err(bad_name("it is empty"));
        }
        if name != self.name {
            return Err(bad_name("it starts or ends with a space"));
        }
        if name.chars().count() > 40 {
            return Err(bad_name("it is longer than 40 characters"));
        }
        // These characters have special meaning in boot menus, shell-style
        // files such as /etc/os-release, or our templates.
        if name
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '\'' | '\\' | '$' | '`' | '@'))
        {
            return Err(bad_name(
                "it contains a quote, backslash, $, ` or @, which break boot files",
            ));
        }
        if name.eq_ignore_ascii_case("meridian") || self.slug.eq_ignore_ascii_case("meridian") {
            return Err(ConfigError::NameIsDesktopName);
        }

        let slug_ok = self.slug.len() <= 32
            && self
                .slug
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase())
            && !self.slug.ends_with('-')
            && self
                .slug
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !slug_ok {
            return Err(ConfigError::BadSlug(self.slug.clone()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(name: &str, slug: &str) -> Result<Branding, ConfigError> {
        Branding::parse(&format!("name = {name:?}\nslug = {slug:?}\n"))
    }

    #[test]
    fn accepts_the_placeholder() -> Result<(), ConfigError> {
        let branding = parse("Distro Name", "distro-name")?;
        assert_eq!(branding.name, "Distro Name");
        assert_eq!(branding.slug, "distro-name");
        Ok(())
    }

    #[test]
    fn the_shipped_file_is_valid() -> Result<(), ConfigError> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../image/branding.toml");
        Branding::load(&path)?;
        Ok(())
    }

    #[test]
    fn refuses_the_desktop_name() {
        assert!(matches!(
            parse("Meridian", "some-os"),
            Err(ConfigError::NameIsDesktopName)
        ));
        assert!(matches!(
            parse("Some OS", "meridian"),
            Err(ConfigError::NameIsDesktopName)
        ));
    }

    #[test]
    fn refuses_bad_names() {
        for name in [
            "",
            " ",
            " Padded",
            "Has \"quotes\"",
            "Has $var",
            "a@b",
            "tab\tname",
        ] {
            assert!(
                matches!(parse(name, "ok"), Err(ConfigError::BadName(..))),
                "{name:?} should be refused"
            );
        }
        let long = "x".repeat(41);
        assert!(matches!(parse(&long, "ok"), Err(ConfigError::BadName(..))));
    }

    #[test]
    fn refuses_bad_slugs() {
        for slug in [
            "",
            "Distro",
            "distro name",
            "9lives",
            "-x",
            "x-",
            "a_b",
            "é",
        ] {
            assert!(
                matches!(parse("Fine", slug), Err(ConfigError::BadSlug(_))),
                "{slug:?} should be refused"
            );
        }
        let long = "x".repeat(33);
        assert!(matches!(parse("Fine", &long), Err(ConfigError::BadSlug(_))));
    }

    #[test]
    fn refuses_unknown_fields() {
        let result = Branding::parse("name = \"A\"\nslug = \"a\"\ncolour = \"blue\"\n");
        assert!(matches!(result, Err(ConfigError::Parse { .. })));
    }
}
