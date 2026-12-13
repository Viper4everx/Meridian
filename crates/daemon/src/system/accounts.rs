//! Accounts: group members, sign-ins, names and passwords.

/// The members of a group, from /etc/group.
pub fn group_members(group: &str) -> Vec<String> {
    std::fs::read_to_string("/etc/group")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let mut fields = line.split(':');
                (fields.next()? == group).then(|| {
                    fields
                        .nth(2)
                        .unwrap_or("")
                        .split(',')
                        .filter(|n| !n.is_empty())
                        .map(String::from)
                        .collect()
                })
            })
        })
        .unwrap_or_default()
}

/// The temporary name a file is written under before it replaces `path`:
/// the whole name plus ".new", so no two files share one.
pub(super) fn new_name(path: &std::path::Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".new");
    std::path::PathBuf::from(name)
}

pub(super) const SIGN_INS_FILE: &str = "sign-ins.txt";

/// Notes a sign-in: one line "seconds user", the last 100 kept.
pub(super) fn keep_sign_in(file: &std::path::Path, user: &str) {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let line = format!("{} {user}", meridian_audit::time::now_secs());
    let mut lines: Vec<&str> = text.lines().collect();
    lines.push(&line);
    let start = lines.len().saturating_sub(100);
    let out = lines[start..].join("\n") + "\n";
    if let Err(e) = std::fs::write(file, out) {
        tracing::warn!("sign-ins: {e}");
    }
}

/// `user`'s sign-ins in the file's text, newest first, at most `count`.
pub fn own_sign_ins(text: &str, user: &str, count: usize) -> Vec<i64> {
    text.lines()
        .rev()
        .filter_map(|l| {
            let (secs, who) = l.split_once(' ')?;
            (who == user).then(|| secs.parse().ok())?
        })
        .take(count)
        .collect()
}

/// A person's display name: one line, no ':' or ',' (they separate the
/// account database's fields), at most 64 characters.
pub fn check_real_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("Type your name.".into());
    }
    if n.chars().count() > 64 {
        return Err("That name is too long (64 characters at most).".into());
    }
    if n.chars().any(|c| c == ':' || c == ',' || c.is_control()) {
        return Err("A name can't contain : or , .".into());
    }
    Ok(n.to_string())
}

/// New passwords: at least 8 characters, one line (D42, my choice).
pub fn check_password(p: &str) -> Result<(), String> {
    if p.chars().count() < 8 {
        return Err("Use at least 8 characters.".into());
    }
    if p.chars().any(char::is_control) {
        return Err("A password can't contain line breaks.".into());
    }
    Ok(())
}

/// Sets `user`'s password with chpasswd, outside this service's sandbox;
/// the password goes through a pipe, never on a command line.
pub(super) async fn change_password(user: &str, password: &str) -> std::io::Result<bool> {
    use tokio::io::AsyncWriteExt;
    let mut child = tokio::process::Command::new("systemd-run")
        .args(["--wait", "--quiet", "--collect", "--pipe", "--", "chpasswd"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(format!("{user}:{password}\n").as_bytes())
            .await?;
    }
    Ok(child.wait().await?.success())
}
