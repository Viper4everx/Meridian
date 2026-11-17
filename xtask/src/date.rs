//! Today's date for ISO file names, without pulling in a date library.

use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Result};

/// Today's date (UTC) as `YYYYMMDD`.
pub fn today() -> Result<String> {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let (year, month, day) = civil_from_days((seconds / 86_400) as i64);
    Ok(format!("{year:04}{month:02}{day:02}"))
}

/// Checks a date typed by a person.
pub fn validate(text: &str) -> Result<String> {
    let ok = text.len() == 8
        && text.bytes().all(|b| b.is_ascii_digit())
        && (1..=12).contains(&text[4..6].parse::<u32>()?)
        && (1..=31).contains(&text[6..8].parse::<u32>()?);
    if !ok {
        bail!("\"{text}\" is not a date; write it like 20261117");
    }
    Ok(text.to_owned())
}

/// Turns "days since 1 January 1970" into (year, month, day).
/// This is Howard Hinnant's well-known public-domain algorithm.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_days() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(59), (1970, 3, 1));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29)); // leap day
        assert_eq!(civil_from_days(11_017), (2000, 3, 1));
        assert_eq!(civil_from_days(20_774), (2026, 11, 17));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
    }

    #[test]
    fn validates_typed_dates() {
        assert!(validate("20261117").is_ok());
        for bad in [
            "2026-11-17",
            "2026111",
            "20261317",
            "20261100",
            "abcdefgh",
            "",
        ] {
            assert!(validate(bad).is_err(), "{bad:?} should be refused");
        }
    }
}
