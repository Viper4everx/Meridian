//! People on this computer (D74, your answer "do whatever is best"):
//! Settings → Account lists the other accounts and adds new ones.
//!
//! - Personal computers only: on organization computers IT manages the
//!   accounts. Not in "Try Amana" (nothing is kept).
//! - Adding needs the administrator password (polkit
//!   `org.meridian.accounts.manage`, asked every time) and is recorded.
//! - A new person is a regular account unless "Administrator" is chosen;
//!   they get the same everyday groups as the first account (sound,
//!   printers, USB sticks, Bluetooth…), and administrators also `sudo`.

/// Everyday groups for every person (only those that exist are used).
const EVERYDAY: [&str; 10] = [
    "users",
    "audio",
    "video",
    "plugdev",
    "netdev",
    "bluetooth",
    "lpadmin",
    "scanner",
    "cdrom",
    "dip",
];
const ADMIN_GROUP: &str = "sudo";

/// One person: account name, full name, administrator.
pub type Person = (String, String, bool);

/// People's accounts (ids 1000–59999 that can sign in), from the text of
/// /etc/passwd and /etc/group.
pub fn people_in(passwd: &str, group: &str) -> Vec<Person> {
    let admins: Vec<&str> = group
        .lines()
        .find(|l| l.split(':').next() == Some(ADMIN_GROUP))
        .and_then(|l| l.split(':').nth(3))
        .map(|m| m.split(',').filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let mut out: Vec<Person> = passwd
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            let uid: u32 = f.get(2)?.parse().ok()?;
            let shell = f.get(6)?;
            if !(1000..60000).contains(&uid)
                || shell.ends_with("nologin")
                || shell.ends_with("false")
            {
                return None;
            }
            let user = f.first()?.to_string();
            let name = f
                .get(4)
                .and_then(|g| g.split(',').next())
                .filter(|n| !n.is_empty())
                .map_or_else(|| user.clone(), str::to_string);
            let admin = admins.contains(&user.as_str());
            Some((user, name, admin))
        })
        .collect();
    out.sort_by_key(|p| p.1.to_lowercase());
    out
}

/// An account name: small letters, digits, - and _, starting with a
/// letter, at most 32, not taken.
pub fn check_account_name(user: &str, passwd: &str, group: &str) -> Result<(), String> {
    let mut chars = user.chars();
    let ok = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && user.len() <= 32;
    if !ok {
        return Err(
            "An account name uses small letters and numbers, and starts with a letter.".into(),
        );
    }
    let taken = |text: &str| text.lines().any(|l| l.split(':').next() == Some(user));
    if taken(passwd) || taken(group) {
        return Err("That account name is already used on this computer.".into());
    }
    Ok(())
}

/// The groups for a new person (those that exist on this computer).
pub fn groups_for(admin: bool, group: &str) -> Vec<String> {
    let exists = |g: &str| group.lines().any(|l| l.split(':').next() == Some(g));
    EVERYDAY
        .iter()
        .copied()
        .chain(admin.then_some(ADMIN_GROUP))
        .filter(|g| exists(g))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWD: &str = "root:x:0:0:root:/root:/bin/bash\n\
        amina:x:1000:1000:Amina Hassan,,,:/home/amina:/bin/bash\n\
        dana:x:1001:1001::/home/dana:/bin/bash\n\
        svc:x:1002:1002:Service:/:/usr/sbin/nologin\n\
        nobody:x:65534:65534:nobody:/nonexistent:/usr/sbin/nologin\n";
    const GROUP: &str = "root:x:0:\nsudo:x:27:amina\naudio:x:29:amina\nvideo:x:44:\n\
        dana:x:1001:\n";

    #[test]
    fn lists_people_and_administrators() {
        assert_eq!(
            people_in(PASSWD, GROUP),
            [
                ("amina".to_string(), "Amina Hassan".to_string(), true),
                ("dana".to_string(), "dana".to_string(), false),
            ]
        );
    }

    #[test]
    fn checks_account_names() {
        assert!(check_account_name("erin", PASSWD, GROUP).is_ok());
        assert!(check_account_name("dana", PASSWD, GROUP).is_err());
        assert!(check_account_name("Erin", PASSWD, GROUP).is_err());
        assert!(check_account_name("1erin", PASSWD, GROUP).is_err());
        assert!(check_account_name("", PASSWD, GROUP).is_err());
        assert!(check_account_name("e rin", PASSWD, GROUP).is_err());
    }

    #[test]
    fn groups_that_exist() {
        assert_eq!(groups_for(false, GROUP), ["audio", "video"]);
        assert_eq!(groups_for(true, GROUP), ["audio", "video", "sudo"]);
    }
}
