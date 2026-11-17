//! The people who can sign in: ordinary accounts from /etc/passwd.

use std::path::Path;

/// One person's account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub login: String,
    /// The full name ("Amina Haddad"), or the login if none is set.
    pub name: String,
}

impl std::fmt::Display for User {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// Ordinary accounts: user ids 1000 to 59999 (the Debian range for people)
/// with a real login shell. System accounts are left out.
pub fn parse_passwd(text: &str) -> Vec<User> {
    text.lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(':').collect();
            let [login, _, uid, _, gecos, _, shell] = fields.as_slice() else {
                return None;
            };
            let uid: u32 = uid.parse().ok()?;
            let no_login = shell.ends_with("nologin") || shell.ends_with("/false");
            if !(1000..60000).contains(&uid) || no_login {
                return None;
            }
            let full = gecos.split(',').next().unwrap_or("").trim();
            Some(User {
                login: (*login).to_owned(),
                name: if full.is_empty() {
                    (*login).to_owned()
                } else {
                    full.to_owned()
                },
            })
        })
        .collect()
}

pub fn all() -> Vec<User> {
    std::fs::read_to_string(Path::new("/etc/passwd"))
        .map(|text| parse_passwd(&text))
        .unwrap_or_default()
}

/// The person using this session (for the lock screen).
pub fn current() -> User {
    let login = std::env::var("USER").unwrap_or_default();
    all()
        .into_iter()
        .find(|u| u.login == login)
        .unwrap_or(User {
            name: login.clone(),
            login,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWD: &str = "\
root:x:0:0:root:/root:/bin/bash
daemon:x:1:1:daemon:/usr/sbin:/usr/sbin/nologin
_greetd:x:101:101::/var/lib/greetd:/usr/sbin/nologin
amina:x:1000:1000:Amina Haddad,,,:/home/amina:/bin/bash
svc:x:1001:1001:Service:/srv:/usr/sbin/nologin
jo:x:1002:1002:,,,:/home/jo:/bin/bash
nobody:x:65534:65534:nobody:/nonexistent:/usr/sbin/nologin
broken line
";

    #[test]
    fn only_people_are_listed() {
        let users = parse_passwd(PASSWD);
        assert_eq!(
            users,
            vec![
                User {
                    login: "amina".into(),
                    name: "Amina Haddad".into()
                },
                User {
                    login: "jo".into(),
                    name: "jo".into()
                },
            ]
        );
    }
}
