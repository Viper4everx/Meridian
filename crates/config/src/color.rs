//! A color, and the accessibility math for comparing two colors.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer};

use crate::ConfigError;

/// An opaque color: red, green, and blue, each from 0 to 255.
///
/// Rust concept: `#[derive(...)]` asks the compiler to write common abilities
/// for us. `Copy` means a `Color` is so small it is duplicated instead of
/// "moved" when passed around; `PartialEq`/`Eq`/`Hash` let us compare colors
/// and use them as keys in a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    /// Builds a color from its three parts.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Writes the color the way design files do: `#8F86FF`.
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// How bright the color looks to the eye, from 0.0 (black) to 1.0 (white).
    ///
    /// This is the "relative luminance" formula from the WCAG accessibility
    /// standard. Green counts most because eyes are most sensitive to it.
    pub fn luminance(self) -> f64 {
        fn channel(value: u8) -> f64 {
            let c = f64::from(value) / 255.0;
            if c <= 0.039_28 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// The WCAG contrast ratio between two colors, from 1.0 (identical) to
    /// 21.0 (black on white). Normal text needs at least 4.5.
    pub fn contrast(self, other: Color) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        let (lighter, darker) = if a >= b { (a, b) } else { (b, a) };
        (lighter + 0.05) / (darker + 0.05)
    }

    /// Mixes this color toward `other`. `amount` 0.0 keeps this color, 1.0
    /// gives `other`. Used for the wallpaper's gentle shading.
    pub fn mix(self, other: Color, amount: f64) -> [f64; 3] {
        let t = amount.clamp(0.0, 1.0);
        let blend = |a: u8, b: u8| f64::from(a) + (f64::from(b) - f64::from(a)) * t;
        [
            blend(self.r, other.r),
            blend(self.g, other.g),
            blend(self.b, other.b),
        ]
    }
}

/// Rust concept: implementing `FromStr` is what makes `"#8F86FF".parse()`
/// work. The `?` operator means "if this step failed, stop and return the
/// error to my caller".
impl FromStr for Color {
    type Err = ConfigError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let bad = || ConfigError::BadColor(text.to_owned());
        let digits = text.strip_prefix('#').ok_or_else(bad)?;
        if digits.len() != 6 || !digits.is_ascii() {
            return Err(bad());
        }
        let part = |range: std::ops::Range<usize>| {
            u8::from_str_radix(&digits[range], 16).map_err(|_| bad())
        };
        Ok(Self::new(part(0..2)?, part(2..4)?, part(4..6)?))
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.hex())
    }
}

/// Lets `serde` read a color straight out of a TOML string.
impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_prints_hex() -> Result<(), ConfigError> {
        let accent: Color = "#8F86FF".parse()?;
        assert_eq!(accent, Color::new(0x8F, 0x86, 0xFF));
        assert_eq!(accent.hex(), "#8F86FF");
        let lower: Color = "#8f86ff".parse()?;
        assert_eq!(lower, accent);
        Ok(())
    }

    #[test]
    fn rejects_things_that_are_not_colors() {
        for bad in [
            "", "#", "8F86FF", "#8F86F", "#8F86FFF", "#GGGGGG", "#ééé", "red",
        ] {
            assert!(bad.parse::<Color>().is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn contrast_matches_the_standard() {
        let black = Color::new(0, 0, 0);
        let white = Color::new(255, 255, 255);
        assert!((black.contrast(white) - 21.0).abs() < 1e-9);
        assert!((white.contrast(black) - 21.0).abs() < 1e-9);
        assert!((white.contrast(white) - 1.0).abs() < 1e-9);
        // A well-known reference pair: #777777 on white is about 4.48.
        let grey = Color::new(0x77, 0x77, 0x77);
        assert!((grey.contrast(white) - 4.48).abs() < 0.01);
    }

    #[test]
    fn mix_stays_in_range() {
        let a = Color::new(0, 100, 255);
        let b = Color::new(255, 100, 0);
        assert_eq!(a.mix(b, 0.0), [0.0, 100.0, 255.0]);
        assert_eq!(a.mix(b, 1.0), [255.0, 100.0, 0.0]);
        assert_eq!(a.mix(b, 7.0), [255.0, 100.0, 0.0]);
        assert_eq!(a.mix(b, -3.0), [0.0, 100.0, 255.0]);
    }
}
